//! The coins of a snapshot as a table for a spreadsheet: transaction, output, block, mined or not, bitcoins, address.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::{Read, Write};

use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::{OutPoint, SerializedAmount};
use bitcoin2050_snapshot::{Network, ReadProgress, SnapshotCoin, SnapshotReader};

/// What a sheet holds in the usual programs, the line of titles included.
const MOST_ROWS: usize = 1_048_576;

/// Writes a row for each coin of this amount or more.
pub fn write_table(
    snapshot: impl Read,
    smallest_sats: u64,
    table: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let mut reader = SnapshotReader::open(snapshot)?;
    let prefixes = match reader.metadata().network {
        Network::Mainnet => &AddressPrefixes::MAINNET,
        Network::Regtest => &AddressPrefixes::REGTEST,
        _ => &AddressPrefixes::TEST_CHAINS,
    };
    writeln!(table, "transaction,output,block,mined,bitcoins,address")?;
    let (mut row_count, mut entry) = (1, SnapshotCoin::empty());
    while reader.read_coin(&mut entry)? == ReadProgress::CoinRead {
        if entry.coin.amount_sats < smallest_sats {
            continue;
        }
        row_count += 1;
        // For a database, which has no such limit, remove these lines.
        if row_count > MOST_ROWS {
            return Err("more rows than a sheet can hold: raise the smallest amount".into());
        }
        write_row(table, &entry, prefixes)?;
    }
    table.flush()?;
    Ok(())
}

fn write_row(
    table: &mut impl Write,
    entry: &SnapshotCoin,
    prefixes: &AddressPrefixes,
) -> Result<(), Box<dyn Error>> {
    let SnapshotCoin { outpoint, coin } = entry;
    // As explorers show it, the reverse of what the file holds.
    let txid = OutPoint::from(*outpoint).txid;
    let mined = if coin.is_coinbase { "yes" } else { "no" };
    let bitcoins = SerializedAmount(coin.amount_sats.try_into()?).to_decimal();
    // Some scripts have no address: those of the first years pay a public key.
    let address = Destination::of_script(&coin.script_pubkey)
        .map(|destination| encode_destination(&destination, prefixes))
        .unwrap_or_default();
    let (output, block) = (outpoint.output_index, coin.height);
    writeln!(table, "{txid},{output},{block},{mined},{bitcoins},{address}")?;
    Ok(())
}
