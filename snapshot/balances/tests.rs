use bitcoin2050_primitives::address::{
    AddressPrefixes, Destination, decode_destination, encode_destination,
};
use bitcoin2050_primitives::{Block, hex};

use super::balances::Balance;
use super::false_file::more_than_can_exist;
use super::*;

const SNAPSHOT: &[u8] = include_bytes!("../../sample/utxo.dat");

/// The address that the miner of the sample asked for, read from its first block.
fn miner() -> String {
    let line = include_str!("../../sample/blocks.hex").lines().nth(1).unwrap();
    let block = Block::decode_exact(&hex::decode(line).unwrap()).unwrap();
    let script = &block.transactions[0].outputs[0].script_pubkey;
    encode_destination(&Destination::of_script(script).unwrap(), &AddressPrefixes::REGTEST)
}

/// An address of regtest that nobody paid.
fn stranger() -> String {
    encode_destination(
        &Destination::of_script(&[&[0x00, 0x14][..], &[7; 20]].concat()).unwrap(),
        &AddressPrefixes::REGTEST,
    )
}

#[test]
fn passing_the_coins_of_the_miner_are_added_up() {
    let balances = balances_of(SNAPSHOT, &[&miner()]).unwrap();
    assert!(balances[0].coin_count > 100, "{balances:?}");
    assert!(balances[0].sats > 100 * 4_000_000_000);
}

#[test]
fn breaking_an_address_of_another_network_is_named() {
    let of_mainnet = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
    let error = balances_of(SNAPSHOT, &[of_mainnet]).unwrap_err().to_string();
    assert!(error.starts_with(of_mainnet), "{error}");
}

/// It is a good address, and to be told that it is not one would send its owner looking for a wrong letter.
#[test]
fn breaking_an_address_of_another_network_is_told_which_one() {
    let told = |address: &str| balances_of(SNAPSHOT, &[address]).unwrap_err().to_string();
    for (address, network) in [
        ("bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq", "the main network"),
        ("1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2", "the main network"),
        ("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx", "a test network"),
    ] {
        assert_eq!(
            told(address),
            format!("{address}: an address of {network}, and this file is of regtest")
        );
    }
    let one_letter_wrong = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdp";
    assert_eq!(told(one_letter_wrong), format!("{one_letter_wrong}: neither Bech32 nor Base58"));
}

#[test]
fn breaking_more_bitcoins_than_can_exist_are_refused() {
    let destination = decode_destination(&stranger(), &AddressPrefixes::REGTEST).unwrap();
    let file = more_than_can_exist(&destination.script_pubkey());
    let error = balances_of(file.as_slice(), &[&stranger()]).unwrap_err().to_string();
    assert_eq!(error, "these are more bitcoins than can exist: the file is false");
}

/// As it is in a QR code, and the same twice.
#[test]
fn neutral_an_address_given_twice_or_in_capitals_has_the_same_answer() {
    let (address, capitals) = (miner(), miner().to_uppercase());
    let balances = balances_of(SNAPSHOT, &[&address, &capitals, &address]).unwrap();
    assert!(balances[0].coin_count > 100, "{balances:?}");
    assert_eq!(balances, [balances[0]; 3]);
}

#[test]
fn neutral_an_address_without_a_coin_has_nothing() {
    assert_eq!(balances_of(SNAPSHOT, &[&stranger()]).unwrap(), [Balance::default()]);
}

#[test]
fn inverse_the_answers_follow_the_order_of_the_questions() {
    let one_way = balances_of(SNAPSHOT, &[&miner(), &stranger()]).unwrap();
    let mut other_way = balances_of(SNAPSHOT, &[&stranger(), &miner()]).unwrap();
    other_way.reverse();
    assert_eq!(one_way, other_way);
}

#[test]
fn derived_no_address_owns_more_than_what_exists() {
    let balance = balances_of(SNAPSHOT, &[&miner()]).unwrap()[0];
    assert!(balance.sats < 6_100 * 100_000_000);
}
