//! The networks of Bitcoin, by their names.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_block_files::NetworkMagic;
use bitcoin2050_consensus::ChainParameters;

/// How the files of that network start, and its rules.
pub fn network_called(name: &str) -> Result<(NetworkMagic, &'static ChainParameters), String> {
    match name {
        "mainnet" => Ok((NetworkMagic::MAINNET, &ChainParameters::MAINNET)),
        "testnet4" => Ok((NetworkMagic::TESTNET4, &ChainParameters::TESTNET4)),
        "signet" => Ok((NetworkMagic::SIGNET, &ChainParameters::SIGNET)),
        "regtest" => Ok((NetworkMagic::REGTEST, &ChainParameters::REGTEST)),
        other => Err(format!("{other}: the networks are mainnet, testnet4, signet and regtest")),
    }
}
