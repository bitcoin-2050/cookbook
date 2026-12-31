//! A `.tar.zst` made, listed and opened inside your program, on every system, without the `tar` program.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::Display;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::thread::available_parallelism;

use bitcoin2050_zstd::stream::{read::Decoder, refusal_of, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};
use tar::{Archive, Builder, Header};

use crate::new_file::{self, NewFile, NewFolder, is_inside};

/// The archive has its name once it is whole.
pub fn create(folder: &Path, archive: &Path) -> Result<(), String> {
    let folder = folder.canonicalize().map_err(|error| named(folder, &error))?;
    if is_inside(archive, &folder).map_err(|error| error.to_string())? {
        return Err(named(archive, &"the archive would hold itself: put it outside of the folder"));
    }
    let new = NewFile::create(archive).map_err(|error| error.to_string())?;
    let new = write_archive(&folder, new).map_err(|error| explained(archive, &error))?;
    new.keep().map_err(|error| error.to_string())
}

fn write_archive(folder: &Path, file: NewFile) -> io::Result<NewFile> {
    let name = folder.file_name().ok_or_else(|| io::Error::other("this folder has no name"))?;
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    let threads = CompressionParameter::Threads(available_parallelism().ok());
    parameters.set(threads).map_err(io::Error::other)?;

    let mut builder = Builder::new(Encoder::with_parameters(BufWriter::new(file), &parameters));
    builder.follow_symlinks(false); // a link stays a link
    append_folder(&mut builder, Path::new(name), folder)?;
    let file = builder.into_inner()?.finish()?; // `tar` ends the archive, then zstd ends its own
    Ok(file.into_inner()?)
}

/// `Builder::append_dir_all` writes the size of a file, then all that it finds in it: a log that grows meanwhile makes an archive that nobody opens.
fn append_folder(builder: &mut Builder<impl Write>, name: &Path, folder: &Path) -> io::Result<()> {
    builder.append_dir(name, folder)?;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let (name, path, kind) = (name.join(entry.file_name()), entry.path(), entry.file_type()?);
        if kind.is_dir() {
            append_folder(builder, &name, &path)?;
            continue;
        }
        let appended = if kind.is_file() {
            append_file(builder, &name, &path)
        } else {
            builder.append_path_with_name(&path, &name) // a link, a pipe
        };
        appended.map_err(|error| new_file::named(&path, &error))?;
    }
    Ok(())
}

fn append_file(builder: &mut Builder<impl Write>, name: &Path, path: &Path) -> io::Result<()> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    let mut header = Header::new_gnu();
    header.set_metadata(&metadata);
    builder.append_data(&mut header, name, AsAnnounced { file, left_bytes: metadata.len() })
}

/// As many bytes of a file as the archive says before it: what was written behind since then is for the next archive.
struct AsAnnounced {
    file: File,
    left_bytes: u64,
}

impl Read for AsAnnounced {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = Read::by_ref(&mut self.file).take(self.left_bytes).read(buffer)?;
        self.left_bytes -= read as u64;
        if read == 0 && self.left_bytes > 0 && !buffer.is_empty() {
            return Err(io::Error::other("it became shorter while it was packed"));
        }
        Ok(read)
    }
}

fn open(archive: &Path) -> Result<Archive<impl Read>, String> {
    let file = File::open(archive).map_err(|error| named(archive, &error))?;
    Ok(Archive::new(Decoder::new(file)))
}

/// The size and the name of each file and folder.
pub fn list(archive: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
    let mut opened = open(archive)?;
    let entries = opened.entries().and_then(|entries| {
        entries
            .map(|entry| entry.and_then(|entry| Ok((entry.size(), entry.path()?.into()))))
            .collect()
    });
    let entries = entries.map_err(|error| explained(archive, &error))?;
    read_to_the_end(opened).map_err(|error| explained(archive, &error))?;
    Ok(entries)
}

/// What came out of an archive.
#[derive(Debug, Default)]
pub struct Extracted {
    pub count: u64,
    /// Pipes and devices: they have no content to give, and only the administrator makes a device.
    pub left_out: Vec<PathBuf>,
}

