use std::fs;
use std::path::PathBuf;

use bitcoin2050_block_files::{BlockHash, IndexedBlock, NetworkMagic, NodeChain, encode_record};
use bitcoin2050_consensus::{Network, NetworkParameters, check_proof_of_work};
use bitcoin2050_primitives::BlockHeader;

use super::*;
use crate::follower::Change;

fn sample() -> NodeChain {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap()
}

/// The folder of a node that writes one block after the other, removed at the end.
struct Node {
    folder: PathBuf,
    chain: NodeChain,
}

impl Node {
    /// It has the chain up to `last_height`.
    fn at(name: &str, last_height: u32) -> Self {
        let folder =
            std::env::temp_dir().join(format!("follow-node-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let node = Self { folder, chain: sample() };
        for (_, block) in node.chain.blocks().filter(|(height, _)| *height <= last_height) {
            node.write(0, block);
        }
        node
    }

    fn write(&self, file_number: u32, block: &IndexedBlock) {
        self.write_bytes(file_number, &self.bytes_of(block));
    }

    fn bytes_of(&self, block: &IndexedBlock) -> Vec<u8> {
        self.chain.reader().read_block(block).unwrap().bytes.to_vec()
    }

    fn write_bytes(&self, file_number: u32, bytes: &[u8]) {
        let path = self.folder.join(format!("blk{file_number:05}.dat"));
        let mut file = fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(&encode_record(NetworkMagic::REGTEST, bytes).unwrap()).unwrap();
    }

    fn block(&self, height: u32) -> &IndexedBlock {
        self.chain.block_at(height).unwrap()
    }

    fn follower(&self) -> Follower {
        self.follower_from(0, None)
    }

    fn follower_from(&self, blocks_on_top: usize, last_treated: Option<News>) -> Follower {
        Follower::open(&self.folder, NetworkMagic::REGTEST, blocks_on_top, last_treated).unwrap()
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn came(height: u32, block: &IndexedBlock) -> News {
    News { change: Change::Came, height: height as usize, block_hash: block.block_hash }
}

fn went(height: u32, block: &IndexedBlock) -> News {
    News { change: Change::Went, height: height as usize, block_hash: block.block_hash }
}

#[test]
fn passing_each_new_block_is_said_once() {
    let node = Node::at("passing", 100);
    let mut follower = node.follower();
    node.write(0, node.block(101));
    node.write(0, node.block(102));
    let expected = [came(101, node.block(101)), came(102, node.block(102))];
    assert_eq!(follower.news().unwrap(), expected);
    assert_eq!(follower.news().unwrap(), []);
}

/// The node fills a file, and starts the next one.
#[test]
fn passing_a_new_file_is_followed_too() {
    let node = Node::at("files", 100);
    let mut follower = node.follower();
    for (file_number, height) in [(1, 101), (2, 102), (2, 103)] {
        node.write(file_number, node.block(height));
        assert_eq!(follower.news().unwrap(), [came(height, node.block(height))]);
    }
}

/// The node stops, and starts again on another branch: two blocks go, the last one first.
#[test]
fn inverse_the_blocks_of_a_lost_branch_go_from_the_last_one() {
    let node = Node::at("branch", 100);
    let mut follower = node.follower();
    fs::remove_file(node.folder.join("blk00000.dat")).unwrap();
    for height in 0..=98 {
        node.write(0, node.block(height));
    }
    let gone = [went(100, node.block(100)), went(99, node.block(99))];
    assert_eq!(follower.news().unwrap(), gone);
}

#[test]
fn breaking_a_folder_without_the_first_blocks_is_refused() {
    let node = Node::at("breaking", 0);
    fs::remove_file(node.folder.join("blk00000.dat")).unwrap();
    let refusal = |node: &Node| {
        Follower::open(&node.folder, NetworkMagic::REGTEST, 0, None).err().unwrap().to_string()
    };
    assert!(refusal(&node).ends_with("has no blk*.dat file: give the folder `blocks` of the node"));
    node.write(0, node.block(50));
    node.write(0, node.block(70));
    assert_eq!(
        refusal(&node),
        "the first block of the network is not in the files: the node deletes its old blocks, or blk00000.dat is missing"
    );
}

/// The node was killed while it filled its file, and has forgotten the blocks 4 to 90. It goes on from the third one, over them: a long
/// piece of the old chain is still there.
#[test]
fn neutral_a_longer_piece_of_an_old_chain_is_not_followed() {
    let node = Node::at("killed", 3);
    let mut follower = node.follower();
    for height in 20..=90 {
        node.write(0, node.block(height));
    }
    assert_eq!(follower.news().unwrap(), []);
    node.write(1, node.block(4));
    assert_eq!(follower.news().unwrap(), [came(4, node.block(4))]);
}

#[test]
fn neutral_nothing_is_said_while_nothing_comes() {
    let node = Node::at("neutral", 100);
    let mut follower = node.follower();
    for _ in 0..3 {
        assert_eq!(follower.news().unwrap(), []);
    }
}

/// The node takes a block, then two others that make it lose.
#[test]
fn inverse_a_block_that_loses_goes_before_the_others_come() {
    let sample = sample();
    let lost = &sample.stale_blocks()[0];
    let (parent_height, _) = sample.find(&lost.previous_block_hash).unwrap();
    let node = Node::at("inverse", parent_height);
    let mut follower = node.follower();
    let height = parent_height + 1;
    node.write(0, lost);
    assert_eq!(follower.news().unwrap(), [came(height, lost)]);

    node.write(0, node.block(height));
    node.write(0, node.block(height + 1));
    let expected = [
        went(height, lost),
        came(height, node.block(height)),
        came(height + 1, node.block(height + 1)),
    ];
    assert_eq!(follower.news().unwrap(), expected);
}

/// The same block after another one, with its proof of work: on this network, one header out of two has it. Gives its hash too.
fn block_after(previous: BlockHash, like: &[u8]) -> (BlockHash, Vec<u8>) {
    let (header, rest) = like.split_at(80);
    let header = BlockHeader::decode_exact(header).unwrap();
    let network = NetworkParameters::for_network(Network::Regtest);
    let mut tries =
        (0..).map(|nonce| BlockHeader { previous_block_hash: previous, nonce, ..header });
    let header = tries.find(|header| check_proof_of_work(header, network).is_ok()).unwrap();
    (header.block_hash(), [&header.encode()[..], rest].concat())
}

/// Another branch wins, then the first one grows as long: the node stays where it is, and so do we. Whoever said that the first branch came
/// back would cancel an order that is paid.
#[test]
fn neutral_a_branch_that_grows_as_long_as_ours_takes_nothing_back() {
    let node = Node::at("as-long", 100);
    let mut follower = node.follower();
    let another = node.bytes_of(node.block(110));
    let (first, first_bytes) = block_after(node.block(100).block_hash, &another);
    let (second, second_bytes) = block_after(first, &another);

    node.write(0, node.block(101));
    assert_eq!(follower.news().unwrap(), [came(101, node.block(101))]);
    node.write_bytes(0, &first_bytes);
    assert_eq!(follower.news().unwrap(), []);
    node.write_bytes(0, &second_bytes);
    let news = |height, block_hash| News { change: Change::Came, height, block_hash };
    let expected = [went(101, node.block(101)), news(101, first), news(102, second)];
    assert_eq!(follower.news().unwrap(), expected);
    node.write(0, node.block(102));
    assert_eq!(follower.news().unwrap(), []);
    // The next block says which one goes on.
    node.write(0, node.block(103));
    assert_eq!(follower.news().unwrap().len(), 2 + 3);
}

/// Whoever plays the news one after the other has the chain of the node.
#[test]
fn derived_the_news_together_make_the_chain() {
    let node = Node::at("derived", 90);
    let mut follower = node.follower();
    let start = node.chain.blocks().take(91);
    let mut played: Vec<BlockHash> = start.map(|(_, block)| block.block_hash).collect();
    for height in 91..=122 {
        node.write(0, node.block(height));
        if height % 3 != 0 {
            continue;
        }
        for news in follower.news().unwrap() {
            match news.change {
                Change::Came => played.push(news.block_hash),
                Change::Went => _ = played.pop(),
                Change::Start => panic!("no start among the news"),
            }
        }
    }
    let expected = node.chain.blocks().take(121).map(|(_, block)| block.block_hash);
    assert!(played.into_iter().eq(expected));
}

/// The program stopped at block 90, and the node went on without it.
#[test]
fn passing_what_came_while_the_program_was_stopped_is_said_first() {
    let node = Node::at("stopped", 93);
    let mut follower = node.follower_from(0, Some(came(90, node.block(90))));
    assert_eq!(follower.place().unwrap().height, 90);
    let expected = [91, 92, 93].map(|height| came(height, node.block(height)));
    assert_eq!(follower.news().unwrap(), expected);
    assert_eq!(follower.news().unwrap(), []);
    let nothing_missed = node.follower_from(0, Some(came(93, node.block(93)))).news();
    assert_eq!(nothing_missed.unwrap(), []);
}

/// Three blocks lost while the program was stopped, and it is stopped again after each line: nothing is said twice, nothing is missed.
#[test]
fn inverse_stopped_after_any_line_it_goes_on_with_the_next_one() {
    let sample = sample();
    let lost = &sample.stale_blocks()[0];
    let (parent_height, _) = sample.find(&lost.previous_block_hash).unwrap();
    let height = parent_height + 1;
    let node = Node::at("again", height + 2);
    node.write(0, lost);
    let mut expected = vec![went(height, lost)];
    expected.extend((height..=height + 2).map(|height| came(height, node.block(height))));

    let mut last_line = came(height, lost).to_string();
    let mut said = Vec::new();
    for _ in 0..=expected.len() {
        let mut follower = node.follower_from(0, Some(last_line.parse().unwrap()));
        let Some(news) = follower.news().unwrap().first().copied() else { break };
        last_line = news.to_string();
        said.push(news);
    }
    assert_eq!(said, expected);
}

/// It stops before anything came: the line that it started with is enough to miss nothing.
#[test]
fn passing_the_first_line_is_a_place_to_start_from() {
    let node = Node::at("first-line", 100);
    let first_line = node.follower().place().unwrap().to_string();
    assert_eq!(first_line, format!("at 100 {}", node.block(100).block_hash));
    node.write(0, node.block(101));
    let (_, last_treated) = read_options(&["0".to_owned(), first_line]).unwrap();
    let news = node.follower_from(0, last_treated).news().unwrap();
    assert_eq!(news, [came(101, node.block(101))]);
}

/// The last block that it treated lost while it was stopped.
#[test]
fn inverse_a_block_that_lost_while_the_program_was_stopped_goes() {
    let sample = sample();
    let lost = &sample.stale_blocks()[0];
    let (parent_height, _) = sample.find(&lost.previous_block_hash).unwrap();
    let height = parent_height + 1;
    let node = Node::at("lost", height);
    node.write(0, lost);
    let mut follower = node.follower_from(0, Some(came(height, lost)));
    let expected = [went(height, lost), came(height, node.block(height))];
    assert_eq!(follower.news().unwrap(), expected);
}

/// Half a line, or none, was taken for a first start: what came while the program was stopped was never said.
#[test]
fn breaking_a_kept_line_that_was_cut_or_changed_is_told() {
    let node = Node::at("kept-line", 20);
    let last = node.folder.join("last.news");
    assert_eq!(News::read(&last), Ok(None), "the first start");
    for news in [came(19, node.block(19)), went(20, node.block(20))] {
        news.write(&last).unwrap();
        assert_eq!(News::read(&last), Ok(Some(news)));
    }
    // The disk is full while the next one is written: the line of before is still there.
    let kept = fs::read_to_string(&last).unwrap();
    fs::create_dir(node.folder.join("last.news.unfinished")).unwrap();
    assert!(came(20, node.block(20)).write(&last).is_err());
    assert_eq!(fs::read_to_string(&last).unwrap(), kept);
    for size in 0..kept.len() - 1 {
        fs::write(&last, &kept[..size]).unwrap();
        let refusal = News::read(&last).unwrap_err();
        assert!(refusal.starts_with(&format!("{}: ", last.display())), "{refusal}");
    }
}

#[test]
fn breaking_a_last_block_that_the_node_never_had_is_refused() {
    let node = Node::at("unknown", 10);
    let unknown = node.block(50).block_hash;
    for news in [came(50, node.block(50)), went(50, node.block(50))] {
        let refusal = Follower::open(&node.folder, NetworkMagic::REGTEST, 0, Some(news));
        assert_eq!(refusal.err().unwrap().to_string(), format!("this node has no block {unknown}"));
    }
    let words = |options: &[&str]| {
        let options: Vec<String> = options.iter().map(|&word| word.to_owned()).collect();
        read_options(&options).unwrap_err()
    };
    assert_eq!(words(&["-1"]), "`-1` is no number of blocks: 0, 1, 2 or more");
    let expected = "`abc`: a sign, a height and a hash are expected";
    assert_eq!(words(&["1", "abc"]), expected);
    assert_eq!(words(&["1", "+", "7", "abc"]), "abc: a hash has 64 hexadecimal digits, not 3");
    assert_eq!(words(&["1", "*", "7", "abc"]), "`*` is no sign: it is at, + or -");
    assert_eq!(words(&["1", "+", "x", "abc"]), "`x` is no height");
}

/// A block that the node refused stays in its files. Nobody builds on it: with one block to wait for, it is never said.
#[test]
fn neutral_a_block_that_nobody_builds_on_is_not_said_when_you_wait_for_another() {
    let sample = sample();
    let refused = &sample.stale_blocks()[0];
    let (parent_height, _) = sample.find(&refused.previous_block_hash).unwrap();
    let height = parent_height + 1;
    let node = Node::at("refused", parent_height);
    let mut follower = node.follower_from(1, None);
    node.write(0, refused);
    assert_eq!(follower.news().unwrap(), [came(parent_height, node.block(parent_height))]);
    node.write(0, node.block(height));
    assert_eq!(follower.news().unwrap(), []);
    node.write(0, node.block(height + 1));
    assert_eq!(follower.news().unwrap(), [came(height, node.block(height))]);
}

/// The program opens the chain while the node writes: whatever the moment, the last block is known in the end.
#[test]
fn derived_a_block_that_comes_during_the_opening_is_not_forgotten() {
    let node = Node::at("opening", 100);
    let whole = fs::read(node.folder.join("blk00000.dat")).unwrap();
    for _ in 0..40 {
        fs::write(node.folder.join("blk00000.dat"), &whole).unwrap();
        let mut follower = thread::scope(|scope| {
            scope.spawn(|| (101..=122).for_each(|height| node.write(0, node.block(height))));
            node.follower()
        });
        follower.news().unwrap();
        assert_eq!(follower.place().unwrap().height, 122);
    }
}
