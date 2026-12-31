//! Keeps a snapshot that comes from somebody else, if it is true. It is checked while it comes, and nothing stays of one that is not.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::{self, BufWriter, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_snapshot::{Network, SnapshotReader, verify_snapshot};

use crate::new_file::{Held, NewFile, hold, remove_abandoned};
use crate::trusted::{NodeAnswer, anchor_for, explained, read_start};

/// Twice the snapshot of the main network: whoever sends more is not sending a snapshot.
const MOST_BYTES: u64 = 20_000_000_000;
/// Held while a file arrives, until it has its name. It is empty, and stays in the folder.
pub const LOCK: &str = "arriving.lock";

#[derive(Debug, PartialEq, Eq)]
pub struct Kept {
    pub path: PathBuf,
    pub network: Network,
    pub coin_count: u64,
}

/// Reads the file from anywhere, and writes it in `folder` as `utxo-<block>.dat`. It has this name once every coin is known to be true,
/// and never before.
pub fn receive(
    mut source: impl Read,
    answer: Option<&NodeAnswer>,
    folder: &Path,
) -> Result<Kept, Box<dyn Error>> {
    let start = read_start(&mut source)?;
    let metadata = *SnapshotReader::open(start.as_slice())?.metadata();
    let anchor = anchor_for(&metadata, answer)?;

    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let _alone = alone_in(folder)?;
    let path = folder.join(format!("utxo-{}.dat", anchor.base_height()));
    if path.exists() {
        return Err(format!("{}: it is here already", path.display()).into());
    }
    remove_abandoned(folder)?; // what a cut of power left may weigh 9 GB
    // Nobody else writes in this one, and it goes away if we leave before its end.
    let mut file = NewFile::create(&path)?;
    let whole = start.as_slice().chain(source).take(MOST_BYTES);
    let mut copying = Copying { source: whole, copy: BufWriter::new(&mut file) };
    verify_snapshot(&mut copying, &anchor).map_err(|refusal| explained(&refusal))?;
    copying.copy.flush()?;
    drop(copying);
    file.keep()?;
    Ok(Kept { path, network: metadata.network, coin_count: metadata.coin_count })
}

/// One file at a time: a hundred that arrive together would fill the disk.
fn alone_in(folder: &Path) -> Result<Held, String> {
    hold(&folder.join(LOCK)).map_err(|error| match error.kind() {
        ErrorKind::WouldBlock => "another one is arriving: try again later".to_owned(),
        _ => error.to_string(),
    })
}

/// Gives the bytes to the check, and writes them on their way.
struct Copying<Source, Copy> {
    source: Source,
    copy: Copy,
}

impl<Source: Read, Copy: Write> Read for Copying<Source, Copy> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.source.read(buffer)?;
        self.copy.write_all(buffer.get(..count).unwrap_or_default())?;
        Ok(count)
    }
}
