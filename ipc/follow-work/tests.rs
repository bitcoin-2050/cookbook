use std::sync::Arc;

use bitcoin2050_primitives::{BlockHash, BlockHeader};

use super::*;
use fake_node::{FakeNode, connect};
use work::{Reason, follow_on};

#[path = "../fake-node.rs"]
mod fake_node;

/// What a node gives until it fails: here, once it has no other answer.
fn works_of(node: &Arc<FakeNode>) -> (Vec<(Reason, Work)>, String) {
    let connection = connect(node);
    let mut works = Vec::new();
    let ended = follow_on(&connection, USUAL_FEES_SATS, |reason, work, _template| {
        works.push((reason, work.clone()));
    });
    connection.close();
    (works, ended.unwrap_err().to_string())
}

fn header_with(node: &FakeNode, change: impl FnOnce(&mut BlockHeader)) -> Vec<u8> {
    let mut header = BlockHeader::decode_exact(&node.header).unwrap();
    change(&mut header);
    header.encode()
}

fn reasons_of(node: &Arc<FakeNode>) -> Vec<Reason> {
    works_of(node).0.into_iter().map(|(reason, _)| reason).collect()
}

#[test]
fn passing_each_better_block_is_told() {
    let node = FakeNode::changed(|node| {
        node.waits = [true, true, true].into();
        let after_another =
            header_with(node, |header| header.previous_block_hash = BlockHash::default());
        let easier = header_with(node, |header| {
            header.previous_block_hash = BlockHash::default();
            header.bits += 1;
        });
        let better = vec![USUAL_FEES_SATS];
        node.later = vec![
            (after_another.clone(), vec![]),
            (after_another, better.clone()),
            (easier, better),
        ];
    });
    let expected = [Reason::FirstWork, Reason::NewBlock, Reason::BetterFees, Reason::EasierBlock];
    assert_eq!(reasons_of(&node), expected);
}

/// After twenty minutes without a block, a node of a test network gives a template each second. Each made a line, all the same, and one satoshi more was a
/// line too.
#[test]
fn neutral_a_block_that_is_no_better_is_no_news_and_small_fees_add_up() {
    let node = FakeNode::changed(|node| {
        node.fees = vec![1_000];
        node.waits = [true; 6].into();
        let with = |fees: &[i64]| (node.header.clone(), fees.to_vec());
        let small = [1_000, USUAL_FEES_SATS - 1];
        node.later = vec![
            with(&[1_000]),
            with(&[]),
            with(&small),
            with(&small),
            with(&[1_000, USUAL_FEES_SATS]),
        ];
    });
    let (works, _) = works_of(&node);
    let told: Vec<(Reason, i64)> =
        works.iter().map(|(reason, work)| (*reason, work.fees_sats)).collect();
    // The last template has the fees of the first one: they went elsewhere, and it is no better.
    assert_eq!(told, [(Reason::FirstWork, 1_000), (Reason::BetterFees, 1_000 + USUAL_FEES_SATS)]);
}

#[test]
fn breaking_a_node_that_fails_ends_with_its_words() {
    let node = FakeNode::changed(|node| node.waits = [true].into());
    assert!(works_of(&node).1.contains("no block is left"));
    let node = FakeNode::changed(|node| node.has_template = false);
    assert_eq!(works_of(&node).1, "the node gave no block");
    let nowhere = follow(Path::new("/no/node/here.sock"), 1, |_, _, _| {}).unwrap_err();
    assert_eq!(nowhere.to_string(), "socket: No such file or directory (os error 2)");
}

#[test]
fn breaking_a_new_test_chain_gives_its_first_work() {
    let node = FakeNode::changed(|node| node.is_catching_up = true);
    assert_eq!(reasons_of(&node), [Reason::FirstWork]);
    let node = FakeNode::changed(|node| (node.is_test_chain, node.is_catching_up) = (false, true));
    let words = "the node still fetches the chain, and gives no block to mine before the last one: ask it again later";
    assert_eq!(works_of(&node), (Vec::new(), words.to_owned()));
}

#[test]
fn neutral_a_minute_without_a_better_block_is_no_news() {
    let node = FakeNode::changed(|node| {
        node.waits = [false, false, true].into();
        node.later = vec![(header_with(node, |header| header.bits += 1), node.fees.clone())];
    });
    assert_eq!(reasons_of(&node), [Reason::FirstWork, Reason::EasierBlock]);
}

#[test]
fn inverse_the_block_named_is_the_one_before_the_block_to_mine() {
    let (works, _) = works_of(&FakeNode::good());
    let chain = include_str!("../../sample/chain.txt");
    let (_, before) = chain.lines().nth(112).unwrap().split_once(' ').unwrap();
    assert_eq!(works[0].1.previous_block.to_string(), before);
}

#[test]
fn derived_the_fees_are_added_up() {
    let node = FakeNode::changed(|node| node.fees = vec![1_000, 250]);
    let work = &works_of(&node).0[0].1;
    assert_eq!((work.transaction_count, work.fees_sats), (2, 1_250));
}
