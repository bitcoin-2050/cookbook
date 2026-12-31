use bitcoin2050_consensus::{NetworkParameters, check_proof_of_work};
use bitcoin2050_primitives::BlockHash;

use super::*;
use crate::miner::zero_bits;

fn miner() -> Miner {
    Miner::start().unwrap()
}

/// The first line of the answer.
fn first_line(answer: Result<String, String>) -> String {
    let answer = answer.unwrap_or_else(|refusal| refusal);
    answer.lines().next().unwrap().to_owned()
}

#[test]
fn passing_a_block_that_is_mined_is_accepted_and_the_next_one_follows() {
    let mut miner = miner();
    miner.answer("mine 8").unwrap();
    let hash = miner.block.block_hash();
    assert!(zero_bits(&hash) >= 8 && hash.to_string().starts_with("00"), "{hash}");
    assert_eq!(miner.answer("send").unwrap(), format!("accepted: {hash} is block 1"));
    assert_eq!(first_line(miner.answer("look")), format!("block 2, after {hash}"));
}

#[test]
fn breaking_each_cheat_is_refused_for_the_reason_that_nodes_give() {
    let miner = miner();
    let verdict = |what: &str| first_line(miner.cheat(what));
    assert_eq!(verdict("reward"), "refused: bad-cb-amount");
    assert_eq!(verdict("transaction"), "refused: bad-txnmrklroot");
    assert_eq!(verdict("height"), "refused: bad-cb-height");
    assert_eq!(verdict("time"), "refused: time-too-old");
    assert_eq!(verdict("parent"), "refused: inconclusive-not-best-prevblk");
    assert_eq!(verdict("the clock"), "reward, transaction, height, time or parent");
}

#[test]
fn breaking_a_block_without_work_or_a_word_unknown_is_refused() {
    let mut miner = miner();
    let has_no_work = |nonce: &u32| {
        let mut header = miner.block.header;
        header.nonce = *nonce;
        check_proof_of_work(&header, &NetworkParameters::REGTEST) != Ok(())
    };
    let nonce = (0..1_000).find(has_no_work).unwrap();
    miner.answer(&format!("nonce {nonce}")).unwrap();
    assert_eq!(first_line(miner.answer("send")), "refused: high-hash");
    assert_eq!(miner.answer("dig").unwrap_err(), "`dig`? Try `help`.");
    assert_eq!(miner.answer("nonce -1").unwrap_err(), "`-1` is not a nonce");
    assert_eq!(miner.answer("mine 90").unwrap_err(), "a number of zeros, 24 at most");
    let long = format!("text {}", "a".repeat(100));
    assert!(miner.answer(&long).unwrap_err().ends_with(" bytes, and 100 at most"));
}

#[test]
fn neutral_a_cheat_leaves_the_block_as_it_was() {
    let mut miner = miner();
    let before = miner.answer("look").unwrap();
    for what in ["reward", "transaction", "height", "time", "parent"] {
        miner.answer(&format!("cheat {what}")).unwrap();
    }
    assert_eq!(miner.answer("look").unwrap(), before);
}

#[test]
fn inverse_the_nonce_that_was_found_gives_the_same_hash_again() {
    let mut miner = miner();
    miner.answer("mine 10").unwrap();
    let (nonce, found) = (miner.block.header.nonce, miner.look());
    miner.answer("nonce 0").unwrap();
    assert_eq!(miner.answer(&format!("nonce {nonce}")).unwrap(), found);
}

#[test]
fn derived_a_text_changes_the_merkle_root_and_is_accepted() {
    let mut miner = miner();
    let before = miner.block.header.merkle_root;
    miner.answer("text my first block").unwrap();
    assert_ne!(miner.block.header.merkle_root, before);
    let text = &miner.block.transactions[0].inputs[0].script_sig;
    assert!(text.ends_with(b"my first block"));
    miner.answer("mine 4").unwrap();
    assert!(miner.answer("send").unwrap().starts_with("accepted: "));
}

/// Even with its work, a block that breaks a rule is refused: the electricity is lost.
#[test]
fn breaking_a_false_block_is_refused_with_its_work_done() {
    let mut miner = miner();
    miner.block.header.previous_block_hash = BlockHash::default();
    miner.answer("mine 4").unwrap();
    assert_eq!(first_line(miner.answer("send")), "refused: inconclusive-not-best-prevblk");
}
