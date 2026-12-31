use bitcoin2050_primitives::{Transaction, TransactionEncoding, hex};
use reading::Reading;

use super::*;

const TRANSACTION: &str = include_str!("../../sample/transaction.hex");
const TXID: &str = include_str!("../../sample/transaction.txid");

fn read(transaction: &str, network: &str) -> Reading {
    read_transaction(transaction, &prefixes_of(network).unwrap()).unwrap()
}

#[test]
fn passing_a_payment_is_described() {
    let reading = read(TRANSACTION, "regtest");
    assert_eq!(reading.txid.to_string(), TXID.trim());
    assert_eq!((reading.spends.len(), reading.size_vbytes), (3, 345));
    let text = reading.to_string();
    assert!(text.contains("\nspends output 1 of e8a2f528"), "{text}");
    let paid = "\npays 1.25000000 BTC to bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa\n";
    assert!(text.ends_with(paid), "{text}");
}

#[test]
fn breaking_a_cut_transaction_and_an_unknown_network_are_refused() {
    let words = |text: &str| {
        let refusal = read_transaction(text, &AddressPrefixes::REGTEST).err().unwrap();
        refusal.to_string()
    };
    let whole = TRANSACTION.trim();
    assert_eq!(words(&whole[..60]), "byte 7: input ends early, 32 bytes needed, 23 available");
    assert_eq!(words(&whole[1..]), "1173 hexadecimal digits: two are needed for each byte");
    assert_eq!(prefixes_of("moonnet"), Err("no network is called moonnet".to_owned()));
}

/// Pasted with a letter missing: the others are not taken for the name of a file, nor shown again.
#[test]
fn breaking_a_transaction_pasted_without_its_first_letter_is_no_file() {
    let (name, text) = text_of(&TRANSACTION.trim()[1..]).unwrap();
    assert_eq!((name.as_str(), text.len()), ("2000000000103aa5…", 1173));
    let error = text_of("no-such-file.hex").unwrap_err();
    assert!(error.starts_with("no-such-file.hex: "), "{error}");
}

#[test]
fn neutral_the_network_changes_the_addresses_alone() {
    let (regtest, mainnet) = (read(TRANSACTION, "regtest"), read(TRANSACTION, "mainnet"));
    for (one, other) in regtest.pays.iter().zip(&mainnet.pays) {
        assert_eq!(one.amount, other.amount);
        assert_ne!(one.address, other.address);
    }
    assert_eq!((regtest.txid, regtest.spends), (mainnet.txid, mainnet.spends));
}

#[test]
fn inverse_the_transaction_written_again_is_the_same() {
    let transaction = Transaction::decode_exact(&hex::decode(TRANSACTION.trim()).unwrap()).unwrap();
    let bytes = transaction.encode(TransactionEncoding::WithWitness);
    assert_eq!(hex::encode(&bytes), TRANSACTION.trim());
}

/// The first transaction of a block spends nothing.
#[test]
fn derived_a_coinbase_is_said_to_make_new_bitcoins() {
    let first_block = include_str!("../../sample/blocks.hex").lines().next().unwrap();
    // Behind the 80 bytes of the header, and the number of transactions.
    let text = read(&first_block[2 * 81..], "regtest").to_string();
    assert!(text.contains("it makes new bitcoins: its input spends nothing"), "{text}");
    assert!(text.contains("pays 50.00000000 BTC to a script that has no address"), "{text}");
}
