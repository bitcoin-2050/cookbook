//! A folder of files in a single one, where each opens without the others.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::thread::available_parallelism;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_zstd::seekable::{DEFAULT_FRAME_CONTENT_BYTES, Reader, Writer};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

/// The pack is made once and opened many times: it may take its time.
const PACK_LEVEL: i32 = 12;
/// Of the SHA-256 of a file: enough to know, when it comes out, that it is the one that went in.
const FINGERPRINT_BYTES: usize = 8;
const NOT_A_PACK: &str = "this is not a pack of files, or it was damaged";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// From the folder, with `/` on every system: `10/511/340.png`.
    pub name: String,
    pub bytes: u64,
    pub fingerprint: String,
}

/// What went in a pack, and what could not: a pack has files alone, and nothing says that an empty folder was there.
#[derive(Debug, Default)]
pub struct Made {
    pub entries: Vec<Entry>,
    pub empty_folders: Vec<String>,
}

/// First the list, one line a file, then a line with the fingerprint of the list. After it, each file in parts of its own.
pub fn make(folder: &Path, pack: impl Write) -> io::Result<Made> {
    let mut made = Made::default();
    add_entries_of(folder, "", &mut made)?;
    made.entries.sort_by(|one, other| one.name.cmp(&other.name));
    made.empty_folders.sort();
    let entries = &made.entries;

    let level = CompressionLevel::new(PACK_LEVEL).map_err(io::Error::other)?;
    let mut parameters = CompressionParameters::new(level);
    let threads = CompressionParameter::Threads(available_parallelism().ok());
    parameters.set(threads).map_err(io::Error::other)?;
    let mut writer = Writer::with_parameters(pack, &parameters, DEFAULT_FRAME_CONTENT_BYTES)
        .map_err(io::Error::other)?;
    let line_of = |Entry { name, bytes, fingerprint }: &Entry| {
        format!("{bytes} {fingerprint} {name}\n") // the name last: it may have spaces
    };
    let list: String = entries.iter().map(line_of).collect();
    writeln!(writer, "{list}{}", fingerprint_of(Sha256::digest(list.as_bytes())))?;
    for entry in entries {
        writer.end_frame()?; // so that this file opens without the one before
        let file = File::open(folder.join(&entry.name)).map_err(|error| in_file(entry, &error))?;
        // One byte more than announced is enough to know that it grew.
        if !entry.is(&copy(file.take(entry.bytes + 1), &mut writer)?) {
            return Err(in_file(entry, &io::Error::other("it changed while it was packed")));
        }
    }
    writer.finish()?.flush()?;
    Ok(made)
}

impl Entry {
    fn is(&self, (bytes, fingerprint): &(u64, String)) -> bool {
        self.bytes == *bytes && self.fingerprint == *fingerprint
    }
}

/// Gives the size and the fingerprint of what went by.
fn copy(mut source: impl Read, destination: impl Write) -> io::Result<(u64, String)> {
    let mut hashed = Hashed { destination, hash: Sha256::new() };
    let bytes = io::copy(&mut source, &mut hashed)?;
    Ok((bytes, fingerprint_of(hashed.hash.finalize())))
}

struct Hashed<Destination> {
    destination: Destination,
    hash: Sha256,
}

impl<Destination: Write> Write for Hashed<Destination> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.destination.write(bytes)?;
        self.hash.update(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.destination.flush()
    }
}

fn fingerprint_of(hash: [u8; 32]) -> String {
    hex::encode(&hash[..FINGERPRINT_BYTES])
}

fn in_file(entry: &Entry, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", entry.name))
}

/// Goes in the folders too. What cannot go in a pack is told, and not left out in silence.
fn add_entries_of(folder: &Path, start: &str, made: &mut Made) -> io::Result<()> {
    let in_folder =
        |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", folder.display()));
    let mut is_empty = true;
    for file in fs::read_dir(folder).map_err(in_folder)? {
        let file = file.map_err(in_folder)?;
        is_empty = false;
        let path = file.path();
        let refused = |why: &str| io::Error::other(format!("{}: {why}", path.display()));
        let name = file.file_name().into_string().map_err(|_| refused("this name is not text"))?;
        if name.contains(['\n', '\r']) {
            return Err(refused("this name takes two lines"));
        }
        let name = format!("{start}{name}");
        // A link to a file counts as this file. One to a folder could lead back here, for ever.
        let is_link = file.file_type()?.is_symlink();
        let metadata = fs::metadata(&path).map_err(|error| refused(&error.to_string()))?;
        if metadata.is_file() {
            let read = File::open(&path).and_then(|file| copy(file, io::sink()));
            let (bytes, fingerprint) = read.map_err(|error| refused(&error.to_string()))?;
            made.entries.push(Entry { name, bytes, fingerprint });
        } else if metadata.is_dir() && !is_link {
            add_entries_of(&path, &format!("{name}/"), made)?;
        } else {
            return Err(refused("this is neither a file nor a folder"));
        }
    }
    if is_empty {
        made.empty_folders.push(start.trim_end_matches('/').to_owned());
    }
    Ok(())
}

/// Open it once, and keep it for as long as your program needs its files.
pub struct Pack<File> {
    reader: Reader<File>,
    /// In the order of the names.
    pub entries: Vec<Entry>,
    /// Of each name: which entry it is, and where its content starts.
    places: HashMap<String, (usize, u64)>,
}

impl<File: Read + Seek> Pack<File> {
    /// Reads the list alone.
    pub fn open(file: File) -> io::Result<Self> {
        let not_a_pack = || io::Error::other(NOT_A_PACK);
        let mut reader = Reader::new(file)?;
        let (mut entries, mut list_bytes, mut hash) = (Vec::new(), 0, Sha256::new());
        for line in BufReader::new(&mut reader).lines() {
            let line = line.map_err(|_| not_a_pack())?;
            list_bytes += line.len() as u64 + 1;
            let Some((bytes, rest)) = line.split_once(' ') else {
                // The last line of the list has one word.
                if line != fingerprint_of(hash.finalize()) {
                    return Err(not_a_pack());
                }
                let places = places_of(&entries, list_bytes).ok_or_else(not_a_pack)?;
                return Ok(Self { reader, entries, places });
            };
            hash.update(format!("{line}\n").as_bytes());
            let (fingerprint, name) = rest.split_once(' ').ok_or_else(not_a_pack)?;
            let bytes = bytes.parse().map_err(|_| not_a_pack())?;
            entries.push(Entry { name: name.into(), bytes, fingerprint: fingerprint.into() });
        }
        Err(not_a_pack())
    }

    /// Opens the parts of this file, and no other. After an error, what was written is worth nothing.
    pub fn take(&mut self, name: &str, destination: impl Write) -> io::Result<()> {
        let refused = |why: &str| io::Error::other(format!("{name}: {why}"));
        let place = self.places.get(name).ok_or_else(|| refused("no such file in this pack"))?;
        let (entry, start) = (&self.entries[place.0], place.1);
        self.reader.seek(SeekFrom::Start(start))?;
        let taken = copy(self.reader.by_ref().take(entry.bytes), destination)?;
        // Each part has its checksum, and still this may be another part than the one we want.
        if entry.is(&taken) { Ok(()) } else { Err(refused("this pack was damaged")) }
    }
}

fn places_of(entries: &[Entry], list_bytes: u64) -> Option<HashMap<String, (usize, u64)>> {
    let (mut places, mut start) = (HashMap::new(), list_bytes);
    for (index, entry) in entries.iter().enumerate() {
        places.insert(entry.name.clone(), (index, start));
        start = start.checked_add(entry.bytes)?;
    }
    Some(places)
}
