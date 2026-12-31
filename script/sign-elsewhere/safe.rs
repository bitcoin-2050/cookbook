//! Payments whose keys stay elsewhere: what a safe must sign, and what to do with its signatures.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_primitives::{Sha256, Transaction, ripemd160};
use bitcoin2050_script::sighash::SIGHASH_ALL;
use bitcoin2050_script::{
    InputError, SignatureVerifier, SpentOutput, TransactionDigests, VerificationFlags,
    verify_input_with_flags,
};

use crate::relay::{refusal_of_every_block, refusal_of_input, refusals};

/// The number of points of secp256k1. When S is a good signature, this number less S is one too.
const CURVE_ORDER: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe,
    0xba, 0xae, 0xdc, 0xe6, 0xaf, 0x48, 0xa0, 0x3b, 0xbf, 0xd2, 0x5e, 0x8c, 0xd0, 0x36, 0x41, 0x41,
];
/// The marks of a list and of a number, in a signature written in DER.
pub const DER_LIST: u8 = 0x30;
pub const DER_NUMBER: u8 = 0x02;

fn hash160(bytes: &[u8]) -> [u8; 20] {
    ripemd160(&Sha256::digest(bytes))
}

/// What a segwit address of this key holds: a zero, then the hash of the key.
fn program_of(key: &[u8]) -> Vec<u8> {
    [&[0, 20], hash160(key).as_slice()].concat()
}

/// What the input itself carries: nothing for `bc1q…`, the program for `3…`. An error when the coin is not that of the key.
fn script_sig_for(coin: &SpentOutput, key: &[u8]) -> Result<Vec<u8>, String> {
    let program = program_of(key);
    let wrapped = [&[0xa9, 20], hash160(&program).as_slice(), &[0x87]].concat();
    if coin.script_pubkey == program {
        return Ok(Vec::new());
    }
    if coin.script_pubkey == wrapped {
        return Ok([&[22], program.as_slice()].concat());
    }
    Err("its coin is not at a segwit address of this key".to_owned())
}

/// Nothing is signed for a payment that would never leave: no fee, or an amount too small for the nodes.
fn check_the_payment(transaction: &Transaction, coins: &[SpentOutput]) -> Result<(), String> {
    if let Some(why) = refusal_of_every_block(transaction, coins) {
        return Err(format!("no block would take it: {why}"));
    }
    let mut inputs = transaction.inputs.iter().zip(coins);
    let of_an_input = inputs.find_map(|(input, coin)| refusal_of_input(input, coin));
    let mut whys = of_an_input.map(str::to_owned).into_iter().chain(refusals(transaction, coins));
    whys.next().map_or(Ok(()), |why| Err(format!("the nodes would not relay it: {why}")))
}

/// The 32 bytes to sign for each input. The amounts and the outputs are under each hash: a safe that signs it signs that payment and
/// no other one (BIP143).
pub fn hashes_to_sign(
    transaction: &Transaction,
    coins: &[SpentOutput],
    keys: &[Vec<u8>],
) -> Result<Vec<[u8; 32]>, Box<dyn Error>> {
    check_the_payment(transaction, coins)?;
    let digests = TransactionDigests::new(transaction, coins)?;
    let mut hashes = Vec::new();
    for (input, (coin, key)) in coins.iter().zip(keys).enumerate() {
        script_sig_for(coin, key).map_err(|error| format!("input {input}: {error}"))?;
        // DUP HASH160 <hash of the key> EQUALVERIFY CHECKSIG: what an old address would hold.
        let script = [&[0x76, 0xa9, 20], hash160(key).as_slice(), &[0x88, 0xac]].concat();
        hashes.push(digests.segwit_v0(input, &script, SIGHASH_ALL.into())?.digest);
    }
    Ok(hashes)
}

/// What the safe gives for one input.
pub struct Signed {
    pub key: Vec<u8>,
    /// As it came, in DER or as 64 bytes.
    pub signature: Vec<u8>,
}

/// Puts the signatures in the payment, and verifies it as a node does before it passes it on.
pub fn attach(
    mut transaction: Transaction,
    coins: &[SpentOutput],
    signed: &[Signed],
) -> Result<Transaction, Box<dyn Error>> {
    for (index, (input, (coin, signed))) in
        transaction.inputs.iter_mut().zip(coins.iter().zip(signed)).enumerate()
    {
        let in_input = |error| format!("input {index}: {error}");
        input.script_sig = script_sig_for(coin, &signed.key).map_err(in_input)?;
        let mut signature = with_low_s(&signed.signature).map_err(in_input)?;
        signature.push(SIGHASH_ALL);
        input.witness.edit(|items| *items = vec![signature, signed.key.clone()]);
    }

    let verifier = SignatureVerifier::new();
    let digests = TransactionDigests::new(&transaction, coins)?;
    for input in 0..transaction.inputs.len() {
        let verdict =
            verify_input_with_flags(&verifier, &digests, input, VerificationFlags::STANDARD);
        if let Err(InputError::Script(error)) = verdict {
            return Err(format!("input {input}: {}", error.explanation()).into());
        }
    }
    drop(digests);
    check_the_payment(&transaction, coins)?;
    Ok(transaction)
}

/// The same signature, with the smaller of its two possible S. Safes give either one, and nodes pass on only that one (BIP146).
pub fn with_low_s(signature: &[u8]) -> Result<Vec<u8>, String> {
    let (r, s) =
        numbers_of(signature).ok_or("this is not a signature: give it in DER, or as 64 bytes")?;
    let other = curve_order_minus(&s);
    let numbers = [der_number(&r), der_number(&s.min(other))].concat();
    Ok([&[DER_LIST, numbers.len() as u8], numbers.as_slice()].concat())
}

/// R and S, on 32 bytes each. Most safes write them in DER, and some give the 64 bytes as they are.
pub fn numbers_of(signature: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    if let ([r, s], []) = signature.as_chunks() {
        return Some((*r, *s));
    }
    numbers_in_der(signature)
}

fn numbers_in_der(signature: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    let (&[DER_LIST, length], numbers) = signature.split_first_chunk()? else { return None };
    let (r, rest) = read_number(numbers)?;
    let (s, rest) = read_number(rest)?;
    (usize::from(length) == numbers.len() && rest.is_empty()).then_some((r, s))
}

fn read_number(bytes: &[u8]) -> Option<([u8; 32], &[u8])> {
    let (&[DER_NUMBER, length], rest) = bytes.split_first_chunk()? else { return None };
    let (written, rest) = rest.split_at_checked(length.into())?;
    // A zero in front says that the number is not negative.
    let digits = written.strip_prefix(&[0]).unwrap_or(written);
    let mut number = [0; 32];
    number.get_mut(32_usize.checked_sub(digits.len())?..)?.copy_from_slice(digits);
    Some((number, rest))
}

pub fn der_number(number: &[u8; 32]) -> Vec<u8> {
    let zeros = number.iter().take_while(|byte| **byte == 0).count().min(31);
    let mut digits = number[zeros..].to_vec();
    if digits[0] & 0x80 != 0 {
        digits.insert(0, 0);
    }
    [&[DER_NUMBER, digits.len() as u8], digits.as_slice()].concat()
}

/// The other S of a signature.
pub fn curve_order_minus(number: &[u8; 32]) -> [u8; 32] {
    let mut difference = [0; 32];
    let mut borrowed = false;
    for index in (0..32).rev() {
        let (digit, first) = CURVE_ORDER[index].overflowing_sub(number[index]);
        let (digit, second) = digit.overflowing_sub(borrowed.into());
        difference[index] = digit;
        borrowed = first || second;
    }
    difference
}