/// Takes out what is at `name`, or under it. The folder has its name once the whole archive was found good.
pub fn extract(archive: &Path, folder: &Path, name: &Path) -> Result<Extracted, String> {
    let opened = open(archive)?;
    let new = NewFolder::create(folder).map_err(|error| error.to_string())?;
    let extracted =
        take_out(opened, new.path(), name).map_err(|error| explained(archive, &error))?;
    new.keep().map_err(|error| error.to_string())?;
    Ok(extracted)
}

fn take_out(mut archive: Archive<impl Read>, folder: &Path, name: &Path) -> io::Result<Extracted> {
    let mut extracted = Extracted::default();
    let mut folders = Vec::new();
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.path()?.starts_with(name) {
            continue;
        }
        let path = entry.path()?.into_owned();
        let kind = entry.header().entry_type();
        if kind.is_fifo() || kind.is_character_special() || kind.is_block_special() {
            extracted.left_out.push(path); // `tar` would write an empty file
            continue;
        }
        extracted.count += 1;
        if kind.is_dir() {
            folders.push(entry);
            continue;
        }
        if let Some(other) = entry.link_name()?.filter(|_| kind.is_hard_link()) {
            second_name_can_be(&path, &other, folder, name)?;
        }
        stay_inside(entry.unpack_in(folder).map_err(|error| in_entry(&path, error))?)?;
    }
    // The folders last, the deepest first: the rights of one may forbid to write in it.
    folders.sort_by(|one, other| other.path_bytes().cmp(&one.path_bytes()));
    for mut entry in folders {
        stay_inside(entry.unpack_in(folder)?)?;
    }
    read_to_the_end(archive)?;
    if extracted.count > 0 || !extracted.left_out.is_empty() {
        return Ok(extracted);
    }
    if name == Path::new("") {
        return Err(io::Error::other("this archive is empty"));
    }
    Err(io::Error::other(format!("{}: nothing has this name in it", name.display())))
}

/// `tar` writes a file that has two names once, under the first one.
fn second_name_can_be(link: &Path, other: &Path, folder: &Path, name: &Path) -> io::Result<()> {
    let climbs =
        !other.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    let advice = if climbs {
        "it is outside of the folder"
    } else if !other.starts_with(name) {
        "take the folder that holds both, or everything"
    } else if folder.join(other).symlink_metadata().is_err() {
        "and it is not in the archive before it"
    } else {
        return Ok(());
    };
    let (link, other) = (link.display(), other.display());
    Err(io::Error::other(format!("{link} is a second name of {other}: {advice}")))
}

/// `tar` names the file in the folder that has no name yet, and that nobody knows. Its reason is under these words.
fn in_entry(path: &Path, error: io::Error) -> io::Error {
    if refusal_of(&error).is_some() {
        return error; // the archive is damaged, whatever the file
    }
    let mut reason: &dyn Error = &error;
    while let Some(deeper) = reason.source() {
        reason = deeper;
    }
    io::Error::new(error.kind(), named(path, &reason))
}

/// `tar` stops at its own end, just before the checksum of zstd: without this, a damaged file passes in silence.
fn read_to_the_end(archive: Archive<impl Read>) -> io::Result<()> {
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    Ok(())
}

/// A name such as `../../.profile` leaves the folder, and `tar` says so instead of writing it.
fn stay_inside(is_written: bool) -> io::Result<()> {
    if is_written { Ok(()) } else { Err(io::Error::other("a file would go outside of the folder")) }
}

/// `refusal_of` finds what zstd refused under the words that `tar` puts around it.
fn explained(path: &Path, error: &io::Error) -> String {
    match refusal_of(error) {
        Some(refusal) => {
            named(path, &format!("this archive is damaged, or is something else ({refusal})"))
        }
        None => named(path, error),
    }
}

fn named(path: &Path, reason: &dyn Display) -> String {
    let (name, reason) = (format!("{}: ", path.display()), reason.to_string());
    if reason.starts_with(&name) { reason } else { name + &reason }
}
