//! The files that are there several times, whatever their names.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::Sha256;

use crate::every_processor::on_every_processor;

/// A film does not fit in memory: it is read by pieces.
const PIECE_BYTES: usize = 1 << 20;

/// Files that hold the same thing, to the last byte.
#[derive(Debug, PartialEq, Eq)]
pub struct Copies {
    /// Of one of them.
    pub size_bytes: u64,
    /// Two or more, in the order of their names.
    pub paths: Vec<PathBuf>,
}

impl Copies {
    /// What the disk gets back if one is kept.
    pub fn wasted_bytes(&self) -> u64 {
        self.size_bytes * (self.paths.len() as u64 - 1)
    }
}

/// The files of `folder`, and of those inside, that are there more than once: those that waste the most come first. `unreadable` is
/// told the files that cannot be read, and the folders: every disk has one that is closed, for its system. Empty files, links and the second names of a
/// file waste nothing, and are left out.
pub fn duplicates_in(
    folder: &Path,
    mut unreadable: impl FnMut(&Path, &io::Error),
) -> io::Result<Vec<Copies>> {
    // Two files of different sizes are not the same: most are never opened.
    let mut paths_by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for (path, size_bytes) in files_of(folder, &mut unreadable)? {
        paths_by_size.entry(size_bytes).or_default().push(path);
    }

    paths_by_size.retain(|_, paths| {
        forget_second_names(paths);
        paths.len() > 1
    });
    let with_size = |(size_bytes, paths): (u64, Vec<PathBuf>)| {
        paths.into_iter().map(move |path| (size_bytes, path))
    };
    let doubtful: Vec<(u64, PathBuf)> = paths_by_size.into_iter().flat_map(with_size).collect();

    let hashes = on_every_processor(&doubtful, |(_, path)| hash_of(path));
    let mut paths_by_content: HashMap<(u64, [u8; 32]), Vec<PathBuf>> = HashMap::new();
    for ((size_bytes, path), hash) in doubtful.into_iter().zip(hashes) {
        match hash {
            Ok(hash) => paths_by_content.entry((size_bytes, hash)).or_default().push(path),
            Err(error) => unreadable(&path, &error),
        }
    }
    let mut found = Vec::new();
    for ((size_bytes, _), mut paths) in paths_by_content {
        if paths.len() > 1 {
            paths.sort();
            found.push(Copies { size_bytes, paths });
        }
    }
    found.sort_by(|one, other| {
        let largest_first = other.wasted_bytes().cmp(&one.wasted_bytes());
        largest_first.then_with(|| one.paths.cmp(&other.paths))
    });
    Ok(found)
}

/// The error is about `folder` itself: without it, there is nothing to look at.
fn files_of(
    folder: &Path,
    unreadable: &mut impl FnMut(&Path, &io::Error),
) -> io::Result<Vec<(PathBuf, u64)>> {
    let named =
        |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", folder.display()));
    let mut files = Vec::new();
    let mut entries = entries_of(folder).map_err(named)?;
    while let Some((path, metadata)) = entries.pop() {
        if metadata.is_dir() {
            match entries_of(&path) {
                Ok(inside) => entries.extend(inside),
                Err(error) => unreadable(&path, &error),
            }
        } else if metadata.is_file() && metadata.len() > 0 {
            files.push((path, metadata.len()));
        }
    }
    Ok(files)
}

/// Of a link, what it is itself, and not what it leads to.
fn entries_of(folder: &Path) -> io::Result<Vec<(PathBuf, Metadata)>> {
    let read = |entry: fs::DirEntry| Ok((entry.path(), entry.metadata()?));
    fs::read_dir(folder)?.map(|entry| entry.and_then(read)).collect()
}

/// Two names that `ln` made have one place on the disk: removing one frees nothing. The first one stands for the file. A file whose place nobody can
/// tell stays: it cannot be read either, and this will be told.
fn forget_second_names(files_of_one_size: &mut Vec<PathBuf>) {
    if files_of_one_size.len() < 2 {
        return;
    }
    files_of_one_size.sort();
    let mut places = HashSet::new();
    files_of_one_size.retain(|path| place_of(path).map_or(true, |place| places.insert(place)));
}

/// The disk of a file, and its number there.
#[cfg(unix)]
fn place_of(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::symlink_metadata(path)?;
    Ok((metadata.dev(), metadata.ino()))
}

/// Windows tells it of a file that is open.
#[cfg(windows)]
fn place_of(path: &Path) -> io::Result<(u64, u64)> {
    let seen = winapi_util::file::information(&File::open(path)?)?;
    Ok((seen.volume_serial_number(), seen.file_index()))
}

fn hash_of(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = file.read(&mut piece)?;
        if read == 0 {
            return Ok(hasher.finalize());
        }
        hasher.update(&piece[..read]);
    }
}
