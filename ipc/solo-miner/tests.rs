use std::sync::Arc;

use super::*;
use fake_node::{FakeNode, connect};
use miner::MARK;

#[path = "../fake-node.rs"]
mod fake_node;

const PAYOUT: &[u8] = &[0x51];
/// In a header, after its version.
const PLACE_OF_THE_PREVIOUS_BLOCK: usize = 4;

/// What becomes of one block mined for `node`, with nothing better on the way unless `is_late`.
fn mined_for(node: &Arc<FakeNode>, is_late: bool) -> Result<Outcome, String> {
    let connection = connect(node);
    let template = new_template(&connection.make_mining().unwrap()).unwrap();
    let (sender, better_work) = channel();
    if is_late {
        sender.send(()).unwrap();
    }
    let outcome = mine(&template, &NetworkParameters::REGTEST, PAYOUT, &better_work);
    connection.close();
    outcome.map_err(|error| error.to_string())
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_the_node_takes_the_block_that_was_mined() {
    let node = FakeNode::good();
    let outcome = mined_for(&node, false).unwrap();
    let taken = node.taken.lock().unwrap();
    assert_eq!(outcome, Outcome::Accepted(taken[0].header));
}

#[test]
fn breaking_a_block_that_the_node_refuses_says_why() {
    // The node asks for one thing, and gives another: the outputs that it requires are missing.
    let node = FakeNode::changed(|node| node.coinbase.required_outputs.clear());
    let error = mined_for(&node, false).unwrap_err();
    assert!(error.starts_with("the node refused the block: "), "{error}");
}

#[test]
fn breaking_a_path_that_is_not_made_of_hashes_is_an_error() {
    let node = FakeNode::changed(|node| node.path[0].truncate(31));
    assert_eq!(refusal(mined_for(&node, false)), "the node gave a hash of 31 bytes");
    let node = FakeNode::changed(|node| node.has_template = false);
    let connection = connect(&node);
    let error = new_template(&connection.make_mining().unwrap()).err().unwrap();
    assert_eq!(error.to_string(), "the node gave no block");
}

/// A test chain just begun: the program that was to make its first block waited, then said "no answer in time".
#[test]
fn breaking_a_new_test_chain_does_not_hold_back_its_first_block() {
    let node = FakeNode::changed(|node| node.is_catching_up = true);
    assert!(matches!(mined_for(&node, false), Ok(Outcome::Accepted(_))));
}

#[test]
fn breaking_a_node_that_still_fetches_the_real_chain_says_so() {
    let node = FakeNode::changed(|node| (node.is_test_chain, node.is_catching_up) = (false, true));
    let connection = connect(&node);
    let error = new_template(&connection.make_mining().unwrap()).err().unwrap();
    let words = "the node still fetches the chain, and gives no block to mine before the last one: ask it again later";
    assert_eq!(error.to_string(), words);
}

/// The one that watched has ended: nobody would tell the miner that its block is old.
#[test]
fn breaking_a_node_that_is_gone_ends_the_work() {
    let connection = connect(&FakeNode::good());
    let template = new_template(&connection.make_mining().unwrap()).unwrap();
    let (_, better_work) = channel();
    let ended = mine(&template, &NetworkParameters::REGTEST, PAYOUT, &better_work);
    assert_eq!(refusal(ended), "the node is gone");
}

#[test]
fn neutral_better_work_leaves_the_block_without_sending_it() {
    let node = FakeNode::good();
    assert_eq!(mined_for(&node, true), Ok(Outcome::BetterWork));
    assert!(node.taken.lock().unwrap().is_empty());
}

/// Somebody else found a block a moment before: the node keeps theirs, and there is a new one to look for.
#[test]
fn neutral_a_race_that_is_lost_does_not_end_the_work() {
    for words in ["inconclusive", "duplicate"] {
        let node = FakeNode::changed(|node| {
            let mut next = node.header.clone();
            next[PLACE_OF_THE_PREVIOUS_BLOCK] ^= 1;
            (node.refusal, node.waits) = (Some(words), [true].into());
            node.later = vec![(next, Vec::new())];
        });
        assert_eq!(mined_for(&node, false), Ok(Outcome::CameSecond));
    }
}

/// The disk of the node is full, and it says the same word: nobody was faster, and whoever mines must know.
#[test]
fn breaking_a_node_that_cannot_keep_the_block_is_no_race() {
    for has_new_fees in [false, true] {
        let node = FakeNode::changed(|node| {
            (node.refusal, node.waits) = (Some("inconclusive"), [has_new_fees].into());
        });
        let error = mined_for(&node, false).unwrap_err();
        assert!(error.starts_with("the node refused the block: inconclusive"), "{error}");
    }
}

#[test]
fn inverse_the_watcher_speaks_once_for_each_better_block() {
    let node = FakeNode::changed(|node| node.waits = [true, true, true].into());
    let connection = connect(&node);
    let template = new_template(&connection.make_mining().unwrap()).unwrap();
    let (sender, better_work) = channel();
    // Ends by itself: the node has no fourth block.
    watch(template, &sender);
    assert_eq!(better_work.try_iter().count(), 3);
}

#[test]
fn derived_the_coinbase_pays_us_and_bears_our_mark() {
    let node = FakeNode::good();
    mined_for(&node, false).unwrap();
    let taken = node.taken.lock().unwrap();
    let coinbase = &taken[0].transactions[0];
    assert_eq!(coinbase.outputs[0].script_pubkey, *PAYOUT);
    assert_eq!(coinbase.outputs[0].value.0, node.coinbase.reward_sats);
    assert!(coinbase.inputs[0].script_sig.ends_with(MARK));
}
