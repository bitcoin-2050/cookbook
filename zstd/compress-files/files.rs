//! Files made smaller, and opened again, with the whole processor. What you give stays where it is.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::available_parallelism;

use bitcoin2050_zstd::stream::{copy_decode, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

use crate::new_file::{NewFile, named, with_ending};

/// Writes `report.csv.zst` beside `report.csv`. The level goes from 1, the fastest, to 22, the smallest.
pub fn pack(path: &Path, level: CompressionLevel) -> io::Result<PathBuf> {
    let (mut source, original) = open_file(path)?;

    // The file is cut in pieces, and each thread takes one. The result is one ordinary file.
    let mut parameters = CompressionParameters::new(level);
    let threads = CompressionParameter::Threads(available_parallelism().ok());
    parameters.set(threads).map_err(io::Error::other)?;

    let packed = with_ending(path, ".zst");
    let mut encoder =
        Encoder::with_parameters(NewFile::create_like(&packed, &original)?, &parameters);
    // The size is written first: `zstd -l` shows it, and a file that changes meanwhile is refused.
    encoder.set_pledged_source_size(Some(original.len())).map_err(io::Error::other)?;
    let named = |error: io::Error| named_if_it_grew(path, &original, &error);
    io::copy(&mut source, &mut encoder).map_err(named)?;
    encoder.finish().map_err(named)?.keep()?;
    Ok(packed)
}

/// A file that changes is refused by the encoder, in words that are for programs.
fn named_if_it_grew(path: &Path, before: &Metadata, error: &io::Error) -> io::Error {
    let is_the_same = fs::metadata(path).is_ok_and(|now| now.len() == before.len());
    let changed = io::Error::other("it changed while it was packed");
    named(path, if is_the_same { error } else { &changed })
}

/// Writes `report.csv` beside `report.csv.zst`.
pub fn open(packed: &Path) -> io::Result<PathBuf> {
    if packed.extension().is_none_or(|ending| ending != "zst") {
        return Err(named(packed, &io::Error::other("the name does not end in .zst")));
    }
    let (source, original) = open_file(packed)?;
    let opened = packed.with_extension("");
    let mut file = NewFile::create_like(&opened, &original)?;
    copy_decode(source, &mut file).map_err(|error| named(packed, &error))?;
    file.keep()?;
    Ok(opened)
}

/// Looks before it opens: Windows does not open a folder, and a pipe would keep us waiting for ever for somebody to write in it.
fn open_file(path: &Path) -> io::Result<(File, Metadata)> {
    let metadata = fs::metadata(path).map_err(|error| named(path, &error))?;
    let refused = |why: &str| Err(named(path, &io::Error::other(why)));
    if metadata.is_dir() {
        return refused("this is a folder");
    }
    if !metadata.is_file() {
        return refused("this is a pipe or a device, and not a file");
    }
    Ok((File::open(path).map_err(|error| named(path, &error))?, metadata))
}
