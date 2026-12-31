use std::fs;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};
use bitcoin2050_primitives::Block;
use sample_node::{
    Refused, SampleNode, blocks, empty_block_after, mined_again, record_places, sample_folder,
    too_rich,
};

use super::*;
use branches::is_next_block_lost;
use whole_chain::WholeChain;

#[path = "../shared/sample_node.rs"]
mod sample_node;

fn verdict_on(folder: &Path) -> Result<WholeChain, String> {
    validate(folder, network_called("regtest").unwrap())
}

/// The height, and the number of coins that are left.
fn reached(folder: &Path) -> (u32, usize) {
    let chain = verdict_on(folder).unwrap();
    (chain.validated.tip.height, chain.validated.chain.set.coin_count())
}

#[test]
fn passing_the_chain_of_the_sample_is_valid_to_its_end() {
    let chain = verdict_on(&sample_folder()).unwrap();
    assert_eq!((chain.validated.tip.height, chain.validated.unlinked_block_count), (122, 0));
    assert!(chain.refused.is_empty());
}

/// One bit of a transaction, on the disk: the block no longer holds what its header says.
#[test]
fn breaking_one_byte_of_a_block_is_found_with_its_height_and_its_rule() {
    let node = SampleNode::of_the_sample();
    for height in [113, 122] {
        let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
        let block = chain.block_at(height).unwrap();
        let start = usize::try_from(block.location.block_offset_bytes()).unwrap();
        let mut bytes = fs::read(sample_folder().join("blk00000.dat")).unwrap();
        bytes[start + 200] ^= 1;
        fs::write(node.blocks().join("blk00000.dat"), bytes).unwrap();
        let error = verdict_on(&node.blocks()).err().unwrap();
        let expected = format!("invalid block {} at height {height}: ", block.block_hash);
        assert!(error.starts_with(&expected), "{error}");
        assert!(error.ends_with("(bad-txnmrklroot)"), "{error}");
    }
}

/// The end of the file is lost under random bytes. What is before is a valid chain, and yet the disk is not good.
#[test]
fn breaking_a_file_whose_end_is_damaged_is_said() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=59]);
    assert_eq!(reached(&node.blocks()), (59, 59));
    let file = node.blocks().join("blk00000.dat");
    let mut bytes = fs::read(&file).unwrap();
    bytes.extend((0..30_000_u32).map(|place| (place * place % 251) as u8 | 1));
    fs::write(&file, bytes).unwrap();
    let error = verdict_on(&node.blocks()).err().unwrap();
    assert!(error.starts_with("damaged file: blk00000.dat at byte "), "{error}");
}

#[test]
fn breaking_another_network_or_an_empty_folder_is_refused() {
    let mainnet = network_called("mainnet").unwrap();
    assert_eq!(
        validate(&sample_folder(), mainnet).err().unwrap(),
        "damaged file: blk00000.dat at byte 0: the record starts with [fa, bf, b5, da], not with the network's magic (is it the right network, and is `xor.dat` in the folder?)"
    );
    let words = "moonnet: the networks are mainnet, testnet4, signet and regtest";
    assert_eq!(network_called("moonnet").err().unwrap(), words);
    let node = SampleNode::new();
    let words = format!("{} has no blk*.dat file", node.blocks().display());
    assert_eq!(verdict_on(&node.blocks()).err().unwrap(), words);
}

#[test]
fn neutral_the_block_that_lost_changes_nothing() {
    let chain = verdict_on(&sample_folder()).unwrap();
    assert_eq!(chain.validated.off_chain_block_count, 1);
}

/// The last block takes one satoshi too many. The node refused it, and keeps it: the disk is not to blame.
#[test]
fn neutral_a_block_that_the_node_refused_is_told_apart() {
    let node = SampleNode::new();
    let mut kept = blocks()[..=116].to_vec();
    kept.push(too_rich(&blocks()[117]));
    node.receive(&kept);
    let chain = verdict_on(&node.blocks()).unwrap();
    assert_eq!(chain.validated.tip.height, 116);
    let [refused] = chain.refused.try_into().unwrap();
    assert!(
        refused.contains(" at height 117: ") && refused.ends_with("(bad-cb-amount)"),
        "{refused}"
    );
}

/// The heights and the names of the last blocks, ours and the one expected.
fn assert_ends_at(chain: &WholeChain, last: &[u8], height: u32) {
    let name = Block::decode_exact(last).unwrap().block_hash();
    let tip = chain.validated.tip;
    assert_eq!((tip.height, tip.block_hash), (height, name));
}

