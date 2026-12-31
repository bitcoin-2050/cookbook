//! A minute of measures in one small file, and a folder of them.

#![allow(dead_code, reason = "the station packs, the office unpacks")]

use std::error::Error;
use std::fmt::Display;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bitcoin2050_compact_encoding::{
    StreamCursor, open_container, write_container, write_leb128, zigzag,
};
use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::leftovers::remove_leftovers;
use crate::whole_file::{lock_in_time, open_ours};

/// The station and the office both give this name: a key that opens another program does not open this one.
pub const PURPOSE: &str = "weather-stations v2";

/// What a measure holds, in whole numbers: they come back exactly. Put your own columns, and fill them in `measure`, in `main.rs`.
pub const COLUMNS: [&str; 4] = ["time_ms", "wind_cm_per_s", "temperature_c_x100", "pressure_pa"];
pub type Measure = [i64; COLUMNS.len()];
pub const TIME_BETWEEN_MEASURES: Duration = Duration::from_secs(1);

/// The first byte of a batch. Change it when the columns change.
const FORMAT_VERSION: u8 = 1;
/// Of its SHA-256, what the name of a batch has.
const DIGITS_BYTES: usize = 8;
/// What a batch may take in memory once opened.
const LARGEST_OPENED_BATCH_BYTES: u64 = 1 << 20;

/// Each column in a stream of its own, and each number as what it adds to the one above: most of them take one byte, and zstd
/// finds the rest.
pub fn pack(batch: &[Measure]) -> Vec<u8> {
    let mut columns: [Vec<u8>; COLUMNS.len()] = Default::default();
    write_leb128(&mut columns[0], batch.len() as u64);
    let mut last = [0; COLUMNS.len()];
    for measure in batch {
        for (place, column) in columns.iter_mut().enumerate() {
            write_leb128(column, zigzag(measure[place].wrapping_sub(last[place])));
        }
        last = *measure;
    }
    let container = write_container(FORMAT_VERSION, &columns.each_ref().map(Vec::as_slice));
    compress(&container, &EncoderOptions::new(CompressionLevel::DEFAULT))
}

pub fn unpack(packed: &[u8]) -> Result<Vec<Measure>, Box<dyn Error>> {
    let limits = DecoderLimits::for_output(LARGEST_OPENED_BATCH_BYTES);
    let container = decompress(packed, &limits, None)?;
    let columns: [&[u8]; COLUMNS.len()] = open_container(&container, FORMAT_VERSION)?;
    let mut place = 0;
    let mut columns = columns.map(|column| {
        place += 1;
        StreamCursor::new(COLUMNS[place - 1], column) // the name is for the errors
    });
    let mut batch = Vec::new();
    let mut last = [0_i64; COLUMNS.len()];
    for _ in 0..columns[0].read_count()? {
        for (value, column) in last.iter_mut().zip(&mut columns) {
            *value = value.wrapping_add(column.read_zigzag()?);
        }
        batch.push(last);
    }
    for column in columns {
        column.expect_end()?;
    }
    Ok(batch)
}

/// The batches of a folder, the oldest first.
pub fn batches_in(folder: &Path) -> Result<Vec<(i64, PathBuf)>, Box<dyn Error>> {
    let mut batches = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let path = entry?.path();
        let is_batch = path.extension().is_some_and(|extension| extension == "batch");
        let name = path.file_stem().and_then(|name| name.to_str()?.rsplit_once('-'));
        let first_time = name.and_then(|(first_time, _)| first_time.parse().ok());
        if let Some(first_time) = first_time.filter(|_| is_batch) {
            batches.push((first_time, path));
        }
    }
    batches.sort_unstable();
    Ok(batches)
}

/// The file of a batch: the time of its first measure, then the start of its SHA-256. A clock that goes back after a power cut gives one time to two
/// batches, and neither takes the place of the other.
pub fn path_of(folder: &Path, first_time: i64, packed: &[u8]) -> PathBuf {
    let digits = hex::encode(&Sha256::digest(packed)[..DIGITS_BYTES]);
    folder.join(format!("{first_time}-{digits}.batch"))
}

/// Makes the folder, and holds it as long as the file that this gives: two programs in one folder would take the batches of each other. The
/// halves of batches that a power cut left there go away.
pub fn folder_for_us_alone(folder: &Path) -> Result<File, String> {
    let in_folder = |error: &dyn Display| named(folder, error);
    fs::create_dir_all(folder).map_err(|error| in_folder(&error))?;
    let lock = open_ours(&folder.join("lock"), OpenOptions::new().write(true));
    let lock = lock.map_err(|error| in_folder(&error))?;
    match lock_in_time(&lock) {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(in_folder(&"another program is using this folder"));
        }
        Err(TryLockError::Error(error)) => return Err(in_folder(&error)),
    }
    remove_leftovers(folder)?;
    Ok(lock)
}

pub fn named(path: &Path, error: &dyn Display) -> String {
    format!("{}: {error}", path.display())
}
