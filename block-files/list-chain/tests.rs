use std::path::PathBuf;

use bitcoin2050_block_files::NetworkMagic;

use super::*;
use crate::network::magic_of;

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks")
}

fn lines() -> Vec<String> {
    let chain = NodeChain::open(&sample(), NetworkMagic::REGTEST).unwrap();
    let mut output = Vec::new();
    list(&chain, &mut output).unwrap();
    String::from_utf8(output).unwrap().lines().map(str::to_owned).collect()
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_every_block_is_listed_with_its_height() {
    let known = include_str!("../../sample/chain.txt");
    let mut listed = lines();
    assert!(listed.pop().unwrap().starts_with("lost: "));
    let listed: Vec<String> =
        listed.iter().map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(listed, known.lines().collect::<Vec<_>>());
}

#[test]
fn breaking_another_network_or_another_folder_is_refused_with_the_reason() {
    let error = NodeChain::open(&sample(), magic_of("mainnet").unwrap()).unwrap_err();
    assert_eq!(error.to_string(), "the files are of regtest, not of mainnet");
    let error = NodeChain::open(&sample().join(".."), NetworkMagic::REGTEST).unwrap_err();
    assert!(error.to_string().contains("give the folder `blocks`"), "{error}");
    let words = "no network is called `moonnet`: it is mainnet, testnet4, signet or regtest";
    assert_eq!(refusal(magic_of("moonnet")), words);
}

/// Opening the chain reads the headers alone: with a bit changed in a payment, the same lines came out, and whoever adds up the payments had another sum.
#[test]
fn breaking_a_damaged_transaction_is_never_counted() {
    let folder = std::env::temp_dir().join(format!("list-chain-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut bytes = std::fs::read(sample().join("blk00000.dat")).unwrap();
    let whole = NodeChain::open(&sample(), NetworkMagic::REGTEST).unwrap();
    let block = whole.block_at(60).unwrap().location;
    bytes[usize::try_from(block.block_offset_bytes()).unwrap() + 150] ^= 1;
    std::fs::write(folder.join("blk00000.dat"), bytes).unwrap();
    std::fs::copy(sample().join("xor.dat"), folder.join("xor.dat")).unwrap();

    let damaged = NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap();
    let mut output = Vec::new();
    let error = refusal(list(&damaged, &mut output));
    drop(damaged);
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(error, "block 60: it is damaged in the files of the node");
    assert_eq!(String::from_utf8(output).unwrap().lines().count(), 60);
}

#[test]
fn neutral_the_files_are_only_read() {
    let read = || std::fs::read(sample().join("blk00000.dat")).unwrap();
    let before = read();
    lines();
    assert!(read() == before);
}

#[test]
fn inverse_the_chain_is_read_from_its_end_too() {
    let chain = NodeChain::open(&sample(), NetworkMagic::REGTEST).unwrap();
    let mut backwards: Vec<_> = chain.blocks().rev().map(|(height, _)| height).collect();
    backwards.reverse();
    assert!(backwards.iter().copied().eq(0..123));
}

#[test]
fn derived_the_block_that_lost_is_not_on_the_chain() {
    let chain = NodeChain::open(&sample(), NetworkMagic::REGTEST).unwrap();
    let [lost] = chain.stale_blocks() else { panic!("one block lost") };
    assert!(chain.find(&lost.block_hash).is_none());
}
