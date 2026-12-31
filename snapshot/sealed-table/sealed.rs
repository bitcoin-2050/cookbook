//! A table in one file, with a seal of 64 characters: years later, or on the telephone, it tells that this is the same table.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::io::Read;
use std::path::Path;
use std::thread;

use bitcoin2050_primitives::{BlockHash, Sha256};
use bitcoin2050_snapshot::{
    Coin, Network, OutPoint, ReadProgress, SetHashError, SetHasher, SnapshotAnchor, SnapshotCoin,
    SnapshotMetadata, SnapshotReader, SnapshotWriter, UtxoSetHash, VerifyError,
    compare_in_database_order, verify_snapshot,
};

use crate::every_processor::on_every_processor;
use crate::given_files::open_file;
use crate::new_file::NewFile;
use crate::rows::{Row, cells_of, rows_written_here};

/// Before each piece of a row. In Bitcoin, a text that starts with the letter `j` can never be used, and the format refuses it.
const MARK: u8 = 0;
/// The format takes 10,000 bytes in one entry, the mark included. A longer row takes several.
const PIECE_BYTES: usize = 9_999;
/// The format gives a height to each entry. A table has none.
const ONLY_HEIGHT: u32 = 1;
/// The titles have this key, and a heading with them. No other row does.
const KEY_ON_TOP: [u8; 32] = [0; 32];
/// What a processor hashes at once.
const ROWS_AT_ONCE: usize = 4_096;

/// Writes the rows, the titles first, in a new file, and gives the seal. Two tables have the same one when they have the same rows, in
/// any order below the titles.
pub fn save(rows: &[Row], file: &Path) -> Result<UtxoSetHash, Box<dyn Error>> {
    if file.exists() {
        return Err(format!("{}: there is a file already", file.display()).into());
    }
    let (on_top, others): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|row| row.is_on_top);
    let on_top: Vec<&[u8]> = on_top.iter().map(|row| row.text.as_slice()).collect();
    let mut entries = entries_of(KEY_ON_TOP, &on_top.join(&b'\n'));
    let parts: Vec<&[&Row]> = others.chunks(ROWS_AT_ONCE).collect();
    let entries_of_rows = |rows: &&[&Row]| -> Vec<SnapshotCoin> {
        rows.iter().flat_map(|row| entries_of(Sha256::digest(&row.key), &row.text)).collect()
    };
    entries.extend(on_every_processor(&parts, entries_of_rows).into_iter().flatten());
    entries
        .sort_unstable_by(|one, other| compare_in_database_order(&one.outpoint, &other.outpoint));
    // It has a name that no other program has until it is whole, then its own if that one is still free.
    let mut new = NewFile::create(file)?;
    // The seal is made while the disk writes.
    let (written, seal) = thread::scope(|scope| {
        let seal = scope.spawn(|| seal_of(&entries));
        (write(&mut new, &entries), seal.join())
    });
    written?;
    let seal = seal.map_err(|_| "the seal could not be made")??;
    new.keep()?;
    Ok(seal)
}

fn write(new: &mut NewFile, entries: &[SnapshotCoin]) -> Result<(), Box<dyn Error>> {
    let metadata = SnapshotMetadata {
        network: Network::Regtest,
        base_block_hash: BlockHash::default(),
        coin_count: entries.len().try_into()?,
    };
    let mut writer = SnapshotWriter::new(new, &metadata)?;
    for SnapshotCoin { outpoint, coin } in entries {
        writer.write_coin(outpoint, coin)?;
    }
    writer.finish()?;
    Ok(())
}

fn seal_of(entries: &[SnapshotCoin]) -> Result<UtxoSetHash, SetHashError> {
    let mut hasher = SetHasher::new();
    entries.iter().try_for_each(|entry| hasher.add(entry))?;
    hasher.finish()
}

/// Gives the rows back, the titles first and the others in the order of their cells. Not one of them comes out of a file that is not
/// the one that was sealed.
pub fn open(file: &Path, seal: UtxoSetHash) -> Result<Vec<Row>, Box<dyn Error>> {
    let sealed = SnapshotAnchor::from_trusted_values(
        Network::Regtest,
        ONLY_HEIGHT,
        BlockHash::default(),
        seal,
    );
    // Read once, whole: on the disk of somebody else, a second reading could give another table than the one that was verified.
    let mut bytes = Vec::new();
    open_file(file)?.read_to_end(&mut bytes)?;
    verify_snapshot(bytes.as_slice(), &sealed).map_err(|error| match error {
        VerifyError::HashMismatch { computed, .. } => {
            format!("this is not the table that was sealed: the seal of this one is {computed}")
        }
        VerifyError::BaseBlockMismatch { .. } | VerifyError::NetworkMismatch { .. } => {
            "this is not a sealed table".to_owned()
        }
        other => format!("this is not a sealed table, or it is damaged: {other}"),
    })?;
    let mut texts: BTreeMap<[u8; 32], BTreeMap<u32, Vec<u8>>> = BTreeMap::new();
    let mut reader = SnapshotReader::open(bytes.as_slice())?;
    let mut entry = SnapshotCoin::empty();
    while reader.read_coin(&mut entry)? == ReadProgress::CoinRead {
        let piece = entry.coin.script_pubkey.get(1..).unwrap_or_default().to_vec();
        let OutPoint { txid, output_index } = entry.outpoint;
        texts.entry(txid).or_default().insert(output_index, piece);
    }
    let text_of =
        |pieces: BTreeMap<u32, Vec<u8>>| pieces.into_values().collect::<Vec<_>>().concat();
    let on_top = texts.remove(&KEY_ON_TOP).map(text_of);
    let others: Vec<Vec<u8>> = texts.into_values().map(text_of).collect();
    let mut rows = Vec::new();
    if let Some(on_top) = on_top {
        rows = rows_written_here(&on_top, usize::MAX)?;
    }
    if !others.is_empty() {
        let mut others = rows_written_here(&others.join(&b'\n'), 0)?;
        others.sort_by_cached_key(|row| (number_in(&row.key), row.key.clone()));
        // Where several cells name a row, the second one tells next, and so on.
        for alike in others.chunk_by_mut(|one, other| one.key == other.key) {
            alike.sort_by_cached_key(|row| -> Vec<(u64, String)> {
                cells_of(row).into_iter().map(|cell| (number_in(cell.as_bytes()), cell)).collect()
            });
        }
        rows.extend(others);
    }
    Ok(rows)
}

/// One entry for each piece of the row. A short row has one.
fn entries_of(key: [u8; 32], text: &[u8]) -> Vec<SnapshotCoin> {
    let entry = |(output_index, piece): (u32, &[u8])| {
        let coin = Coin {
            height: ONLY_HEIGHT,
            is_coinbase: false,
            amount_sats: 0,
            script_pubkey: [&[MARK], piece].concat().into(),
        };
        SnapshotCoin { outpoint: OutPoint { txid: key, output_index }, coin }
    };
    (0..).zip(text.chunks(PIECE_BYTES)).map(entry).collect()
}

/// Numbers come first, 9 before 10. Words follow, in the order of their letters.
fn number_in(key: &[u8]) -> u64 {
    str::from_utf8(key).ok().and_then(|key| key.parse().ok()).unwrap_or(u64::MAX)
}
