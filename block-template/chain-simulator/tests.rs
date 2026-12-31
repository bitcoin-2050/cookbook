use bitcoin2050_block_template::TemplateChain;
use bitcoin2050_consensus::{ChainParameters, check_proof_of_work};
use bitcoin2050_primitives::OutPoint;
use bitcoin2050_script::SpentOutput;

use super::*;
use crate::memory_chain::MemoryChain;
use crate::simulator::{ANYONE_CAN_SPEND, Miner, add_a_chain_of_payments, payment};
use crate::waiting::Waiting;

#[path = "../../zstd/shared/one_name.rs"]
mod one_name;

const NETWORK: &ChainParameters = &ChainParameters::REGTEST;

const END_TIME: u32 = 1_800_000_000;
const SUBSIDY_SATS: i64 = 5_000_000_000;
const FEES_OF_A_BLOCK_SATS: i64 = 200 + 400 + 600 + 800;

/// The hundred empty blocks, and the chain that took them.
fn empty_chain() -> (MemoryChain, Vec<Block>) {
    let blocks = simulate(0, END_TIME).unwrap();
    let mut chain = MemoryChain::new();
    for block in &blocks {
        chain.take(block.clone());
    }
    (chain, blocks)
}

#[test]
fn passing_each_block_follows_the_one_before_and_earns_its_fees() {
    let blocks = simulate(3, END_TIME).unwrap();
    assert_eq!(blocks.len(), 103);
    let mut parent = NETWORK.genesis_block_hash();
    for block in &blocks {
        assert_eq!(block.header.previous_block_hash, parent);
        assert!(check_proof_of_work(&block.header, NETWORK.consensus()).is_ok());
        parent = block.block_hash();
    }
    for busy in &blocks[100..] {
        assert_eq!(busy.transactions.len(), 5);
        assert_eq!(busy.transactions[0].outputs[0].value.0, SUBSIDY_SATS + FEES_OF_A_BLOCK_SATS);
    }
}

/// A reward spent too soon would have the whole block refused: it goes, and the others are mined.
#[test]
fn breaking_a_transaction_that_nodes_refuse_is_taken_out_alone() {
    let (chain, blocks) = empty_chain();
    let script = hex::decode(ANYONE_CAN_SPEND).unwrap();
    let mut waiting = Waiting::default();
    add_a_chain_of_payments(&mut waiting, &blocks[0].transactions[0], &script).unwrap();
    let too_young = &blocks[50].transactions[0];
    let too_soon = payment(too_young, 9_000, &script).unwrap();
    let coin = SpentOutput::try_from(&too_young.outputs[0]).unwrap();
    let bytes = too_soon.encode(TransactionEncoding::WithWitness);
    let refused = waiting.add(bytes, &[coin]).unwrap();

    let block = Miner::new().mine(&chain, &mut waiting, &script, END_TIME).unwrap();

    assert!(!waiting.has(&refused));
    assert_eq!(block.transactions.len(), 5);
    assert!(block.transactions.iter().all(|transaction| transaction.txid() != refused));
}

#[test]
fn neutral_without_transactions_each_block_earns_the_subsidy_alone() {
    let blocks = simulate(0, END_TIME).unwrap();
    assert!(blocks.len() > 1);
    for block in blocks {
        assert_eq!(block.transactions.len(), 1);
        assert_eq!(block.transactions[0].outputs[0].value.0, SUBSIDY_SATS);
    }
}

/// What a block spends goes, what it makes comes: of four payments in a row, one coin is left.
#[test]
fn inverse_a_block_taken_replaces_the_coins_it_spends() {
    let blocks = simulate(1, END_TIME).unwrap();
    let mut chain = MemoryChain::new();
    for block in &blocks[..100] {
        chain.take(block.clone());
    }
    let spent = OutPoint { txid: blocks[0].transactions[0].txid(), output_index: 0 };
    let coins_before = chain.coin_count();
    assert!(chain.unspent_coin(&spent).unwrap().is_coinbase);

    chain.take(blocks[100].clone());

    assert!(chain.unspent_coin(&spent).is_none());
    // One reward spent, the last payment and a new reward, and the output that commits to the witnesses.
    let last = blocks[100].transactions[4].txid();
    let left = chain.unspent_coin(&OutPoint { txid: last, output_index: 0 }).unwrap();
    assert_eq!(left.amount_sats, (SUBSIDY_SATS - FEES_OF_A_BLOCK_SATS).cast_unsigned());
    assert!(chain.coin_count() > coins_before);
}

#[test]
fn derived_the_same_end_gives_the_same_chain() {
    assert_eq!(simulate(1, END_TIME).unwrap(), simulate(1, END_TIME).unwrap());
}

/// Whoever may write in the folder leads what we write over a file of ours: the name that it has until it is whole is easy to guess.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_file_is_not_followed() {
    let folder = std::env::temp_dir().join(format!("chain-simulator-link-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (path, thesis) = (folder.join("chain.hex"), folder.join("thesis"));
    fs::write(&thesis, "years of work").unwrap();
    let unfinished = format!("{}.{}.unfinished", path.display(), std::process::id());
    std::os::unix::fs::symlink(&thesis, unfinished).unwrap();
    write_new(&path, &simulate(0, END_TIME).unwrap()[..2]).unwrap();
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(!path.is_symlink());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    fs::remove_dir_all(&folder).unwrap();
}

/// The file of somebody else stays as it was.
#[test]
fn neutral_a_file_already_there_is_left_alone() {
    let folder = std::env::temp_dir().join(format!("chain-simulator-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("chain.hex");
    let blocks = simulate(0, END_TIME).unwrap();
    write_new(&path, &blocks[..2]).unwrap();
    let refusal = write_new(&path, &blocks).unwrap_err();
    assert_eq!(refusal.to_string(), "it is there already, and is not replaced");
    assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 2);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(&folder).unwrap();
}

/// Of two programs that end at the same time, one said that its chain was in the file, where the chain of the other was.
#[test]
fn breaking_two_programs_that_end_at_once_never_take_one_name() {
    one_name::one_alone_takes_the_name(rename_to_free);
    one_name::one_alone_takes_the_name(rename_alone);
}
