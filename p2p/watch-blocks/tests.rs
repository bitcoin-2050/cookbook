use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::message::ServiceFlags;
use bitcoin2050_p2p::session::complete_handshake;
use bitcoin2050_p2p::v2_transport::Role;

use super::*;
use crate::test_node::{Node, on_another_branch, sample};
use crate::watch::catch_up;

const SHORT_PATIENCE: Duration = Duration::from_millis(300);

/// The file of the watcher, removed at the end.
struct TestFile(PathBuf);

impl TestFile {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("watch-blocks-{}-{name}", std::process::id())))
    }

    fn watcher(&self) -> Watcher {
        Watcher::new(Headers::open(&self.0, Network::Regtest).unwrap())
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What is told when the node is called now.
fn news(node: &Node, watcher: &mut Watcher) -> Vec<News> {
    let mut told = Vec::new();
    let tell = |news| {
        told.push(news);
        Ok(())
    };
    catch_up(&mut node.call(), watcher, PATIENCE, tell).unwrap();
    told
}

fn news_of(blocks: &[Block], first_height: u32) -> Vec<News> {
    let news =
        |(height, block): (u32, &Block)| News::Block { height, block: Box::new(block.clone()) };
    (first_height..).zip(blocks).map(news).collect()
}

#[test]
fn passing_each_new_block_is_told_as_it_comes() {
    let blocks = sample();
    let node = Node::with(&blocks[..100], ServiceFlags::NETWORK);
    let file = TestFile::new("passing");
    let (sender, told) = std::sync::mpsc::channel();
    let mut watcher = file.watcher();
    assert_eq!(news(&node, &mut watcher), []);
    let mut connection = node.call();
    thread::spawn(move || {
        let tell = |news| Ok(sender.send(news)?);
        let _ = watch(&mut connection, &mut watcher, SHORT_PATIENCE, tell); // until the test is over
    });
    for count in [101, 102, 105] {
        node.has(&blocks[..count]);
        let known = [100, 101, 102, 105].iter().rev().find(|known| **known < count).unwrap();
        for expected in news_of(&blocks[*known..count], u32::try_from(*known).unwrap()) {
            assert_eq!(told.recv_timeout(PATIENCE).unwrap(), expected);
        }
    }
}

/// The node stops before we have seen any block, and four are mined meanwhile.
#[test]
fn passing_blocks_that_came_while_the_node_was_away_are_told() {
    let blocks = sample();
    let node = Node::with(&blocks[..100], ServiceFlags::NETWORK);
    let file = TestFile::new("away");
    let mut watcher = file.watcher();
    assert_eq!(news(&node, &mut watcher), []);
    node.has(&blocks[..105]);
    assert_eq!(news(&node, &mut watcher), news_of(&blocks[100..105], 100));
    assert_eq!(news(&node, &mut watcher), []);
    // The program was off this time.
    drop(watcher);
    node.has(&blocks[..107]);
    assert_eq!(news(&node, &mut file.watcher()), news_of(&blocks[105..107], 105));
}

/// The first block of a chain of tests is new, even when there was nothing before it.
/// The file was damaged on Saturday, and the program says to delete it: the blocks of the weekend were never shown.
#[test]
fn breaking_a_file_that_was_lost_costs_no_block_when_the_last_height_is_given() {
    let blocks = sample();
    let node = Node::with(&blocks[..100], ServiceFlags::NETWORK);
    let file = TestFile::new("lost");
    let watcher = |height| {
        let watcher = watcher_in(&file.0, Network::Regtest, height);
        watcher.map_err(|error| error.to_string())
    };
    assert_eq!(news(&node, &mut watcher(None).unwrap()), []);
    let mut damaged = std::fs::read(&file.0).unwrap();
    damaged[4_000] ^= 1;
    std::fs::write(&file.0, damaged).unwrap();
    let refusal = watcher(None).err().unwrap();
    assert!(refusal.ends_with("Its last block was 99"), "{refusal}");
    std::fs::remove_file(&file.0).unwrap();
    assert!(watcher(Some("the last one")).err().unwrap().starts_with("the last one: "));
    node.has(&blocks[..105]);
    let told = news(&node, &mut watcher(Some("99")).unwrap());
    assert_eq!(told, news_of(&blocks[90..105], 90));
}

#[test]
fn neutral_a_chain_that_starts_from_nothing_is_a_chain() {
    let blocks = sample();
    let node = Node::with(&blocks[..1], ServiceFlags::NETWORK);
    let file = TestFile::new("empty");
    let mut watcher = file.watcher();
    assert_eq!(news(&node, &mut watcher), []);
    node.has(&blocks[..3]);
    assert_eq!(news(&node, &mut watcher), news_of(&blocks[1..3], 1));
}

/// We are stopped while a block is being told: it is told again, and those after it too.
#[test]
fn inverse_a_block_that_was_not_told_to_the_end_is_told_again() {
    let blocks = sample();
    let node = Node::with(&blocks[..100], ServiceFlags::NETWORK);
    let file = TestFile::new("stopped");
    let mut watcher = file.watcher();
    assert_eq!(news(&node, &mut watcher), []);
    node.has(&blocks[..104]);
    let mut count = 0;
    let stopped = catch_up(&mut node.call(), &mut watcher, PATIENCE, |_| {
        count += 1;
        if count == 3 { Err("the power has failed".into()) } else { Ok(()) }
    });
    assert_eq!(stopped.unwrap_err().to_string(), "the power has failed");
    drop(watcher);
    assert_eq!(news(&node, &mut file.watcher()), news_of(&blocks[102..104], 102));
}

#[test]
fn derived_a_branch_that_wins_is_told_from_the_block_that_both_share() {
    let blocks = sample();
    let node = Node::with(&blocks[..103], ServiceFlags::NETWORK);
    let file = TestFile::new("branch");
    let mut watcher = file.watcher();
    assert_eq!(news(&node, &mut watcher), []);
    let mut branch = blocks[..101].to_vec();
    for block in &blocks[101..104] {
        let parent = branch.last().unwrap().block_hash();
        branch.push(on_another_branch(block, parent));
    }
    node.has(&branch);
    let mut expected = vec![News::Replaced { above: 100 }];
    expected.extend(news_of(&branch[101..], 101));
    assert_eq!(news(&node, &mut watcher), expected);
    assert_eq!(
        line_for(&expected[0]),
        "the blocks above 100 lost their place: another branch follows"
    );
}

/// The last three of the sample lose their place, and four others take it.
fn two_branches() -> (Vec<Block>, Vec<Block>) {
    let blocks = sample();
    let mut branch = blocks[..101].to_vec();
    for block in &blocks[101..105] {
        let parent = branch.last().unwrap().block_hash();
        branch.push(on_another_branch(block, parent));
    }
    (blocks[..103].to_vec(), branch)
}

/// The database is full, or the program is stopped, at any one of the five pieces of news that a branch brings. It is told again, by the same
/// program and by the next one: the blocks that lost never stay counted.
#[test]
fn inverse_news_that_nobody_could_take_is_told_again() {
    let (ours, theirs) = two_branches();
    let mut expected = vec![News::Replaced { above: 100 }];
    expected.extend(news_of(&theirs[101..], 101));
    for starts_again in [false, true] {
        for taken in 0..expected.len() {
            let node = Node::with(&ours, ServiceFlags::NETWORK);
            let file = TestFile::new(&format!("full-{taken}-{starts_again}"));
            let mut watcher = file.watcher();
            assert_eq!(news(&node, &mut watcher), []);
            node.has(&theirs);
            let mut told = Vec::new();
            let refused = catch_up(&mut node.call(), &mut watcher, PATIENCE, |news| {
                if told.len() == taken {
                    return Err("the database is full".into());
                }
                told.push(news);
                Ok(())
            });
            assert_eq!(refused.unwrap_err().to_string(), "the database is full");
            assert_eq!(told, expected[..taken]);
            if starts_again {
                drop(watcher);
                watcher = file.watcher();
            }
            assert_eq!(news(&node, &mut watcher), expected[taken..], "{taken}, {starts_again}");
        }
    }
}

/// While the news of a branch waits, another one wins, or the first one comes back.
#[test]
fn inverse_two_branches_before_the_news_is_taken_are_told_as_one() {
    let (ours, theirs) = two_branches();
    let come_back = sample()[..106].to_vec();
    let node = Node::with(&ours, ServiceFlags::NETWORK);
    let file = TestFile::new("back");
    let mut watcher = file.watcher();
    assert_eq!(news(&node, &mut watcher), []);
    node.has(&theirs);
    let full = catch_up(&mut node.call(), &mut watcher, PATIENCE, |_| Err("full".into()));
    assert_eq!(full.unwrap_err().to_string(), "full");
    node.has(&come_back);
    // Whoever listens may have forgotten our blocks before the error: they are all told again.
    let mut expected = vec![News::Replaced { above: 100 }];
    expected.extend(news_of(&come_back[101..], 101));
    assert_eq!(news(&node, &mut watcher), expected);
}

/// You try your program on a chain of your own, that has its first block alone. Stopped, then started two blocks later, it misses neither.
#[test]
fn inverse_blocks_that_came_after_block_0_while_we_were_off_are_told() {
    let blocks = sample();
    let node = Node::with(&blocks[..1], ServiceFlags::NETWORK);
    let file = TestFile::new("block-0");
    assert_eq!(news(&node, &mut file.watcher()), []);
    node.has(&blocks[..3]);
    assert_eq!(news(&node, &mut file.watcher()), news_of(&blocks[1..3], 1));
}

/// Started for the first time when the node was away, or stopped before the headers were all there: the next time is still the first.
#[test]
fn neutral_a_first_time_that_did_not_end_is_a_first_time() {
    let blocks = sample();
    let node = Node::with(&blocks[..100], ServiceFlags::NETWORK);
    let file = TestFile::new("first");
    drop(file.watcher());
    let mut unfinished = file.0.clone().into_os_string();
    unfinished.push(".unfinished");
    std::fs::write(&unfinished, blocks[1].header.encode()).unwrap();
    assert_eq!(news(&node, &mut file.watcher()), []);
    assert!(!std::fs::exists(&unfinished).unwrap());
    node.has(&blocks[..101]);
    assert_eq!(news(&node, &mut file.watcher()), news_of(&blocks[100..101], 100));
}

#[test]
fn breaking_a_node_that_leaves_ends_the_watch() {
    let file = TestFile::new("leaves");
    let mut watcher = file.watcher();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let leaving = thread::spawn(move || {
        let settings = ConnectionSettings::new(Network::Regtest, PATIENCE);
        let mut caller = PeerConnection::accept(&listener, &settings).unwrap();
        let me = LocalNode::client(UserAgent::new(b"/node:1.0/".to_vec()).unwrap());
        complete_handshake(&mut caller, &me, Role::Responder, PATIENCE).unwrap();
        caller.shutdown().unwrap();
    });
    let ended =
        watch(&mut test_node::call(address), &mut watcher, PATIENCE, |_| panic!("nothing is new"));
    assert_eq!(ended.unwrap_err().to_string(), "the peer closed the connection");
    leaving.join().unwrap();
}

/// Two outputs of nearly 2^63 satoshis each: a node may send that, and no block of a chain has it.
#[test]
fn breaking_an_amount_that_cannot_be_is_no_reason_to_stop() {
    let mut block = sample().swap_remove(50);
    assert!(
        line_for(&news_of(&[block.clone()], 50)[0]).ends_with("for its miner: 50.00000000 BTC")
    );
    let output = block.transactions[0].outputs[0].clone();
    block.transactions[0].outputs = vec![output.clone(), output.clone(), output];
    // The first three go round the largest number, and come back to 1.
    for amounts in [[i64::MAX, i64::MAX, 3], [21_000_000 * 100_000_000, 1, 0], [-1, 0, 0]] {
        for (output, amount) in block.transactions[0].outputs.iter_mut().zip(amounts) {
            output.value = SerializedAmount(amount);
        }
        assert_eq!(earned(&block), None);
        let line = line_for(&news_of(&[block.clone()], 50)[0]);
        assert!(line.ends_with("transactions: 1, for its miner: an impossible amount"), "{line}");
    }
}

#[test]
fn derived_a_node_that_is_away_is_called_less_and_less() {
    let mut pauses = vec![SHORTEST_PAUSE];
    for _ in 0..8 {
        pauses.push(next_pause(pauses[pauses.len() - 1], Duration::ZERO));
    }
    let pauses: Vec<u64> = pauses.iter().map(Duration::as_secs).collect();
    assert_eq!(pauses, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    assert_eq!(next_pause(LONGEST_PAUSE, 2 * LONGEST_PAUSE), SHORTEST_PAUSE);
}

/// We were away for 400 blocks. A node that keeps everything gives them all, and another one its last 288.
#[test]
fn derived_after_a_long_time_a_small_node_gives_what_it_still_has() {
    let mut chain = sample()[..100].to_vec();
    let old_chain = chain.clone();
    while chain.len() < 500 {
        let last = &chain[chain.len() - 1];
        chain.push(on_another_branch(last, last.block_hash()));
    }
    for (services, first_told) in
        [(ServiceFlags::NETWORK, 100_u32), (ServiceFlags::NETWORK_LIMITED, 212)]
    {
        let node = Node::with(&old_chain, services);
        let file = TestFile::new(&format!("long-{first_told}"));
        let mut watcher = file.watcher();
        assert_eq!(news(&node, &mut watcher), []);
        node.has(&chain);
        let mut told = news(&node, &mut watcher);
        if first_told > 100 {
            assert_eq!(told.remove(0), News::TooOld { up_to: first_told - 1 });
        }
        assert!(told == news_of(&chain[first_told as usize..], first_told));
    }
}