/// Two miners find a block at the same height. The first one breaks a rule: the node refuses it, and takes the other.
#[test]
fn passing_the_good_block_that_came_after_a_refused_one_is_the_last() {
    let node = SampleNode::new();
    let good = empty_block_after(&blocks()[122], 123, 1);
    let bad = too_rich(&empty_block_after(&blocks()[122], 123, 2));
    let another_bad = too_rich(&empty_block_after(&blocks()[122], 123, 3));
    node.receive(&[blocks(), vec![bad, another_bad, good.clone()]].concat());
    let chain = verdict_on(&node.blocks()).unwrap();
    assert_ends_at(&chain, &good, 123);
    assert_eq!(chain.refused.len(), 2);
    assert!(chain.refused.iter().all(|refused| refused.ends_with("(bad-cb-amount)")));
}

/// The refused block was the last of one branch, and the node is on another one, that leaves it several blocks before.
#[test]
fn passing_the_node_may_be_on_a_branch_that_begins_lower_down() {
    let branch_of_three = |mark: u8| {
        let mut branch = vec![blocks()[100].clone()];
        for height in 101..=103 {
            branch.push(empty_block_after(branch.last().unwrap(), height, mark));
        }
        branch.split_off(1)
    };
    let (mut refused, good) = (branch_of_three(1), branch_of_three(2));
    refused[2] = too_rich(&refused[2]);
    let node = SampleNode::new();
    node.receive(&[blocks()[..=100].to_vec(), refused, good.clone()].concat());
    let chain = verdict_on(&node.blocks()).unwrap();
    assert_ends_at(&chain, &good[2], 103);
    assert_eq!(chain.refused.len(), 1);
}

/// Two blocks come together, on a branch whose first one is bad. The node takes neither, and its files `rev*.dat` have no trace of them.
#[test]
fn neutral_a_branch_that_the_node_refused_after_its_second_block_is_told_apart() {
    let (node, refused) = (SampleNode::new(), Refused::branch_of_two());
    node.receive(&refused.blocks());
    node.receive_records_without_coins(&refused.taken[1..]);
    let chain = verdict_on(&node.blocks()).unwrap();
    assert_ends_at(&chain, &refused.taken[101], 101);
    assert_eq!(chain.refused.len(), 1);
    // It took the second one: this chain is not good.
    node.receive_records_without_coins(&refused.blocks()[1..]);
    let error = verdict_on(&node.blocks()).err().unwrap();
    assert!(error.contains(" at height 101: ") && error.ends_with("(bad-cb-amount)"), "{error}");
}

/// A node looks at a header before it writes a block. One that breaks a rule on the disk was damaged there: the node is not to be thanked for it.
#[test]
fn breaking_a_header_that_no_node_would_write_is_damage() {
    let node = SampleNode::new();
    let mut damaged = blocks();
    damaged[122] = mined_again(&damaged[122], |block| block.header.time = 1_300_000_000);
    node.receive(&damaged);
    let error = verdict_on(&node.blocks()).err().unwrap();
    assert!(error.contains(" at height 122: its time 1300000000 is not after "), "{error}");
}

/// The node of the sample counted its own coins.
#[test]
fn inverse_the_coins_left_are_those_that_the_node_counts() {
    let counted = include_str!("../../sample/coins.json");
    let expected = format!("\"txouts\": {},", reached(&sample_folder()).1);
    assert!(counted.contains(&expected), "{expected}");
}

#[test]
fn derived_the_last_block_is_the_one_of_the_node() {
    let validated = verdict_on(&sample_folder()).unwrap().validated;
    let last = include_str!("../../sample/chain.txt").lines().last().unwrap();
    assert_eq!(format!("{} {}", validated.tip.height, validated.tip.block_hash), last);
}

/// What the program ends with, when it does not end well.
fn complaint(folder: &Path) -> Option<String> {
    verdict_on(folder).map_or_else(Some, |chain| trouble_of(&chain))
}

/// One bit in front of a block. Beside the block that lost, the end of the chain went away with it, and the program said that all was valid.
#[test]
fn breaking_a_bit_in_front_of_any_block_is_said_with_its_place() {
    let places = record_places();
    assert_eq!(places.len(), 124);
    for place in places {
        let node = SampleNode::of_the_sample();
        node.change_bit(place, 0);
        let error = complaint(&node.blocks()).unwrap();
        let expected =
            format!("damaged file: blk00000.dat at byte {place}: the record starts with ");
        assert!(error.starts_with(&expected), "{error}");
    }
}

