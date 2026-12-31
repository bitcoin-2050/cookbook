//! The script that an address stands for, on the test network `regtest`.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};

/// Where the addresses of this page are. For the real money, it is `MAINNET`.
pub const NETWORK: &AddressPrefixes = &AddressPrefixes::REGTEST;

/// Refuses the address of another network: paid there, the money would be lost.
pub fn script_of(address: &str) -> Result<Vec<u8>, String> {
    decode_destination(address, NETWORK).map(|destination| destination.script_pubkey()).map_err(
        |error| match AddressPrefixes::of_address(address) {
            Some(_) => format!("`{address}` is an address of another network, not of regtest"),
            None => format!("`{address}` is not an address: {error}"),
        },
    )
}
