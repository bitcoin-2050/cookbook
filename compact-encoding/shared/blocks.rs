//! A file made of blocks, to which more are added for years. A power cut costs the block that was being written, a damage costs the block
//! where it is, and both are told.

#![allow(dead_code, reason = "each recipe takes what it needs")]

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Before each block: its length, then the same with every bit turned over. A damaged length is seen at once, and never believed.
const HEADER_BYTES: u64 = 8;

/// Where the blocks are in the file, each with its header, and what cannot be one.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub blocks: Vec<Range<u64>>,
    pub holes: Vec<Range<u64>>,
}

/// Gives the bytes written, the header included.
pub fn write_block(file: &mut impl Write, content: &[u8]) -> io::Result<u64> {
    let length = u32::try_from(content.len()).map_err(io::Error::other)?;
    // In one write: another program never sees the half of it.
    file.write_all(&[&length.to_le_bytes()[..], &(!length).to_le_bytes(), content].concat())?;
    Ok(HEADER_BYTES + u64::from(length))
}

pub fn read_block(file: &mut File, block: &Range<u64>) -> io::Result<Vec<u8>> {
    bytes_at(file, block.start + HEADER_BYTES..block.end)
}

/// The blocks of a file that starts with `mark`, or `None` when it is another file. A damaged mark costs nothing but itself: a block that
/// `is_whole` recognises says as well what the file is.
pub fn parts_after(
    mark: &[u8],
    file: &mut File,
    is_whole: impl Fn(&[u8]) -> bool,
) -> io::Result<Option<Parts>> {
    let start = mark.len() as u64;
    if bytes_at(file, 0..start)? == mark {
        return parts_of(file, start, is_whole).map(Some);
    }
    let size = file.metadata()?.len();
    let first = next_whole_block(file, 0, size, &is_whole)?;
    if first == size {
        return Ok(None);
    }
    let mut parts = parts_of(file, first, is_whole)?;
    parts.holes.insert(0, 0..first);
    Ok(Some(parts))
}

/// Goes from length to length, without reading the blocks. After a length that is damaged, it looks for the next block that `is_whole`
/// recognises: by the checksum of zstd, for example.
fn parts_of(file: &mut File, start: u64, is_whole: impl Fn(&[u8]) -> bool) -> io::Result<Parts> {
    let size = file.metadata()?.len();
    let mut parts = Parts::default();
    let mut position = start;
    while position < size {
        if let Some(end) = end_of_block(file, position, size)? {
            parts.blocks.push(position..end);
            position = end;
        } else {
            let next = next_whole_block(file, position + 1, size, &is_whole)?;
            parts.holes.push(position..next);
            position = next;
        }
    }
    Ok(parts)
}

/// Where the block that starts there ends, or `None` when there is no such block.
fn end_of_block(file: &mut File, start: u64, size: u64) -> io::Result<Option<u64>> {
    let length = length_in(&bytes_at(file, start..start + HEADER_BYTES)?);
    let end = length.map(|length| start + HEADER_BYTES + u64::from(length));
    Ok(end.filter(|end| *end <= size))
}

fn length_in(header: &[u8]) -> Option<u32> {
    let (length, turned_over) = header.split_first_chunk()?;
    let length = u32::from_le_bytes(*length);
    (turned_over == (!length).to_le_bytes()).then_some(length)
}

/// Tries every byte from `start` on, and gives the end of the file when there is none.
fn next_whole_block(
    file: &mut File,
    start: u64,
    size: u64,
    is_whole: impl Fn(&[u8]) -> bool,
) -> io::Result<u64> {
    let mut candidates = Vec::new();
    let mut window = [0; HEADER_BYTES as usize];
    file.seek(SeekFrom::Start(start))?;
    for (read_bytes, byte) in (1..).zip(BufReader::new(&mut *file).bytes()) {
        window.rotate_left(1);
        window[window.len() - 1] = byte?;
        if read_bytes >= HEADER_BYTES && length_in(&window).is_some() {
            candidates.push(start + read_bytes - HEADER_BYTES);
        }
    }
    for candidate in candidates {
        let Some(end) = end_of_block(file, candidate, size)? else {
            continue;
        };
        // Eight bytes may look like a header by chance. What follows does not look like a block by chance.
        if is_whole(&read_block(file, &(candidate..end))?) {
            return Ok(candidate);
        }
    }
    Ok(size)
}

/// Fewer when the file ends before.
pub fn bytes_at(file: &mut File, place: Range<u64>) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(place.start))?;
    file.take(place.end - place.start).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Moves the end of the file, that a power cut left there, to another file that was not there: `2026.readings.cut-1` when `word` is `cut`.
pub fn put_aside(
    file: &mut File,
    cut: &Range<u64>,
    path: &Path,
    word: &str,
) -> io::Result<PathBuf> {
    let bytes = bytes_at(file, cut.clone())?;
    for number in 1_u32.. {
        let aside = PathBuf::from(format!("{}.{word}-{number}", path.display()));
        let mut copy = match File::create_new(&aside) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            copy => copy?,
        };
        copy.write_all(&bytes)?;
        copy.sync_all()?; // before these bytes leave the place where they are
        sync_folder_of(&aside)?;
        file.set_len(cut.start)?;
        return Ok(aside);
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// The name of a new file is in its folder: without this, a power cut right after may take the file away. Windows does it by itself.
pub fn sync_folder_of(path: &Path) -> io::Result<()> {
    if !cfg!(unix) {
        return Ok(());
    }
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    match File::open(folder.unwrap_or(Path::new("."))) {
        // A folder where we may write and not look: nobody lets us do more.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => Ok(()),
        folder => folder?.sync_all(),
    }
}
