use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::{Block, hex};
use payments::Payment;

use super::*;

const BLOCKS: &str = include_str!("../../sample/blocks.hex");

fn blocks() -> Vec<Block> {
    BLOCKS.lines().map(|line| read_block(line).unwrap()).collect()
}

/// The address that the miner of the sample asked for.
fn address_of_the_miner() -> String {
    let coinbase = &blocks()[1].transactions[0];
    let destination = Destination::of_script(&coinbase.outputs[0].script_pubkey).unwrap();
    encode_destination(&destination, &AddressPrefixes::REGTEST)
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_every_payment_to_the_miner_is_found() {
    let script = script_of(&address_of_the_miner()).unwrap();
    let paid: Vec<Payment> =
        blocks().iter().take(111).flat_map(|block| payments_to(&script, block)).collect();
    assert_eq!(paid.len(), 110);
    assert_eq!(paid[0].amount.to_string(), "50.00000000 BTC");
}

#[test]
fn breaking_an_address_with_a_wrong_letter_is_refused() {
    let mut address = address_of_the_miner();
    let last = address.pop().unwrap();
    address.push(if last == 'q' { 'p' } else { 'q' });
    assert_eq!(refusal(script_of(&address)), "the Bech32 does not decode: wrong checksum");
    assert_eq!(
        refusal(read_block("00ff")),
        "byte 0: input ends early, 4 bytes needed, 2 available"
    );
}

#[test]
fn neutral_an_address_that_nobody_paid_has_no_payment() {
    let script = script_of("bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq").unwrap();
    assert!(blocks().iter().all(|block| payments_to(&script, block).is_empty()));
}

#[test]
fn inverse_the_script_gives_the_address_back() {
    let address = address_of_the_miner();
    let destination = Destination::of_script(&script_of(&address).unwrap()).unwrap();
    assert_eq!(encode_destination(&destination, &AddressPrefixes::REGTEST), address);
}

#[test]
fn derived_a_payment_names_the_transaction_that_made_it() {
    let block = &blocks()[1];
    let script = script_of(&address_of_the_miner()).unwrap();
    assert_eq!(payments_to(&script, block)[0].txid, block.transactions[0].txid());
}

#[test]
fn derived_the_payments_printed_add_up_to_the_total() {
    let script = script_of(&address_of_the_miner()).unwrap();
    let mut printed = Vec::new();
    let searched = print_payments(&script, BLOCKS.as_bytes(), &mut printed).unwrap();
    let printed = String::from_utf8(printed).unwrap();
    let mut total_sats = 0;
    for amount in printed.lines().filter_map(|line| line.split_once(" pays ")) {
        total_sats += amount.1.parse::<SerializedAmount>().unwrap().0;
    }
    assert_eq!(searched.total, SerializedAmount(total_sats));
    let said = conclusion(&address_of_the_miner(), &searched).unwrap();
    assert_eq!(said, format!("{} in all, blocks read: 123", SerializedAmount(total_sats)));
}

/// The node did not answer, or it was asked for the blocks of another network: "nothing was paid" would be a wrong answer to a dispute.
#[test]
fn breaking_nothing_read_is_not_nothing_paid() {
    let mainnet = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
    let answer = |blocks: &str| {
        let script = script_of(mainnet).unwrap();
        let searched = print_payments(&script, blocks.as_bytes(), &mut Vec::new()).unwrap();
        conclusion(mainnet, &searched)
    };
    for no_block in ["", "\n \n"] {
        assert_eq!(answer(no_block), Err("there is no block in this file, so there is no answer"));
    }
    let nothing = "nothing was paid to this address of the main network, blocks read: 123";
    assert_eq!(answer(BLOCKS), Ok(nothing.to_owned()));
}

/// `getblock … >> blocks.hex`, twice for the same block.
#[test]
fn neutral_a_block_written_twice_pays_once() {
    let script = script_of(&address_of_the_miner()).unwrap();
    let total = |blocks: &str| {
        let searched = print_payments(&script, blocks.as_bytes(), &mut Vec::new()).unwrap();
        (searched.blocks, searched.total)
    };
    assert_eq!(total(&BLOCKS.repeat(2)), total(BLOCKS));
}

/// Many tools leave an empty line at the end of a file, or the end of the lines of Windows.
#[test]
fn neutral_an_empty_line_is_no_block() {
    let script = script_of(&address_of_the_miner()).unwrap();
    let printed = |blocks: &str| {
        let mut printed = Vec::new();
        print_payments(&script, blocks.as_bytes(), &mut printed).unwrap();
        printed
    };
    let edited = format!("\n{}\n\n", BLOCKS.replace('\n', "\r\n"));
    assert!(printed(&edited) == printed(BLOCKS));
}

#[test]
fn breaking_a_damaged_block_is_said_with_its_line() {
    let script = script_of(&address_of_the_miner()).unwrap();
    let damaged = format!("{}\n00ff\n", BLOCKS.lines().next().unwrap());
    let refused =
        |blocks: &str| refusal(print_payments(&script, blocks.as_bytes(), &mut Vec::new()));
    let words = "line 2: byte 0: input ends early, 4 bytes needed, 2 available";
    assert_eq!(refused(&damaged), words);
    // One bit of the last amount: without the hashes, it would be another amount.
    let fifty_bitcoins = hex::encode(&(50 * 100_000_000_u64).to_le_bytes());
    let fifty_and_a_bit = hex::encode(&(50 * 100_000_000_u64 + 1).to_le_bytes());
    let changed = BLOCKS.replacen(&fifty_bitcoins, &fifty_and_a_bit, 1);
    assert_eq!(refused(&changed), "line 1: a transaction of this block is damaged");
}
