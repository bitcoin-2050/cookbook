//! What addresses own in a snapshot of the coins. One reading of the file answers for all of them.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::io::Read;

use bitcoin2050_primitives::address::{AddressError, AddressPrefixes, decode_destination};
use bitcoin2050_primitives::constants::MAX_MONEY_SATS;
use bitcoin2050_snapshot::{Network, ReadProgress, SnapshotCoin, SnapshotReader};

/// What one address owns.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Balance {
    pub coin_count: u64,
    pub sats: u64,
}

/// The balance of each address, in the order given. One given twice, or once in capitals, has its answer each time.
pub fn balances_of(
    snapshot: impl Read,
    addresses: &[&str],
) -> Result<Vec<Balance>, Box<dyn Error>> {
    let mut reader = SnapshotReader::open(snapshot)?;
    let network = reader.metadata().network;
    // An address is a script in short form, and coins hold the script. A wrong letter is found here, before the file is read.
    let script_of = |address: &&str| match decode_destination(address, prefixes_of(network)) {
        Ok(destination) => Ok(destination.script_pubkey()),
        Err(error) => Err(format!("{address}: {}", why_refused(address, network, &error))),
    };
    let scripts: Vec<Vec<u8>> = addresses.iter().map(script_of).collect::<Result<_, _>>()?;

    let mut balance_of_script: HashMap<&[u8], Balance> =
        scripts.iter().map(|script| (script.as_slice(), Balance::default())).collect();
    let mut entry = SnapshotCoin::empty();
    while reader.read_coin(&mut entry)? == ReadProgress::CoinRead {
        if let Some(balance) = balance_of_script.get_mut(&entry.coin.script_pubkey[..]) {
            balance.coin_count += 1;
            balance.sats += entry.coin.amount_sats;
            if balance.sats > MAX_MONEY_SATS.cast_unsigned() {
                return Err("these are more bitcoins than can exist: the file is false".into());
            }
        }
    }
    Ok(scripts.iter().map(|script| balance_of_script[script.as_slice()]).collect())
}

fn prefixes_of(network: Network) -> &'static AddressPrefixes {
    match network {
        Network::Mainnet => &AddressPrefixes::MAINNET,
        Network::Regtest => &AddressPrefixes::REGTEST,
        _ => &AddressPrefixes::TEST_CHAINS,
    }
}

fn why_refused(address: &str, of_the_file: Network, error: &AddressError) -> String {
    let has_this_address =
        |network: &Network| decode_destination(address, prefixes_of(*network)).is_ok();
    let networks = [Network::Mainnet, Network::Testnet4, Network::Regtest];
    match networks.into_iter().find(has_this_address) {
        Some(other) => {
            format!("an address of {}, and this file is of {}", said(other), said(of_the_file))
        }
        None => error.to_string(),
    }
}

/// The networks for tests have the same addresses, but for regtest.
fn said(network: Network) -> &'static str {
    match network {
        Network::Mainnet => "the main network",
        Network::Regtest => "regtest",
        _ => "a test network",
    }
}
