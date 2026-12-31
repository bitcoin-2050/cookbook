//! What nodes ask of a transaction before they pass it on, besides good signatures: first what no block takes, then what a block may hold and
//! they refuse, for which a miner has to be asked. Each reason ends with the name that nodes give.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;

use bitcoin2050_primitives::address::Destination;
use bitcoin2050_primitives::{
    SerializedAmount, Transaction, TransactionEncoding, TransactionInput, TransactionOutput,
};
use bitcoin2050_script::sigops::{
    legacy_sigop_count, redeem_script_sigop_count, transaction_sigop_cost,
};
use bitcoin2050_script::{ScriptFlags, SpentOutput, is_push_only, taproot};

/// All the coins that there will ever be.
const MOST_SATS: i64 = 21_000_000 * 100_000_000;
const HEAVIEST_UNITS: u64 = 400_000;
/// A transaction of 64 bytes could be taken for a piece of a block.
const SHORTEST_BYTES: usize = 65;
/// A version 3 promises to stay small (BIP431).
const LARGEST_OF_VERSION_3_VBYTES: u64 = 10_000;
const LONGEST_INPUT_SCRIPT_BYTES: usize = 1_650;
const LONGEST_WITNESS_SCRIPT_BYTES: usize = 3_600;
const MOST_WITNESS_ITEMS: usize = 100;
const LONGEST_WITNESS_ITEM_BYTES: usize = 80;
const MOST_REDEEM_SIGNATURES: u32 = 15;
const MOST_KEYS_OF_AN_OUTPUT: usize = 3;
/// The nodes of today want a tenth of a satoshi for each virtual byte, and older ones a satoshi. One whose memory is full wants more.
const VBYTES_PER_SATOSHI: u64 = 10;
/// What checking a signature counts for, in bytes, and the most of them.
const UNITS_PER_SIGNATURE: u64 = 20;
const MOST_SIGNATURE_COST: u64 = 16_000;
/// An output must be worth what it costs to spend it, at three satoshis a virtual byte: 148 of them, or 67 with a witness.
const DUST_SATS_PER_VBYTE: usize = 3;
const SPENDING_VBYTES: usize = 148;
const SPENDING_WITH_WITNESS_VBYTES: usize = 67;

const RETURN: u8 = 0x6a;
const CHECKSIG: u8 = 0xac;
const CHECKMULTISIG: u8 = 0xae;

/// Why no block takes this transaction, whatever its signatures are; nothing when one may. `coins` are those that the inputs spend, in order.
pub fn refusal_of_every_block(
    transaction: &Transaction,
    coins: &[SpentOutput],
) -> Option<&'static str> {
    if transaction.outputs.is_empty() {
        return Some("it pays nobody, it has no output (bad-txns-vout-empty)");
    }
    let mut amounts = transaction.outputs.iter().map(|output| output.value.0);
    if amounts.clone().any(|sats| sats < 0) {
        return Some("an output holds less than nothing (bad-txns-vout-negative)");
    }
    if amounts.any(|sats| sats > MOST_SATS) {
        return Some("an output holds more than all the bitcoins (bad-txns-vout-toolarge)");
    }
    let paid = total(transaction.outputs.iter().map(|output| output.value));
    if paid.is_none_or(|paid| paid.0 > MOST_SATS) {
        return Some("it pays more than all the bitcoins (bad-txns-txouttotal-toolarge)");
    }
    let mut spent = HashSet::new();
    if !transaction.inputs.iter().all(|input| spent.insert(input.previous_output)) {
        return Some("it spends the same coin twice (bad-txns-inputs-duplicate)");
    }
    let is_paid_for = fee_of(transaction, coins).is_some();
    (!is_paid_for).then_some("it pays more than it spends (bad-txns-in-belowout)")
}

