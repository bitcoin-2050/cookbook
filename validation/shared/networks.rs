//! The networks of Bitcoin, by their names, and the signets that people make for themselves.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_block_files::NetworkMagic;
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_consensus::signet_message_start;
use bitcoin2050_primitives::hex;

/// How the files of that network start, and its rules. `signet` is the public one; `signet:<challenge>` is one of your own, with the challenge that its nodes have
/// after `signetchallenge=`.
pub fn network_called(name: &str) -> Result<(NetworkMagic, &'static ChainParameters), String> {
    if let Some(challenge) = name.strip_prefix("signet:") {
        return own_signet(challenge).map_err(|error| format!("{name}: {error}"));
    }
    match name {
        "mainnet" => Ok((NetworkMagic::MAINNET, &ChainParameters::MAINNET)),
        "testnet4" => Ok((NetworkMagic::TESTNET4, &ChainParameters::TESTNET4)),
        "signet" => Ok((NetworkMagic::SIGNET, &ChainParameters::SIGNET)),
        "regtest" => Ok((NetworkMagic::REGTEST, &ChainParameters::REGTEST)),
        other => Err(format!("{other}: the networks are mainnet, testnet4, signet and regtest")),
    }
}

/// Its blocks answer to its challenge, and to no other (BIP 325): under the rules of the public signet, each of them would be refused.
fn own_signet(challenge: &str) -> Result<(NetworkMagic, &'static ChainParameters), String> {
    let challenge = hex::decode(challenge).map_err(|error| error.to_string())?;
    if challenge.is_empty() {
        return Err("give the challenge in hexadecimal, after the two dots".to_owned());
    }
    // Kept until the program ends: it judges one network.
    let challenge: &'static [u8] = challenge.leak();
    let parameters = Box::leak(Box::new(ChainParameters::signet_of_challenge(challenge)));
    Ok((NetworkMagic::from_bytes(signet_message_start(challenge)), parameters))
}
