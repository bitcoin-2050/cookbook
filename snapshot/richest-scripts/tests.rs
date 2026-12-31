use bitcoin2050_snapshot::Network;

use super::false_file::more_than_can_exist;
use super::*;

const SNAPSHOT: &[u8] = include_bytes!("../../sample/utxo.dat");

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_the_miner_of_the_sample_is_the_richest() {
    let wealth = wealth_in(SNAPSHOT).unwrap();
    assert_eq!(wealth.coin_count, 126);
    let (script, sats) = &wealth.owners[0];
    // A taproot output: OP_1, then 32 bytes.
    assert_eq!((script[0], script.len()), (0x51, 34));
    assert!(*sats > wealth.total_sats / 2);
}

#[test]
fn breaking_a_file_cut_short_is_an_error_not_a_smaller_total() {
    assert_eq!(
        refusal(wealth_in(&SNAPSHOT[..SNAPSHOT.len() - 1])),
        "snapshot, byte 8961: it ends inside a value"
    );
    assert_eq!(
        refusal(wealth_in(&b"not a snapshot"[..])),
        "not a UTXO snapshot: starts with [6e, 6f, 74, 20, 61]"
    );
}

#[test]
fn breaking_more_bitcoins_than_can_exist_are_refused() {
    let refused = refusal(wealth_in(more_than_can_exist(&[0x51]).as_slice()));
    assert_eq!(refused, "these are more bitcoins than can exist: the file is false");
}

#[test]
fn neutral_the_list_is_the_same_each_time() {
    assert_eq!(wealth_in(SNAPSHOT).unwrap().owners, wealth_in(SNAPSHOT).unwrap().owners);
}

/// An address on its own network, and the bytes of a script that has none: a public key, as in 2009.
#[test]
fn derived_an_owner_is_named_by_its_address_when_there_is_one() {
    let taproot = [&[0x51, 0x20][..], &[7; 32]].concat();
    assert!(name_of(&taproot, Network::Mainnet).starts_with("bc1p"));
    assert!(name_of(&taproot, Network::Regtest).starts_with("bcrt1p"));
    assert_eq!(name_of(&[0x51, 0xac], Network::Mainnet), "51ac");
}

#[test]
fn inverse_the_owners_together_hold_everything() {
    let wealth = wealth_in(SNAPSHOT).unwrap();
    let held: u64 = wealth.owners.iter().map(|(_, sats)| sats).sum();
    assert_eq!(held, wealth.total_sats);
}

#[test]
fn derived_the_total_is_the_one_that_the_node_counts() {
    let total = in_bitcoins(wealth_in(SNAPSHOT).unwrap().total_sats).unwrap().to_decimal();
    assert!(
        include_str!("../../sample/coins.json").contains(&format!("\"total_amount\": {total},"))
    );
}
