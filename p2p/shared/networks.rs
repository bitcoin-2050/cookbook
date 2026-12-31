//! The networks of Bitcoin, by the names that the programs of this page read. It stands alone, so that a program that calls no node does
//! without the crate `p2p`, and without a C compiler.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_p2p::network::Network;

pub fn network_called(name: &str) -> Result<Network, String> {
    match name {
        "mainnet" => Ok(Network::Mainnet),
        "testnet4" => Ok(Network::Testnet4),
        "signet" => Ok(Network::Signet),
        "regtest" => Ok(Network::Regtest),
        other => Err(format!("{other}: a network is mainnet, testnet4, signet or regtest")),
    }
}
