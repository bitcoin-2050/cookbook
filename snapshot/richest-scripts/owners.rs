//! Who owns what: the coins of a snapshot, added up by owner.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::io::Read;

use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::constants::MAX_MONEY_SATS;
use bitcoin2050_primitives::hex;
use bitcoin2050_snapshot::{Network, ReadProgress, SnapshotCoin, SnapshotReader};

/// 21 million bitcoins.
const MOST_THAT_CAN_EXIST_SATS: u64 = MAX_MONEY_SATS.cast_unsigned();

pub struct Wealth {
    pub network: Network,
    pub coin_count: u64,
    pub total_sats: u64,
    /// The script that locks the coins, and what they hold. The richest first.
    pub owners: Vec<(Vec<u8>, u64)>,
}

/// Reads the whole file, one coin after the other. It keeps an entry in memory for each owner.
pub fn wealth_in(snapshot: impl Read) -> Result<Wealth, Box<dyn Error>> {
    let mut reader = SnapshotReader::open(snapshot)?;
    let network = reader.metadata().network;
    let (mut coin_count, mut total_sats) = (0, 0_u64);
    let mut sats_of_script: HashMap<Vec<u8>, u64> = HashMap::new();
    let mut entry = SnapshotCoin::empty();
    while reader.read_coin(&mut entry)? == ReadProgress::CoinRead {
        let sats = entry.coin.amount_sats;
        coin_count += 1;
        total_sats += sats;
        if total_sats > MOST_THAT_CAN_EXIST_SATS {
            return Err("these are more bitcoins than can exist: the file is false".into());
        }
        *sats_of_script.entry(entry.coin.script_pubkey.to_vec()).or_insert(0) += sats;
    }
    let mut owners: Vec<_> = sats_of_script.into_iter().collect();
    // At equal wealth, by script: the same file always gives the same list.
    owners.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    Ok(Wealth { network, coin_count, total_sats, owners })
}

/// Its address. A few scripts have none, those of the first years among them: their bytes then.
pub fn name_of(script: &[u8], network: Network) -> String {
    let prefixes = match network {
        Network::Mainnet => &AddressPrefixes::MAINNET,
        Network::Regtest => &AddressPrefixes::REGTEST,
        _ => &AddressPrefixes::TEST_CHAINS,
    };
    Destination::of_script(script)
        .map_or_else(|| hex::encode(script), |found| encode_destination(&found, prefixes))
}
