//! Small records compressed with a dictionary that changes over the years, and all of them still open.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::Sha256;
use bitcoin2050_zstd::dictionary::{
    DictionarySet, TrainingMethod, TrainingOptions, TrainingSamples, decompress_with_set,
};
use bitcoin2050_zstd::{
    Compressor, DecodeError, DecoderLimits, Dictionary, EncoderDictionary, EncoderOptions,
    train_dictionary,
};

use crate::new_file::{NewFile, named, rename_to_free};

/// None of our records is longer.
pub const MAX_RECORD_BYTES: u64 = 64 * 1024;

/// Near the end of each dictionary, and behind it the start of the SHA-256 of all that is before. They are bytes like others for who compresses with it:
/// `zstd -D` takes the file as it is.
const CHECK_MARK: [u8; 8] = *b" sha256 ";
const CHECK_BYTES: usize = 8;

/// Makes a dictionary out of records of today, a thousand or more. It goes beside the older ones, under a number that none of them has.
pub fn learn(folder: &Path, records: &[&[u8]]) -> Result<PathBuf, Box<dyn Error>> {
    let samples = TrainingSamples::new(records)?;
    let trained = train_dictionary(&samples, TrainingMethod::fast_cover(), TrainingOptions::new())?;
    let trained = with_a_check(trained.bytes);
    fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
    let known = dictionaries_in(folder)?;
    // One more than the last, and not the number of files: some may be gone.
    let last = known.last().map_or(0, |(last, _)| *last);
    let path = folder.join(format!("{:04}.dictionary", last + 1));
    for (number, same) in &known {
        if read(same)? != trained {
            continue;
        }
        // The same records teach nothing new. If this dictionary was no longer the last, it becomes it again: a record knows its own by
        // the number inside, and not by the name of the file.
        if *number == last {
            return Ok(same.clone());
        }
        rename_to_free(same, &path)?;
        return Ok(path);
    }
    let mut file = NewFile::create(&path)?;
    file.write_all(&trained)?;
    file.keep()?;
    Ok(path)
}

/// From the oldest to the newest.
fn dictionaries_in(folder: &Path) -> io::Result<Vec<(u64, PathBuf)>> {
    let mut dictionaries = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(number) = name.strip_suffix(".dictionary").and_then(|name| name.parse().ok()) {
            dictionaries.push((number, path));
        }
    }
    dictionaries.sort();
    Ok(dictionaries)
}

/// One that the disk has damaged would pack new records that nobody opens once its good copy is back.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    let bytes = fs::read(path).map_err(|error| named(path, &error))?;
    if is_damaged(&bytes) {
        let advice = "the disk has damaged this dictionary: put its copy back. No copy? Move it out of this folder: the records of the others open";
        return Err(named(path, &io::Error::new(io::ErrorKind::InvalidData, advice)));
    }
    Ok(bytes)
}

fn with_a_check(mut dictionary: Vec<u8>) -> Vec<u8> {
    dictionary.extend(CHECK_MARK);
    let check = check_of(&dictionary);
    dictionary.extend(check);
    dictionary
}

/// A dictionary of before has no check, and nobody knows whether it is as it was written.
fn is_damaged(bytes: &[u8]) -> bool {
    let Some((marked, check)) = bytes.split_last_chunk::<CHECK_BYTES>() else {
        return false; // too short for a dictionary: it is refused as such
    };
    // The disk may have damaged the mark itself, and not all of it.
    let letters_of_the_mark = marked.iter().rev().zip(CHECK_MARK.iter().rev());
    let same_letters = letters_of_the_mark.filter(|(letter, ours)| letter == ours).count();
    same_letters >= CHECK_MARK.len() / 2 && check_of(marked) != *check
}

fn check_of(bytes: &[u8]) -> [u8; CHECK_BYTES] {
    let hash = Sha256::digest(bytes);
    std::array::from_fn(|place| hash[place])
}

/// Keep one for the life of your program.
pub struct Records {
    compressor: Compressor,
    /// New records take the last one.
    newest: EncoderDictionary,
    /// Each record says the number of its own.
    every: DictionarySet,
}

impl Records {
    pub fn open(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let (mut newest, mut every) = (None, Vec::new());
        for (_, path) in dictionaries_in(folder)? {
            let bytes = read(&path)?;
            let in_file = |error| format!("{}: {error}", path.display());
            every.push(Dictionary::parse(&bytes).map_err(in_file)?);
            newest = Some(EncoderDictionary::parse(&bytes).map_err(in_file)?);
        }
        let newest = newest.ok_or_else(|| format!("{}: no dictionary here", folder.display()))?;
        let compressor = Compressor::new(EncoderOptions::default());
        Ok(Self { compressor, newest, every: DictionarySet::new(every)? })
    }

    /// A record that `open_record` would refuse is refused here, while you still have it.
    pub fn pack(&mut self, record: &[u8]) -> Result<Vec<u8>, String> {
        if record.len() as u64 > MAX_RECORD_BYTES {
            return Err(format!("a record of {} bytes, {MAX_RECORD_BYTES} at most", record.len()));
        }
        let mut packed = Vec::new();
        self.compressor.compress_with_dictionary_into(record, &self.newest, &mut packed);
        Ok(packed)
    }

    /// Opens a record of any year.
    pub fn open_record(&self, packed: &[u8]) -> Result<Vec<u8>, DecodeError> {
        decompress_with_set(packed, &DecoderLimits::for_output(MAX_RECORD_BYTES), &self.every)
    }
}
