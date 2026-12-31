//! The headers of the whole chain, in a file that only grows: 80 bytes for each block, from block 1 on.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bitcoin2050_p2p::connection::PeerConnection;
use bitcoin2050_p2p::header_chain::HeaderChain;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::sync_headers;
use bitcoin2050_primitives::BlockHeader;

use crate::held_file;

const HEADER_BYTES: usize = 80;
/// A header starts with its version, then the hash of the block before it.
const VERSION_BYTES: usize = 4;
const HASH_BYTES: usize = 32;
/// After the last header, when another branch won and nobody was told yet: this, then a height in four bytes. It is shorter than a header.
const LOST: &[u8] = b"replaced";
const PATIENCE: Duration = Duration::from_secs(60);

/// What else you ask of the headers above a height, before anything is done with them.
pub type Check = fn(&HeaderChain, u32) -> Result<(), Box<dyn Error>>;

/// The file, and what it holds, checked. Another program that opens it meanwhile is told to wait.
pub struct Headers {
    pub chain: HeaderChain,
    path: PathBuf,
    /// Made when something is kept for the first time: an empty one says that the chain had its first block alone.
    file: Option<File>,
    _held: Held,
    kept_height: u32,
    has_lost_blocks: bool,
    /// How far the chain has passed the check.
    checked_height: u32,
    check: Check,
}

/// A lock, let go as soon as it is dropped, when the file is refused too. Closing is not enough: a program that another thread is starting has a copy of
/// the file for an instant, and whoever came next would find it locked.
struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.unlock().ok();
    }
}

/// What the node has changed in our chain.
#[derive(Debug, PartialEq, Eq)]
pub struct Update {
    /// The blocks above this height are new.
    pub shared_height: u32,
    /// How many blocks of ours lost their place to another branch.
    pub replaced: u32,
}

/// What we say of it.
const LINK: &str = "a link is in the place of this file";

impl Headers {
    pub fn open(path: &Path, network: Network) -> Result<Self, Box<dyn Error>> {
        let path = std::path::absolute(path)?; // the program may change its folder meanwhile
        // The lock is a file beside, empty: Windows lets nobody read a file that is locked.
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        let held = Held(open_ours(&beside(&path, ".lock"), &options)?);
        match held.0.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err("another program is using this file".into());
            }
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
        let mut file = match options.open(&path) {
            Ok(_) if path.is_symlink() => return Err(LINK.into()),
            Ok(file) => Some(file),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let (chain, has_lost_blocks) = read(file.as_mut(), network)?;
        let height = chain.tip_height();
        Ok(Self {
            chain,
            path,
            file,
            _held: held,
            kept_height: height,
            has_lost_blocks,
            checked_height: height,
            check: |_, _| Ok(()),
        })
    }

    /// Every header that comes must pass this too. Those of the file did, or were there before.
    pub fn with_check(mut self, check: Check) -> Self {
        self.check = check;
        self
    }

    /// Asks the node for what follows. When it has a chain with more work, that one takes the place of ours. The new headers are in the
    /// file after `keep_up_to`.
    pub fn sync(&mut self, node: &mut PeerConnection) -> Result<Update, Box<dyn Error>> {
        let known_height = self.chain.tip_height();
        let report = sync_headers(node, &mut self.chain, PATIENCE)?;
        let shared_height = report.reorganized_above.unwrap_or(known_height);
        // A node that hung up in the middle, the last time, has left headers that nobody has checked.
        let checked_height = self.checked_height.min(shared_height);
        if let Err(refusal) = (self.check)(&self.chain, checked_height) {
            // What this node sent is forgotten: another one may be better.
            (self.chain, _) = read(self.file.as_mut(), self.chain.network())?;
            self.checked_height = self.kept_height;
            return Err(refusal);
        }
        self.checked_height = self.chain.tip_height();
        self.note_lost_blocks()?;
        Ok(Update { shared_height, replaced: known_height - shared_height })
    }

    /// What the file has above this height counts no more, and leaves it at the next `keep_up_to`.
    pub fn go_back_to(&mut self, height: u32) {
        self.kept_height = self.kept_height.min(height);
    }

    /// The height of the last header in the file that still counts.
    pub fn kept_height(&self) -> u32 {
        self.kept_height
    }

    /// Whether the file has ever been written. A program that starts for the first time has none.
    pub fn has_a_file(&self) -> bool {
        self.file.is_some()
    }

    /// Whether another branch took the place of blocks that were in the file, above `kept_height`. It is true until the next
    /// `keep_up_to`, even if the program is stopped in between: the file says it too.
    pub fn has_lost_blocks(&self) -> bool {
        self.has_lost_blocks
    }

    /// Adds the headers up to this height to the file, in place of those that lost.
    pub fn keep_up_to(&mut self, height: u32) -> Result<(), Box<dyn Error>> {
        let mut bytes = Vec::new();
        for height in self.kept_height + 1..=height {
            let header = self.chain.header_at(height).ok_or("a header is missing")?;
            bytes.extend_from_slice(&header.encode());
        }
        if let Some(file) = &mut self.file {
            // Whatever piece a stop left behind goes away too.
            file.set_len(place_after(self.kept_height))?;
            file.seek(SeekFrom::Start(place_after(self.kept_height)))?;
            file.write_all(&bytes)?;
            file.sync_all()?;
        } else {
            self.file = Some(new_file(&self.path, &bytes)?);
        }
        self.kept_height = self.kept_height.max(height);
        self.has_lost_blocks = false;
        Ok(())
    }