/// The size of a block comes after the mark of the network. One bit there, and the next blocks are not where they were.
#[test]
fn breaking_a_bit_in_the_size_of_any_block_is_said() {
    for place in record_places() {
        for (byte, bit) in [(4, 0), (4, 7), (5, 0), (5, 1), (6, 3), (7, 7)] {
            let node = SampleNode::of_the_sample();
            node.change_bit(place + byte, bit);
            assert!(complaint(&node.blocks()).is_some(), "bit {bit} of byte {byte} after {place}");
        }
    }
}

/// The copy stopped just between two blocks: what is there is a whole chain, and the node had more.
#[test]
fn breaking_files_whose_end_is_lost_between_two_blocks_are_told() {
    for height in [0, 24, 100, 121] {
        let node = SampleNode::of_the_sample();
        node.cut_after(height);
        let chain = verdict_on(&node.blocks()).unwrap();
        assert_eq!((chain.validated.tip.height, chain.is_next_block_lost), (height, true));
        let expected =
            format!("the files end at block {height}, and the node had taken one more: ");
        assert!(trouble_of(&chain).unwrap().starts_with(&expected));
        // The file of the coins alone tells: without it, this is a node that stopped there.
        fs::remove_file(node.blocks().join("rev00000.dat")).unwrap();
        assert_eq!(complaint(&node.blocks()), None);
    }
}

/// Two blocks of the sample came at the height 115, one after the other. Cut after either, the files end with a block that lost, and that nothing follows.
#[test]
fn breaking_files_cut_beside_a_block_that_lost_are_told() {
    for file_end in record_places().into_iter().skip(1) {
        let node = SampleNode::of_the_sample();
        node.cut_at(file_end);
        assert!(complaint(&node.blocks()).is_some(), "{file_end}");
    }
}

/// A bit of a transaction, or of a signature, in the block that lost. The chain does not need it, and the disk is not good.
#[test]
fn breaking_a_bit_of_a_block_that_lost_is_said_with_its_place() {
    let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
    let kept: Vec<u64> = (0..=122)
        .map(|height| chain.block_at(height).unwrap().location.record_offset_bytes)
        .collect();
    let lost = record_places().into_iter().find(|place| !kept.contains(place)).unwrap();
    for byte in [100, 200] {
        let node = SampleNode::of_the_sample();
        node.change_bit(lost + byte, 0);
        let expected =
            format!("a block beside the chain is damaged, blk00000.dat at byte {lost}: ");
        let error = complaint(&node.blocks()).unwrap();
        assert!(error.starts_with(&expected), "{error}");
    }
}

/// The file of the coins that the last blocks spent is cut too, or is that of a node whose last block spent some.
#[test]
fn neutral_a_whole_chain_has_lost_nothing_whatever_the_end_of_its_coins() {
    assert!(!verdict_on(&sample_folder()).unwrap().is_next_block_lost);
    let whole = fs::read(sample_folder().join("rev00000.dat")).unwrap();
    for length in [0, 3, 7, 8, 40, whole.len() / 2, whole.len() - 1] {
        let node = SampleNode::of_the_sample();
        fs::write(node.blocks().join("rev00000.dat"), &whole[..length]).unwrap();
        let chain = verdict_on(&node.blocks()).unwrap();
        assert_eq!((chain.validated.tip.height, chain.is_next_block_lost), (122, false));
    }
}

/// The node writes a block while we look: its coins are there, and so is the block, that the look before did not see.
#[test]
fn neutral_a_block_that_came_meanwhile_is_not_lost() {
    let node = SampleNode::of_the_sample();
    let name = Block::decode_exact(&blocks()[60]).unwrap().block_hash();
    let is_lost = || is_next_block_lost(&name, &node.blocks(), NetworkMagic::REGTEST).unwrap();
    assert!(!is_lost());
    node.cut_after(60);
    assert!(is_lost());
}

/// A whole file of blocks is lost, and the one of its coins is there.
#[test]
fn derived_the_coins_of_the_next_file_tell_too() {
    let node = SampleNode::of_the_sample();
    node.cut_after(80);
    let coins = |number: u32| node.blocks().join(format!("rev0000{number}.dat"));
    fs::rename(coins(0), coins(1)).unwrap();
    assert!(verdict_on(&node.blocks()).unwrap().is_next_block_lost);
    fs::rename(coins(1), coins(3)).unwrap();
    assert!(!verdict_on(&node.blocks()).unwrap().is_next_block_lost);
}

/// `validate` gives no error for a block that is missing or lost: whoever copied the page had a good night, eight times out of eight.
#[test]
fn derived_the_code_of_the_page_asks_for_the_trouble() {
    let page = include_str!("../README.md").replace("\r\n", "\n");
    let asked =
        "if let Some(trouble) = trouble_of(&chain) {\n    return Err(trouble.into());\n}\n```";
    assert_eq!(page.matches(asked).count(), 1);
}