/// Why nodes would not pass on a transaction that a block may take, whatever its signatures are. `coins` are those that the inputs spend, in order.
pub fn refusals(transaction: &Transaction, coins: &[SpentOutput]) -> Vec<String> {
    let scripts = coins.iter().map(|coin| coin.script_pubkey.as_slice());
    let signatures = legacy_sigop_count(transaction);
    let rules = ScriptFlags::POST_TAPROOT;
    let signature_cost = match transaction_sigop_cost(transaction, signatures, scripts, rules) {
        Ok(cost) => cost,
        Err(coins_are_not_all_there) => return vec![coins_are_not_all_there.to_string()],
    };
    let mut refusals = Vec::new();
    let mut refuse_if = |is_refused: bool, why: String| refusals.extend(is_refused.then_some(why));
    let version = transaction.version;
    refuse_if(
        !(1..=3).contains(&version),
        format!("its version is {version}, and they know 1, 2 and 3 (version)"),
    );
    let own_bytes = transaction.encoded_size_bytes(TransactionEncoding::WithoutWitness);
    refuse_if(
        own_bytes < SHORTEST_BYTES,
        format!("it has {own_bytes} bytes, {SHORTEST_BYTES} at least (tx-size-small)"),
    );
    let weight = transaction.weight_units();
    refuse_if(
        weight > HEAVIEST_UNITS,
        format!("it weighs {weight} units, {HEAVIEST_UNITS} at most (tx-size)"),
    );
    refuse_if(
        signature_cost > MOST_SIGNATURE_COST,
        "it has too many signatures to check (bad-txns-too-many-sigops)".to_owned(),
    );
    let vbytes = weight.max(signature_cost * UNITS_PER_SIGNATURE).div_ceil(4);
    refuse_if(
        version == 3 && vbytes > LARGEST_OF_VERSION_3_VBYTES,
        format!(
            "its version is 3, and it has more than {LARGEST_OF_VERSION_3_VBYTES} virtual bytes (TRUC-violation)"
        ),
    );
    refusals.extend(refusals_of_outputs(&transaction.outputs));
    let fee = fee_of(transaction, coins);
    let least =
        SerializedAmount(vbytes.div_ceil(VBYTES_PER_SATOSHI).try_into().unwrap_or(i64::MAX));
    if let Some(fee) = fee.filter(|fee| *fee < least) {
        let (fee, least) = (fee.to_decimal(), least.to_decimal());
        refusals.push(format!("its fee is {fee}, {least} at least (min relay fee not met)"));
    }
    refusals
}

fn refusals_of_outputs(outputs: &[TransactionOutput]) -> Vec<String> {
    let mut refusals = Vec::new();
    for (index, output) in outputs.iter().enumerate() {
        let script = output.script_pubkey.as_slice();
        let is_a_note = is_a_note(script);
        let is_known = is_a_note
            || Destination::of_script(script).is_some()
            || keys_in(script).is_some_and(|keys| keys <= MOST_KEYS_OF_AN_OUTPUT);
        if !is_known {
            refusals.push(format!("output {index} goes to no kind of address (scriptpubkey)"));
        }
        let least = least_worth(script);
        if !is_a_note && output.value < least {
            let (value, least) = (output.value.to_decimal(), least.to_decimal());
            refusals.push(format!("output {index} holds {value}, {least} at least (dust)"));
        }
    }
    refusals
}

/// Why nodes would not pass on this input, when its script says yes.
pub fn refusal_of_input(input: &TransactionInput, coin: &SpentOutput) -> Option<&'static str> {
    let script = coin.script_pubkey.as_slice();
    if input.script_sig.len() > LONGEST_INPUT_SCRIPT_BYTES {
        return Some("its input script has more than 1,650 bytes (scriptsig-size)");
    }
    if !is_push_only(&input.script_sig) {
        return Some("its input script does more than push items (scriptsig-not-pushonly)");
    }
    let destination = Destination::of_script(script);
    let is_known = match destination {
        Some(Destination::WitnessUnknown(_)) => false,
        Some(_) => true,
        None => keys_in(script).is_some(),
    };
    if !is_known {
        return Some(
            "its coin is at no kind of address that they know (bad-txns-nonstandard-inputs)",
        );
    }
    if redeem_script_sigop_count(script, &input.script_sig) > MOST_REDEEM_SIGNATURES {
        return Some("its script checks more than 15 signatures (bad-txns-nonstandard-inputs)");
    }
    // A segwit address in `3…`: the input script pushes it.
    let is_nested = matches!(destination, Some(Destination::ScriptHash(_)));
    let nested = || Destination::of_script(input.script_sig.get(1..)?);
    let items = input.witness.to_items();
    match if is_nested { nested() } else { destination } {
        _ if items.is_empty() => None,
        Some(Destination::WitnessV0ScriptHash(_)) => refusal_of_script_hash(&items),
        Some(Destination::WitnessV1Taproot(_)) if !is_nested => refusal_of_taproot(&items),
        Some(Destination::Anchor) if !is_nested => {
            Some("an anchor is spent without a witness (bad-witness-nonstandard)")
        }
        _ => None,
    }
}

