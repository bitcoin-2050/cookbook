use std::net::SocketAddr;
use std::time::Instant;

use bitcoin2050_p2p::client::{call_node, fetch_block, ping, wait_for_blocks};
use bitcoin2050_p2p::header_chain::HeaderChain;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::session::{LocalNode, sync_headers};
use bitcoin2050_primitives::Block;

use super::*;

const NEVER: Duration = Duration::from_secs(1_000_000);

fn sample() -> Vec<Block> {
    read_blocks(include_str!("../../sample/blocks.hex"), Network::Regtest).unwrap()
}

/// Serves one caller of the sample, and gives the address.
fn start(blocks_to_come: usize, time_between_blocks: Duration) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let settings = ConnectionSettings::new(Network::Regtest, PATIENCE);
        let caller = PeerConnection::accept(&listener, &settings).unwrap();
        // Its clock starts here: a block that came before the caller would not be announced.
        let chain = Chain::new(sample(), blocks_to_come, time_between_blocks);
        // How a caller leaves is no matter here.
        let _ = chain.serve(caller);
    });
    address
}

fn call(address: SocketAddr) -> PeerConnection {
    let me = LocalNode::client(UserAgent::new(b"/my-wallet:0.1/".to_vec()).unwrap());
    call_node(address, Network::Regtest, &me, PATIENCE).unwrap()
}

#[test]
fn passing_a_caller_gets_the_headers_then_any_block() {
    let mut node = call(start(0, NEVER));
    let mut chain = HeaderChain::new(Network::Regtest);
    sync_headers(&mut node, &mut chain, PATIENCE).unwrap();
    assert_eq!(chain.tip_height(), 122);
    for height in [0, 57, 113, 122] {
        let block = fetch_block(&mut node, chain.hash_at(height).unwrap(), PATIENCE).unwrap();
        assert_eq!(block, sample()[height as usize]);
    }
}

#[test]
fn passing_a_new_block_is_announced_to_a_caller_who_waits() {
    let mut node = call(start(1, Duration::from_millis(300)));
    assert_eq!(wait_for_blocks(&mut node, PATIENCE).unwrap(), [sample()[122].block_hash()]);
}

#[test]
fn breaking_a_block_that_is_not_there_yet_is_said_to_be_missing() {
    let mut node = call(start(1, NEVER));
    let hash = sample()[122].block_hash();
    let error = fetch_block(&mut node, hash, PATIENCE).unwrap_err();
    assert!(matches!(
        error,
        bitcoin2050_p2p::session::SessionError::BlockNotFound { block_hash } if block_hash == hash
    ));
}

#[test]
fn breaking_a_file_that_is_no_chain_says_where() {
    let refusal = |text: &str| read_blocks(text, Network::Regtest).unwrap_err().to_string();
    let lines: Vec<&str> = include_str!("../../sample/blocks.hex").lines().collect();
    assert_eq!(refusal(""), "there is no block in this file");
    assert_eq!(
        refusal(&[lines[0], lines[2]].join("\n")),
        "line 2: this block does not follow the last one"
    );
    assert!(refusal(&lines[0][..100]).starts_with("line 1: "));
    let not_the_first = "line 1: the first block must be block 0 of this network";
    assert_eq!(refusal(lines[1]), not_the_first);
    let on_another_network = read_blocks(lines[0], Network::Mainnet).unwrap_err().to_string();
    assert_eq!(on_another_network, not_the_first);
}

#[test]
fn neutral_empty_lines_are_passed_over() {
    let text = include_str!("../../sample/blocks.hex").replace('\n', "\r\n\n") + "\n";
    assert_eq!(read_blocks(&text, Network::Regtest).unwrap(), sample());
}

/// Somebody who says nothing does not keep the others waiting, and only this computer may call.
#[test]
fn derived_a_silent_caller_holds_nobody() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let chain = Arc::new(Chain::new(sample(), 0, NEVER));
    thread::spawn(move || serve(&listener, Network::Regtest, &chain));
    let silent = std::net::TcpStream::connect(address).unwrap();
    let started = Instant::now();
    ping(&mut call(address), PATIENCE).unwrap();
    assert!(started.elapsed() < PATIENCE / 2);
    drop(silent);
    let refusal = run("0.0.0.0:0", "regtest", "../sample/blocks.hex", None).unwrap_err();
    assert!(refusal.starts_with("0.0.0.0:0: other computers could call here"), "{refusal}");
}

#[test]
fn neutral_a_question_changes_nothing_for_the_next_one() {
    let mut node = call(start(0, NEVER));
    ping(&mut node, PATIENCE).unwrap();
    let mut chain = HeaderChain::new(Network::Regtest);
    sync_headers(&mut node, &mut chain, PATIENCE).unwrap();
    let again = sync_headers(&mut node, &mut chain, PATIENCE).unwrap();
    assert_eq!((chain.tip_height(), again.reorganized_above), (122, None));
}

#[test]
fn inverse_the_chain_that_a_caller_builds_is_the_one_of_the_file() {
    let mut node = call(start(0, NEVER));
    let mut chain = HeaderChain::new(Network::Regtest);
    sync_headers(&mut node, &mut chain, PATIENCE).unwrap();
    let hashes: Vec<_> = (0..=122).map(|height| chain.hash_at(height).unwrap()).collect();
    assert_eq!(hashes, sample().iter().map(Block::block_hash).collect::<Vec<_>>());
}

#[test]
fn derived_the_chain_grows_with_the_time_and_stops_at_the_end_of_the_file() {
    let mut chain = Chain::new(sample(), 10, Duration::from_secs(5));
    let mut height_after = |seconds| {
        chain.started_at(Instant::now().checked_sub(Duration::from_secs(seconds)).unwrap());
        chain.height()
    };
    assert_eq!([0, 6, 26, 51, 500].map(&mut height_after), [112, 113, 117, 122, 122]);
}

/// "None to come, so no time between two" is a fair thing to ask, and a test that is in a hurry counts in microseconds.
#[test]
fn neutral_no_time_between_two_blocks_is_a_chain_that_is_whole() {
    let height_of = |to_come, time| Chain::new(sample(), to_come, time).height();
    assert_eq!([0, 10, 1_000].map(|to_come| height_of(to_come, Duration::ZERO)), [122; 3]);
    let mut chain = Chain::new(sample(), 10, Duration::from_micros(500));
    chain.started_at(Instant::now().checked_sub(Duration::from_secs(1)).unwrap());
    assert_eq!(chain.height(), 122);
}
