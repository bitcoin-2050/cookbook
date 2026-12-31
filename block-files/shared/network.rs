//! The network that a command names.

use bitcoin2050_block_files::NetworkMagic;

pub fn magic_of(network: &str) -> Result<NetworkMagic, String> {
    match network {
        "mainnet" => Ok(NetworkMagic::MAINNET),
        "testnet4" => Ok(NetworkMagic::TESTNET4),
        "signet" => Ok(NetworkMagic::SIGNET),
        "regtest" => Ok(NetworkMagic::REGTEST),
        other => Err(format!(
            "no network is called `{other}`: it is mainnet, testnet4, signet or regtest"
        )),
    }
}
