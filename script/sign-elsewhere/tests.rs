use bitcoin2050_primitives::{Block, Transaction};
use bitcoin2050_script::{SignatureVerifier, SpentOutput};
use relay::fee_of;
use safe::{DER_LIST, DER_NUMBER, curve_order_minus, der_number, numbers_of, with_low_s};

use super::*;

/// Every transaction of the sample, those with a segwit payment last.
fn transactions() -> Vec<Transaction> {
    let blocks = include_str!("../../sample/blocks.hex").lines();
    blocks
        .flat_map(|line| Block::decode_exact(&hex::decode(line).unwrap()).unwrap().transactions)
        .collect()
}

/// A payment that its wallet signed, cut in what the safe gave and what was there before.
struct Payment {
    whole: Transaction,
    unsigned: Transaction,
    coins: Vec<SpentOutput>,
    signed: Vec<Signed>,
}

/// The payments of the sample from segwit addresses, `bcrt1q…` and `2…`.
fn payments() -> Vec<Payment> {
    let every = transactions();
    let has_a_key = |transaction: &&Transaction| {
        transaction.inputs.iter().all(|input| input.witness.to_items().len() == 2)
    };
    every.iter().filter(has_a_key).map(|whole| payment_of(whole, &every)).collect()
}

fn payment_of(whole: &Transaction, every: &[Transaction]) -> Payment {
    let mut unsigned = whole.clone();
    let mut signed = Vec::new();
    for input in &mut unsigned.inputs {
        input.script_sig.clear();
        let items = input.witness.edit(std::mem::take);
        // The last byte says what is signed: it is not part of what a safe gives.
        let signature = items[0].split_last().unwrap().1.to_vec();
        signed.push(Signed { key: items[1].clone(), signature });
    }
    let coins = coins_of(whole, every).unwrap();
    Payment { whole: whole.clone(), unsigned, coins, signed }
}

/// The same signature as some safes give it: with the larger S.
fn with_high_s(signature: &[u8]) -> Vec<u8> {
    let (r, s) = numbers_of(signature).unwrap();
    let numbers = [der_number(&r), der_number(&curve_order_minus(&s))].concat();
    [&[DER_LIST, numbers.len() as u8], numbers.as_slice()].concat()
}

#[test]
fn passing_the_signatures_of_the_safe_give_the_transaction_of_the_wallet() {
    let payments = payments();
    assert!(payments.len() >= 4);
    for payment in payments {
        assert_eq!(
            attach(payment.unsigned, &payment.coins, &payment.signed).unwrap(),
            payment.whole
        );
    }
}

/// The hash is the one that the wallet signed.
#[test]
fn passing_the_hashes_are_those_that_the_keys_signed() {
    let verifier = SignatureVerifier::new();
    for payment in payments() {
        let keys: Vec<Vec<u8>> = payment.signed.iter().map(|signed| signed.key.clone()).collect();
        let hashes = hashes_to_sign(&payment.unsigned, &payment.coins, &keys).unwrap();
        for (hash, signed) in hashes.iter().zip(&payment.signed) {
            verifier.verify_ecdsa(hash, &signed.signature, &signed.key).unwrap();
        }
    }
}

#[test]
fn breaking_another_key_or_another_signature_is_refused_before_it_leaves() {
    let words = |outcome: Result<Transaction, Box<dyn Error>>| outcome.unwrap_err().to_string();
    let mut payment = payments().remove(0);
    payment.signed[0].key[5] ^= 1;
    assert_eq!(
        words(attach(payment.unsigned, &payment.coins, &payment.signed)),
        "input 0: its coin is not at a segwit address of this key"
    );

    // The safe signed one satoshi less.
    let mut payment = payments().remove(0);
    payment.unsigned.outputs[0].value.0 += 1;
    assert_eq!(
        words(attach(payment.unsigned, &payment.coins, &payment.signed)),
        "input 0: its script answers no: most often, the signature is wrong, or of another transaction or amount"
    );

    for broken in [&b""[..], &[0x30], &[0x30, 2, 2, 5], &[0x30, 6, 2, 1, 1, 2, 1]] {
        assert_eq!(
            with_low_s(broken),
            Err("this is not a signature: give it in DER, or as 64 bytes".to_owned())
        );
    }
}