    /// Compares the end of the file with the chain. When another branch won, the file says so before anybody else is told: a note after
    /// the last header, with the height of the last block that both have.
    fn note_lost_blocks(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(file) = &mut self.file else { return Ok(()) };
        let mut shared_height = self.kept_height;
        while shared_height > 0 {
            let mut kept = [0; HEADER_BYTES];
            file.seek(SeekFrom::Start(place_after(shared_height - 1)))?;
            file.read_exact(&mut kept)?;
            if self.chain.header_at(shared_height).is_some_and(|header| header.encode() == kept) {
                break;
            }
            shared_height -= 1;
        }
        if shared_height < self.kept_height {
            let whole_headers = file.metadata()?.len() / HEADER_BYTES as u64;
            file.seek(SeekFrom::Start(whole_headers * HEADER_BYTES as u64))?;
            file.write_all(&[LOST, &shared_height.to_le_bytes()].concat())?;
            file.sync_all()?;
            (self.kept_height, self.has_lost_blocks) = (shared_height, true);
        }
        Ok(())
    }
}

/// The headers of the file that count, and whether others have lost their place since.
fn read(file: Option<&mut File>, network: Network) -> Result<(HeaderChain, bool), Box<dyn Error>> {
    let (mut bytes, mut chain) = (Vec::new(), HeaderChain::new(network));
    if let Some(file) = file {
        file.seek(SeekFrom::Start(0))?;
        file.read_to_end(&mut bytes)?;
    }
    // A stop in the middle of a write leaves a piece of a header at the end. The node will give it again.
    let (mut whole, piece) = bytes.as_chunks::<HEADER_BYTES>();
    if whole.is_empty() && !piece.is_empty() && !starts_the_chain(piece, &chain) {
        return Err("this is no file of headers".into()); // a short text of yours, given by mistake
    }
    let still_count = still_count(piece).and_then(|count| whole.get(..count));
    // After a power cut, some disks give zeros in the place of what was not written yet.
    whole = still_count.unwrap_or_else(|| without_zeros_at_the_end(whole));
    let is_one_of_ours = whole.first().is_some_and(|first| starts_the_chain(first, &chain));
    let headers = whole.iter().map(|bytes| BlockHeader::decode_exact(bytes));
    chain.append(&headers.collect::<Result<Vec<_>, _>>()?).map_err(|error| {
        if is_one_of_ours {
            let last = whole.len();
            format!("this file is damaged, delete it and the node gives all of it again: {error}. Its last block was {last}")
        } else {
            format!("this is no file of the headers of this network: {error}")
        }
    })?;
    Ok((chain, still_count.is_some()))
}

fn without_zeros_at_the_end(headers: &[[u8; HEADER_BYTES]]) -> &[[u8; HEADER_BYTES]] {
    let written = headers.iter().rposition(|header| *header != [0; HEADER_BYTES]);
    written.map_or(&[], |last| &headers[..=last])
}

/// How many headers of the file still count, when the note at its end says that others have lost their place.
fn still_count(note: &[u8]) -> Option<usize> {
    let height = note.strip_prefix(LOST)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(height)).ok()
}

/// Opens a file of ours, or makes it. Everybody knows its name: somebody may put a link there, and we would write in a file of their choice.
fn open_ours(path: &Path, options: &OpenOptions) -> io::Result<File> {
    match options.clone().create_new(true).open(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if path.is_symlink() {
                return Err(io::Error::other(LINK));
            }
            options.open(path)
        }
        new => new,
    }
}

/// A stop in the middle leaves no file of this name: a part of the chain would pass for all that there was.
fn new_file(path: &Path, bytes: &[u8]) -> Result<File, Box<dyn Error>> {
    let unfinished = beside(path, ".unfinished");
    match fs::remove_file(&unfinished) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let mut file = OpenOptions::new().read(true).write(true).create_new(true).open(&unfinished)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    held_file::rename(&unfinished, path)?;
    // The new name is in the folder: a cut of power right after may take it away. Windows writes it by itself.
    if let Some(folder) = path.parent().filter(|_| cfg!(unix)) {
        File::open(folder)?.sync_all()?;
    }
    Ok(file)
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// The first header of a file follows the first block: after its version, it names that one.
fn starts_the_chain(piece: &[u8], chain: &HeaderChain) -> bool {
    let first = chain.header_at(0).map(BlockHeader::block_hash);
    let named = piece.get(VERSION_BYTES..).unwrap_or_default();
    let named = &named[..named.len().min(HASH_BYTES)];
    !named.is_empty() && first.is_some_and(|first| first.as_hash().as_bytes().starts_with(named))
}

/// The first block is not in the file: everybody knows it.
fn place_after(height: u32) -> u64 {
    u64::from(height) * HEADER_BYTES as u64
}