fn refusal_of_script_hash(witness: &[Vec<u8>]) -> Option<&'static str> {
    let (script, items) = witness.split_last()?;
    if script.len() > LONGEST_WITNESS_SCRIPT_BYTES {
        return Some("its script has more than 3,600 bytes (bad-witness-nonstandard)");
    }
    if items.len() > MOST_WITNESS_ITEMS {
        return Some("its witness has more than 100 items (bad-witness-nonstandard)");
    }
    refusal_of_items(items)
}

fn refusal_of_taproot(witness: &[Vec<u8>]) -> Option<&'static str> {
    if taproot::annex_of(witness).is_some() {
        return Some("its witness has an annex, that nothing uses yet (bad-witness-nonstandard)");
    }
    let [items @ .., _, control] = witness else { return None };
    let version = control.first()? & taproot::LEAF_VERSION_MASK;
    if version == taproot::TAPSCRIPT_LEAF_VERSION { refusal_of_items(items) } else { None }
}

fn refusal_of_items(items: &[Vec<u8>]) -> Option<&'static str> {
    let is_long = items.iter().any(|item| item.len() > LONGEST_WITNESS_ITEM_BYTES);
    is_long.then_some("its witness has an item of more than 80 bytes (bad-witness-nonstandard)")
}

/// Text or numbers that somebody wrote in the chain, and that nobody spends.
fn is_a_note(script: &[u8]) -> bool {
    matches!(script, [RETURN, note @ ..] if is_push_only(note))
}

/// Less than this costs more to spend than it brings.
fn least_worth(script: &[u8]) -> SerializedAmount {
    let has_a_witness = Destination::of_script(script).is_some_and(|to| to.witness().is_some());
    let spending = if has_a_witness { SPENDING_WITH_WITNESS_VBYTES } else { SPENDING_VBYTES };
    // The amount takes 8 bytes, and the length of a script 1, or 3 for a long one.
    let output = 8 + if script.len() < 253 { 1 } else { 3 } + script.len();
    let sats = (output + spending) * DUST_SATS_PER_VBYTE;
    SerializedAmount(sats.try_into().unwrap_or(i64::MAX))
}

/// How many keys an old script holds: `<key> CHECKSIG`, or `2 <key> <key> <key> 3 CHECKMULTISIG`. Nothing for another script.
fn keys_in(script: &[u8]) -> Option<usize> {
    let (last, before) = script.split_last()?;
    if *last == CHECKSIG {
        return (after_a_key(before)?.is_empty()).then_some(1);
    }
    let (required, mut rest) = after_a_count(before).filter(|_| *last == CHECKMULTISIG)?;
    let mut keys = 0;
    while let Some(after) = after_a_key(rest) {
        keys += 1;
        rest = after;
    }
    let (count, rest) = after_a_count(rest)?;
    (rest.is_empty() && count == keys && (1..=keys).contains(&required)).then_some(keys)
}

fn after_a_key(script: &[u8]) -> Option<&[u8]> {
    match script {
        [33, 2 | 3, ..] => script.get(34..),
        [65, 4 | 6 | 7, ..] => script.get(66..),
        _ => None,
    }
}

fn after_a_count(script: &[u8]) -> Option<(usize, &[u8])> {
    match script {
        [number @ 0x51..=0x60, rest @ ..] => Some((usize::from(number - 0x50), rest)),
        [1, number @ 17..=20, rest @ ..] => Some((usize::from(*number), rest)),
        _ => None,
    }
}

/// What the inputs bring and the outputs do not take; nothing when they take more.
pub fn fee_of(transaction: &Transaction, coins: &[SpentOutput]) -> Option<SerializedAmount> {
    let brought = coins.iter().try_fold(0_u64, |sum, coin| sum.checked_add(coin.amount_sats))?;
    let taken = total(transaction.outputs.iter().map(|output| output.value))?;
    let fee = brought.checked_sub(taken.0.try_into().ok()?)?;
    Some(SerializedAmount(fee.try_into().ok()?))
}

/// Nothing when one of them is negative, or when they are too large to be true.
pub fn total(amounts: impl IntoIterator<Item = SerializedAmount>) -> Option<SerializedAmount> {
    let mut sum = 0_i64;
    for amount in amounts {
        sum = sum.checked_add(Some(amount.0).filter(|satoshis| *satoshis >= 0)?)?;
    }
    Some(SerializedAmount(sum))
}
