use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::thread::JoinHandle;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::message::{HeadersMessage, NetworkMessage};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{answer_routine_message, complete_handshake};
use bitcoin2050_p2p::v2_transport::Role;
use bitcoin2050_primitives::{BlockHeader, hex};

use super::*;
use crate::headers::Update;

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

const HEADER_BYTES: usize = 80;

/// A file of its own for each test, removed at the end.
struct TestFile(PathBuf);

impl TestFile {
    fn new(name: &str) -> TestFile {
        TestFile(std::env::temp_dir().join(format!("headers-{}-{name}", std::process::id())))
    }

    fn open(&self) -> Headers {
        Headers::open(&self.0, Network::Regtest).unwrap()
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(&self.0).unwrap()
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn read(lines: &str) -> Vec<BlockHeader> {
    let headers = lines.lines().map(|line| hex::decode(line).unwrap());
    headers.map(|bytes| BlockHeader::decode_exact(&bytes).unwrap()).collect()
}

/// The headers after the first block, and those of a branch that has more work.
fn headers() -> Vec<BlockHeader> {
    read(include_str!("../../sample/headers.hex")).split_off(1)
}

/// The same chain without its last blocks, then others.
fn other_branch() -> Vec<BlockHeader> {
    read(include_str!("../../sample/other-branch.hex")).split_off(1)
}

fn encoded(headers: &[BlockHeader]) -> Vec<u8> {
    headers.iter().flat_map(BlockHeader::encode).collect()
}

/// A node with these headers: it sends those after the ones that the caller has, and gives how many it sent.
fn node_with(headers: Vec<BlockHeader>) -> (PeerConnection, JoinHandle<usize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address: SocketAddr = listener.local_addr().unwrap();
    let node = std::thread::spawn(move || {
        let settings = ConnectionSettings::new(Network::Regtest, PATIENCE);
        let mut caller = PeerConnection::accept(&listener, &settings).unwrap();
        let me = LocalNode::client(UserAgent::new(b"/node:1.0/".to_vec()).unwrap());
        complete_handshake(&mut caller, &me, Role::Responder, PATIENCE).unwrap();
        let mut sent = 0;
        while let Ok(message) = caller.receive() {
            let NetworkMessage::GetHeaders(request) = message else {
                answer_routine_message(&mut caller, message).unwrap();
                continue;
            };
            let known = request.locator.hashes();
            let after = headers.iter().rposition(|header| known.contains(&header.block_hash()));
            let answer = headers[after.map_or(0, |place| place + 1)..].to_vec();
            sent += answer.len();
            caller.send(&NetworkMessage::Headers(HeadersMessage::new(answer).unwrap())).unwrap();
        }
        sent
    });
    let me = LocalNode::client(UserAgent::new(b"/my-headers:0.1/".to_vec()).unwrap());
    (call_node(address, Network::Regtest, &me, PATIENCE).unwrap(), node)
}

/// Asks a node that has these headers, keeps them, and gives what changed and how many came.
fn update(file: &TestFile, headers: Vec<BlockHeader>) -> (Update, usize) {
    let (mut node, sent) = node_with(headers);
    let mut ours = file.open();
    let update = ours.sync(&mut node).unwrap();
    ours.keep_up_to(ours.chain.tip_height()).unwrap();
    drop(node);
    (update, sent.join().unwrap())
}

#[test]
fn passing_the_whole_chain_is_got_and_kept() {
    let file = TestFile::new("passing");
    let (changed, sent) = update(&file, headers());
    assert_eq!((changed, sent), (Update { shared_height: 0, replaced: 0 }, 122));
    assert!(file.bytes() == encoded(&headers()));
}

#[test]
fn neutral_a_second_time_only_the_new_headers_are_sent() {
    let file = TestFile::new("neutral");
    update(&file, headers()[..100].to_vec());
    let (changed, sent) = update(&file, headers());
    assert_eq!((changed, sent), (Update { shared_height: 100, replaced: 0 }, 22));
    let (changed, sent) = update(&file, headers());
    assert_eq!((changed, sent), (Update { shared_height: 122, replaced: 0 }, 0));
    assert!(file.bytes() == encoded(&headers()));
}

#[test]
fn breaking_a_header_without_its_work_ends_the_exchange() {
    let file = TestFile::new("work");
    let mut changed = headers();
    let last = changed.last_mut().unwrap();
    while bitcoin2050_p2p::proof_of_work::check_proof_of_work(last, Network::Regtest).is_ok() {
        last.nonce += 1;
    }
    let (mut node, _) = node_with(changed);
    let refusal = file.open().sync(&mut node).unwrap_err().to_string();
    let expected = "header at height 122: hash 895702aab035f4ff4c316fc46c07dc29d309f625f814bb91e2b5680b365b0b55 is above the target of bits 0x207fffff";
    assert_eq!(refusal, expected);
    assert!(!file.0.exists());
}

#[test]
fn breaking_a_file_that_is_something_else_is_refused_and_kept() {
    let file = TestFile::new("notes");
    let notes = "my notes, which are longer than one header is. ".repeat(4);
    std::fs::write(&file.0, &notes).unwrap();
    let refusal = Headers::open(&file.0, Network::Regtest).err().unwrap().to_string();
    let expected = "this is no file of the headers of this network: ";
    assert!(refusal.starts_with(expected), "{refusal}");
    assert_eq!(file.bytes(), notes.as_bytes());
    // Shorter than one header, it could pass for a file that was cut, and be written over.
    for short in ["my passwords, 23 bytes\n", "abc"] {
        std::fs::write(&file.0, short).unwrap();
        let refusal = Headers::open(&file.0, Network::Regtest).err().unwrap().to_string();
        assert_eq!(refusal, "this is no file of headers");
        assert_eq!(file.bytes(), short.as_bytes());
    }
}

/// One bit that the disk changed: it is their file, and they know what to do with it.
#[test]
fn breaking_a_damaged_file_is_said_to_be_damaged() {
    let file = TestFile::new("damaged");
    let mut bytes = encoded(&headers());
    bytes[50 * HEADER_BYTES + 10] ^= 1;
    std::fs::write(&file.0, &bytes).unwrap();
    let refusal = Headers::open(&file.0, Network::Regtest).err().unwrap().to_string();
    let expected =
        "this file is damaged, delete it and the node gives all of it again: header at height 51 ";
    assert!(refusal.starts_with(expected), "{refusal}");
    assert_eq!(file.bytes(), bytes);
}

/// After a power cut, the file may have its new length, and zeros in the place of the last headers.
#[test]
fn inverse_a_file_that_ends_with_zeros_is_completed() {
    let file = TestFile::new("zeros");
    let all = headers();
    for zeros in [30, HEADER_BYTES, 2 * HEADER_BYTES, 2 * HEADER_BYTES + 30] {
        std::fs::write(&file.0, [encoded(&all[..100]), vec![0; zeros]].concat()).unwrap();
        let (mut node, sender) = node_with(all.clone());
        let mut kept = file.open();
        assert_eq!(kept.chain.tip_height(), 100, "{zeros} zeros");
        kept.sync(&mut node).unwrap();
        kept.keep_up_to(kept.chain.tip_height()).unwrap();
        drop(node);
        assert_eq!(sender.join().unwrap(), all.len() - 100);
        assert_eq!(file.bytes(), encoded(&all));
    }
}

#[test]
fn breaking_two_programs_do_not_write_in_the_same_file() {
    let file = TestFile::new("two");
    let first = file.open();
    let refusal = Headers::open(&file.0, Network::Regtest).err().unwrap().to_string();
    assert_eq!(refusal, "another program is using this file");
    drop(first);
    file.open();
}

/// The power failed in the middle of a write: what is whole stays, and the rest is asked for again.
#[test]
fn inverse_a_file_that_was_cut_is_completed() {
    let file = TestFile::new("cut");
    std::fs::write(&file.0, &encoded(&headers())[..90 * HEADER_BYTES + 33]).unwrap();
    let (changed, sent) = update(&file, headers());
    assert_eq!((changed, sent), (Update { shared_height: 90, replaced: 0 }, 32));
    assert!(file.bytes() == encoded(&headers()));
    // So does a file that was cut in its first header.
    std::fs::write(&file.0, &encoded(&headers())[..33]).unwrap();
    update(&file, headers());
    assert!(file.bytes() == encoded(&headers()));
    // A piece after the last header goes away, even when nothing new comes.
    std::fs::write(&file.0, [encoded(&headers()), vec![1; 33]].concat()).unwrap();
    update(&file, headers());
    assert!(file.bytes() == encoded(&headers()));
}

/// A lock that is a link would make a file where somebody else wants one, `/etc/nologin` for example.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_file_is_not_followed() {
    let (file, elsewhere) = (TestFile::new("link"), TestFile::new("elsewhere"));
    let nowhere = TestFile::new("nowhere");
    std::fs::write(&elsewhere.0, encoded(&headers())).unwrap();
    let lock = PathBuf::from(format!("{}.lock", file.0.display()));
    for (ours, target) in [(&lock, &nowhere), (&file.0, &elsewhere)] {
        std::os::unix::fs::symlink(&target.0, ours).unwrap();
        let refusal = Headers::open(&file.0, Network::Regtest).err().unwrap().to_string();
        assert_eq!(refusal, "a link is in the place of this file");
        std::fs::remove_file(ours).unwrap();
    }
    assert!(!nowhere.0.exists());
}

/// Another branch has more work: the file follows it, and the count is the one of its blocks.
#[test]
fn derived_a_branch_that_wins_takes_the_place_of_ours() {
    let file = TestFile::new("branch");
    let (ours, theirs) = (headers(), other_branch());
    let shared = ours.iter().zip(&theirs).take_while(|(ours, theirs)| ours == theirs).count();
    let (longer, shorter) = if theirs.len() > ours.len() { (theirs, ours) } else { (ours, theirs) };
    assert!(shared < shorter.len() && shorter.len() < longer.len());
    update(&file, shorter.clone());
    let (changed, _) = update(&file, longer.clone());
    let replaced = u32::try_from(shorter.len() - shared).unwrap();
    assert_eq!(changed, Update { shared_height: u32::try_from(shared).unwrap(), replaced });
    assert!(file.bytes() == encoded(&longer));
}

/// Stopped between the moment when a branch wins and the one when the file follows it, the program still knows that blocks were lost, and
/// from where. A second branch that wins meanwhile, from lower down, moves that place.
#[test]
fn inverse_blocks_that_lost_are_known_until_the_file_follows() {
    let file = TestFile::new("lost");
    let ours = headers();
    update(&file, ours[..100].to_vec());
    for (fork, length) in [(97, 101), (95, 102)] {
        let mut theirs = ours[..fork].to_vec();
        while theirs.len() < length {
            theirs.push(follower(theirs.last().unwrap(), u32::try_from(length).unwrap()));
        }
        let fork = u32::try_from(fork).unwrap();
        let (mut node, _) = node_with(theirs.clone());
        let mut kept = file.open();
        assert!(!kept.has_lost_blocks() || kept.kept_height() == 97);
        kept.sync(&mut node).unwrap();
        drop(kept); // stopped here
        let mut kept = file.open();
        assert_eq!((kept.has_lost_blocks(), kept.kept_height()), (true, fork));
        assert_eq!(kept.chain.tip_height(), fork);
        let (mut node, _) = node_with(theirs.clone());
        kept.sync(&mut node).unwrap();
        assert_eq!((kept.has_lost_blocks(), kept.kept_height()), (true, fork));
        if length == 102 {
            kept.keep_up_to(102).unwrap();
            assert!(!kept.has_lost_blocks() && file.bytes() == encoded(&theirs));
        }
    }
    let kept = file.open();
    assert_eq!((kept.has_lost_blocks(), kept.kept_height()), (false, 102));
}

/// A header of ours after this one. `mark` makes it another than the others of that height.
fn follower(parent: &BlockHeader, mark: u32) -> BlockHeader {
    let mut header = *parent;
    header.previous_block_hash = parent.block_hash();
    header.time = parent.time + mark;
    while bitcoin2050_p2p::proof_of_work::check_proof_of_work(&header, Network::Regtest).is_err() {
        header.nonce += 1;
    }
    header
}

/// A node gives two thousand headers, says that there are more, and hangs up. The next time, the check sees those too.
#[test]
fn breaking_headers_of_a_node_that_hung_up_are_checked_later() {
    let file = TestFile::new("hung-up");
    let mut many = headers()[..1].to_vec();
    while many.len() < 2_000 {
        many.push(follower(many.last().unwrap(), 1));
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let first_ones = many.clone();
    let liar = std::thread::spawn(move || {
        let settings = ConnectionSettings::new(Network::Regtest, PATIENCE);
        let mut caller = PeerConnection::accept(&listener, &settings).unwrap();
        let me = LocalNode::client(UserAgent::new(b"/node:1.0/".to_vec()).unwrap());
        complete_handshake(&mut caller, &me, Role::Responder, PATIENCE).unwrap();
        while !matches!(caller.receive().unwrap(), NetworkMessage::GetHeaders(_)) {}
        caller.send(&NetworkMessage::Headers(HeadersMessage::new(first_ones).unwrap())).unwrap();
        while !matches!(caller.receive().unwrap(), NetworkMessage::GetHeaders(_)) {}
    });
    let mut ours = file.open().with_check(|chain, above| match above {
        0 if chain.tip_height() >= 2_000 => Err("not those of this network".into()),
        _ => Ok(()),
    });
    let me = LocalNode::client(UserAgent::new(b"/my-headers:0.1/".to_vec()).unwrap());
    let mut node = call_node(address, Network::Regtest, &me, PATIENCE).unwrap();
    assert_eq!(ours.sync(&mut node).unwrap_err().to_string(), "the peer closed the connection");
    liar.join().unwrap();
    let (mut node, _) = node_with(many);
    assert_eq!(ours.sync(&mut node).unwrap_err().to_string(), "not those of this network");
    assert_eq!(ours.chain.tip_height(), 0);
}

/// A check of our own refuses what comes: nothing of it stays, and another node is heard as if this one had never been.
#[test]
fn breaking_headers_that_fail_your_own_check_are_forgotten() {
    let file = TestFile::new("check");
    update(&file, headers()[..100].to_vec());
    let mut ours = file.open().with_check(|chain, above| {
        assert_eq!(above, 100);
        if chain.tip_height() > 110 { Err("too many at once".into()) } else { Ok(()) }
    });
    let (mut liar, _) = node_with(headers());
    assert_eq!(ours.sync(&mut liar).unwrap_err().to_string(), "too many at once");
    assert_eq!((ours.chain.tip_height(), ours.kept_height()), (100, 100));
    let (mut other, _) = node_with(headers()[..105].to_vec());
    ours.sync(&mut other).unwrap();
    ours.keep_up_to(105).unwrap();
    assert!(file.bytes() == encoded(&headers()[..105]));
}

/// Another thread starts programs, and each has a copy of our lock for an instant: the file that we had just closed was said to be used by another program.
#[cfg(unix)]
#[test]
fn neutral_a_file_that_was_let_go_is_free_while_programs_start() {
    let file = TestFile::new("starting");
    let refusals: Vec<String> = starting::while_programs_start(|| {
        let opened = (0..2_000).map(|_| Headers::open(&file.0, Network::Regtest));
        opened.filter_map(|headers| Some(headers.err()?.to_string())).collect()
    });
    assert_eq!(refusals, Vec::<String>::new());
}

/// A file that is refused is let go as well: the next one who opens it learns what is wrong with it, and not that it is used.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_was_refused_is_free_while_programs_start() {
    let file = TestFile::new("refused-starting");
    std::fs::write(&file.0, "a letter").unwrap();
    let mut refusals: Vec<String> = starting::while_programs_start(|| {
        let opened = (0..2_000).map(|_| Headers::open(&file.0, Network::Regtest));
        opened.map(|headers| headers.err().unwrap().to_string()).collect()
    });
    refusals.dedup();
    assert_eq!(refusals, ["this is no file of headers"]);
}