/// The change was counted wrong: the safe is not asked to sign what no node would pass on.
#[test]
fn breaking_a_payment_that_would_not_leave_is_not_given_to_the_safe() {
    let Payment { unsigned, coins, signed, .. } = payments().remove(0);
    let keys: Vec<Vec<u8>> = signed.iter().map(|signed| signed.key.clone()).collect();
    let fee = fee_of(&unsigned, &coins).unwrap().0;
    let refusal = |added: i64| {
        let mut changed = unsigned.clone();
        changed.outputs[0].value.0 += added;
        hashes_to_sign(&changed, &coins, &keys).unwrap_err().to_string()
    };
    let words = "no block would take it: it pays more than it spends (bad-txns-in-belowout)";
    assert_eq!(refusal(fee + 1), words);
    let words = "the nodes would not relay it: its fee is 0.00000000, ";
    assert!(refusal(fee).starts_with(words), "{}", refusal(fee));
}

#[test]
fn neutral_a_signature_that_is_already_low_is_not_changed() {
    for signed in payments().iter().flat_map(|payment| &payment.signed) {
        assert_eq!(with_low_s(&signed.signature).unwrap(), signed.signature);
    }
}

#[test]
fn inverse_the_other_s_of_a_safe_gives_the_same_transaction() {
    for mut payment in payments() {
        for signed in &mut payment.signed {
            let high = with_high_s(&signed.signature);
            assert_ne!(high, signed.signature);
            signed.signature = high;
        }
        assert_eq!(
            attach(payment.unsigned, &payment.coins, &payment.signed).unwrap(),
            payment.whole
        );
    }
}

/// What is under the hash: the amounts and where they go. A signature that is there already is not.
#[test]
fn derived_the_hash_changes_with_the_payment_and_not_with_its_signatures() {
    let payment = payments().remove(0);
    let keys: Vec<Vec<u8>> = payment.signed.iter().map(|signed| signed.key.clone()).collect();
    let hashes = hashes_to_sign(&payment.unsigned, &payment.coins, &keys).unwrap();
    assert_eq!(hashes_to_sign(&payment.whole, &payment.coins, &keys).unwrap(), hashes);

    let mut coins = payment.coins.clone();
    coins[0].amount_sats += 1;
    assert_ne!(hashes_to_sign(&payment.unsigned, &coins, &keys).unwrap()[0], hashes[0]);
}

/// Half of the safes' numbers start with a high bit: without a zero in front, nodes read them as negative and refuse them.
#[test]
fn derived_a_number_that_would_be_negative_gets_a_zero_in_front() {
    let mut high = [0; 32];
    high[0] = 0x80;
    assert_eq!(der_number(&high), [&[DER_NUMBER, 33, 0], high.as_slice()].concat());
    let mut one = [0; 32];
    one[31] = 1;
    assert_eq!(der_number(&one), [DER_NUMBER, 1, 1]);
    assert_eq!(der_number(&[0; 32]), [DER_NUMBER, 1, 0]);
}

/// Some devices give the two numbers side by side, 32 bytes each.
#[test]
fn neutral_the_same_signature_as_64_bytes_gives_the_same_transaction() {
    for mut payment in payments() {
        for signed in &mut payment.signed {
            let (r, s) = numbers_of(&signed.signature).unwrap();
            signed.signature = [r, s].concat();
        }
        let whole = attach(payment.unsigned, &payment.coins, &payment.signed).unwrap();
        assert_eq!(whole, payment.whole);
    }
}
