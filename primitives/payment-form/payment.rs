//! What a customer typed or scanned in a "pay to" field: an address, or a `bitcoin:` link with its amount.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_primitives::SerializedAmount;
use bitcoin2050_primitives::address::{
    AddressError, AddressPrefixes, Destination, decode_destination, encode_destination,
};

const LINK_START: &str = "bitcoin:";

#[derive(Debug, PartialEq, Eq)]
pub struct Payment {
    /// Always written the same way, whatever was typed: compare it, keep it.
    pub address: String,
    /// In satoshis inside. Nothing when the link asks for no amount.
    pub amount: Option<SerializedAmount>,
    /// What the output of the transaction holds.
    pub script: Vec<u8>,
}

/// The payment, or what to say to the customer.
pub fn read_payment(typed: &str) -> Result<Payment, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err("Type an address.".to_owned());
    }
    let (address, options) = match without_link_start(typed) {
        Some(link) => link.split_once('?').unwrap_or((link, "")),
        None => (typed, ""),
    };
    let destination =
        if address.is_empty() { first_among(options)? } else { read_address(address)? };
    Ok(Payment {
        address: encode_destination(&destination, &AddressPrefixes::MAINNET),
        amount: read_amount(options)?,
        script: destination.script_pubkey(),
    })
}

fn read_address(address: &str) -> Result<Destination, String> {
    let destination = decode_destination(address, &AddressPrefixes::MAINNET)
        .map_err(|error| advice(address, &error))?;
    if matches!(destination, Destination::Anchor | Destination::WitnessUnknown(_)) {
        // No key opens these today. Once Bitcoin gives them a rule, a newer version of the crate names them.
        return Err("Anybody could take what is paid to this address. Give another one.".to_owned());
    }
    Ok(destination)
}

/// A link may leave the place of the address empty, and give one or several among its options, `bitcoin:?bc=bc1q…&bc=bc1p…` (BIP 321). Any of them is good:
/// the first one that can be paid is taken.
fn first_among(options: &str) -> Result<Destination, String> {
    let named = options.split('&').filter_map(|option| option.split_once('='));
    let addresses = named.filter(|(name, _)| name.eq_ignore_ascii_case("bc"));
    let mut read = addresses.map(|(_, address)| read_address(address));
    // None in a link for Lightning alone, `bitcoin:?lightning=…`, or in one that was cut.
    let first = read.next().ok_or("This link has no Bitcoin address. Ask for one.")?;
    first.or_else(|words| read.find_map(Result::ok).ok_or(words))
}

/// What follows `bitcoin:`, which a QR code often writes in capitals.
fn without_link_start(typed: &str) -> Option<&str> {
    let (start, link) = typed.split_at_checked(LINK_START.len())?;
    start.eq_ignore_ascii_case(LINK_START).then_some(link)
}

/// The errors of the crate say what is wrong to a developer. A customer needs to know what to do.
fn advice(address: &str, error: &AddressError) -> String {
    let is_for_tests = AddressPrefixes::of_address(address).is_some();
    let advice = match error {
        _ if is_for_tests => "This address is for tests: real bitcoins sent there would be lost.",
        AddressError::Bech32(_) | AddressError::Base58ChecksumOrLength => {
            "A letter of this address is wrong or missing. Copy it again, whole."
        }
        _ => "This is not a Bitcoin address.",
    };
    advice.to_owned()
}

/// `1.500000000` is a whole number of satoshis all the same: beyond the eighth digit, zeros say nothing.
fn without_empty_digits(amount: &str) -> &str {
    const DIGITS_OF_A_SATOSHI: usize = 8;
    let end = amount.find('.').map_or(amount.len(), |point| point + 1 + DIGITS_OF_A_SATOSHI);
    match amount.split_at_checked(end) {
        Some((whole, more)) if more.bytes().all(|digit| digit == b'0') => whole,
        _ => amount,
    }
}

/// The amount of a link, `amount=0.29&label=Shop` (BIP 321). A QR code in capitals has `AMOUNT=0.29`.
fn read_amount(options: &str) -> Result<Option<SerializedAmount>, String> {
    let mut found = None;
    for option in options.split('&') {
        let (name, value) = option.split_once('=').unwrap_or((option, ""));
        let name = name.to_ascii_lowercase();
        if name.starts_with("req-") {
            // The one who made the link says that whoever does not understand this must not pay.
            return Err("This link asks for something that we cannot do.".to_owned());
        }
        if name == "amount" {
            let amount = SerializedAmount::parse_payment(without_empty_digits(value))
                .map_err(|error| format!("The amount is wrong: {error}."))?;
            if found.replace(amount).is_some() {
                return Err("This link has two amounts.".to_owned());
            }
        }
    }
    Ok(found)
}
