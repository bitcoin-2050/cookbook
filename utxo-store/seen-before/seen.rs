//! Lets each event through the first time, and drops it when it comes again, today or any other day.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;
use std::error::Error;
use std::fs::{self, File, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::ops::DerefMut;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::secret::Secret;
use crate::things::{Key, NotDone, NotOpened, Thing, Things, key_of};

/// What the folder keeps, as it is written there.
pub const KEPT: &str = "events already seen";
/// Lines are looked up together, up to this much text at a time.
const BATCH_BYTES: usize = 1 << 20;

/// Excel, and some editors under Windows, write it in front of a file, and nobody sees it: the first event would never be one that was seen.
const FILE_MARK: &[u8] = "\u{feff}".as_bytes();

/// The same event, given twice at once: how long the second one waits before it looks again whether the first has ended.
const BETWEEN_TWO_LOOKS: Duration = Duration::from_millis(50);

/// Two events without a number would be the same one, and the second would be dropped.
const NO_NUMBER: &str = "this event has no number: nothing was done";

/// In a folder that has a secret, what tells whether it is the right one. No event has this key: theirs have a 0 in the place of the 1.
const MARK: Key = Key { txid: [0; 32], output_index: 1 };

/// Every event seen, by its fingerprint: the events themselves are not kept.
pub struct Seen {
    pub things: Things,
    secret: Option<Secret>,
}

/// What `pass_new_lines` does with the lines that it lets through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    Remember,
    /// They come out again next time.
    OnlyLook,
}

impl Seen {
    /// The fingerprint is a SHA-256. It hides a text, and not a number: whoever copies the folder tries them all.
    pub fn open_or_make(folder: &Path) -> Result<Self, NotOpened> {
        let things = Things::open_or_make(folder, KEPT)?;
        if has_a_secret(&things)? {
            return Err(refused("this folder was made with a secret: give the file of it"));
        }
        Ok(Self { things, secret: None })
    }

    /// The fingerprint needs the secret of this file, made with the folder the first time: the folder alone tells nothing. Keep the file elsewhere.
    pub fn open_or_make_with_secret(folder: &Path, file: &Path) -> Result<Self, NotOpened> {
        let mut things = Things::open_or_make(folder, KEPT)?;
        let secret = if things.last_step() == 0 {
            let secret = Secret::make_or_read(file).map_err(NotOpened::Failed)?;
            let mark = Thing { number: 0, text: secret.mark() };
            things.change(&[], vec![(MARK, mark)]).map_err(|error| refused(error.to_string()))?;
            secret
        } else if has_a_secret(&things)? {
            Secret::read(file).map_err(NotOpened::Failed)?
        } else {
            return Err(refused("this folder was begun without a secret: give a new one"));
        };
        if mark_in(&things)? != Some(secret.mark()) {
            return Err(refused(format!("{} has the secret of another folder", file.display())));
        }
        Ok(Self { things, secret: Some(secret) })
    }

    fn key_of(&self, event: &[u8]) -> Key {
        self.secret.as_ref().map_or_else(|| key_of(event), |secret| secret.key_of(event))
    }

    /// Acts on an event if it is the first time. If the power goes off just after the act, it is done once more, and never forgotten.
    pub fn once<Failure: From<NotDone>>(
        &mut self,
        event: &[u8],
        act: impl FnOnce() -> Result<(), Failure>,
    ) -> Result<bool, Failure> {
        let key = self.key_to_act_on(event)?;
        if self.things.get(&key)?.is_some() {
            return Ok(false);
        }
        act()?;
        self.things.change(&[], vec![(key, Thing::default())])?;
        Ok(true)
    }

    fn key_to_act_on(&self, event: &[u8]) -> Result<Key, NotDone> {
        if event.trim_ascii().is_empty() {
            return Err(NotDone::Failed(NO_NUMBER.to_owned()));
        }
        Ok(self.key_of(event))
    }

    /// The same for all the lines of a file, or of another program. Gives the number of new ones.
    pub fn pass_new_lines(
        &mut self,
        input: impl Read,
        output: &mut impl Write,
        memory: Memory,
    ) -> Result<usize, Box<dyn Error>> {
        let mut input = BufReader::with_capacity(BATCH_BYTES, input);
        let (mut batch, mut batch_bytes) = (Vec::new(), 0);
        let mut is_first = true;
        let mut new_keys = HashSet::new();
        let mut new_count = 0;
        loop {
            let mut line = Vec::new();
            let read_bytes = input.read_until(b'\n', &mut line)?;
            let is_end = read_bytes == 0;
            if !is_end {
                batch_bytes += read_bytes;
                let line = line.strip_suffix(b"\n").unwrap_or(&line);
                let line = line.strip_prefix(FILE_MARK).filter(|_| is_first).unwrap_or(line);
                batch.push(line.to_vec());
                is_first = false;
            }
            // An empty buffer: nothing more is ready, and a line that comes alone goes out at once.
            if is_end || batch_bytes >= BATCH_BYTES || input.buffer().is_empty() {
                let new_lines = self.new_of(&batch, &mut new_keys)?;
                let came_out = new_lines.len();
                new_count += came_out;
                // Out first, remembered next: after a power cut a line may come out again, and none is lost.
                let written = write_lines(&new_lines, output);
                if memory == Memory::Remember {
                    let lines = if came_out == 1 { "line" } else { "lines" };
                    let remembered = match written {
                        Ok(()) => self.remember(&mut new_keys).map_err(|error| error.to_string()),
                        // Whoever reads us is gone, or their disk is full: nobody knows which of them they have.
                        Err(error) => Err(error.to_string()),
                    };
                    remembered.map_err(|error| format!(
                        "the last {came_out} {lines} that came out may not be remembered, and would then come out again: {error}"
                    ))?;
                } else {
                    written?;
                }
                batch.clear();
                batch_bytes = 0;
            }
            if is_end {
                return Ok(new_count);
            }
        }
    }

    fn new_of<'batch>(
        &self,
        batch: &'batch [Vec<u8>],
        new_keys: &mut HashSet<Key>,
    ) -> Result<Vec<&'batch [u8]>, NotDone> {
        let keys: Vec<Key> = batch.iter().map(|line| self.key_of(event_of(line))).collect();
        let known = self.things.get_all(&keys)?;
        let mut new_lines = Vec::new();
        for ((line, key), known) in batch.iter().zip(&keys).zip(known) {
            // `insert` says no to a line that came a moment ago.
            if known.is_none() && new_keys.insert(*key) {
                new_lines.push(line.as_slice());
            }
        }
        Ok(new_lines)
    }

    fn remember(&mut self, new_keys: &mut HashSet<Key>) -> Result<(), NotDone> {
        if !new_keys.is_empty() {
            let events = new_keys.drain().map(|key| (key, Thing::default())).collect();
            self.things.change(&[], events)?;
        }
        Ok(())
    }
}

fn write_lines(lines: &[&[u8]], output: &mut impl Write) -> io::Result<()> {
    for line in lines {
        output.write_all(line)?;
        output.write_all(b"\n")?;
    }
    output.flush()
}

/// The same as [`Seen::once`], for an act that lasts. The folder is free meanwhile, and the other events go on: `seen` gives it for an instant,
/// each time that it is needed. The same event waits until the first one has ended. `turns` is a folder beside, for the files that make it wait.
pub fn once_in_turn<Folder, Failure>(
    turns: &Path,
    seen: impl Fn() -> Result<Folder, Failure>,
    event: &[u8],
    act: impl FnOnce() -> Result<(), Failure>,
) -> Result<bool, Failure>
where
    Folder: DerefMut<Target = Seen>,
    Failure: From<NotDone>,
{
    let key = seen()?.key_to_act_on(event)?;
    let _turn = Turn::wait_for(turns, &key)
        .map_err(|error| NotDone::Failed(format!("{}: {error}", turns.display())))?;
    if seen()?.things.get(&key)?.is_some() {
        return Ok(false);
    }
    act()?;
    match seen()?.things.change(&[], vec![(key, Thing::default())]) {
        // As a line of a file, meanwhile.
        Ok(_) | Err(NotDone::AlreadyThere(_)) => Ok(true),
        Err(error) => Err(error.into()),
    }
}

/// One event that is acted on: a file with its fingerprint, locked meanwhile, and gone at the end.
struct Turn {
    turns: PathBuf,
    path: PathBuf,
    file: Option<File>,
}

impl Turn {
    /// Waits until nobody acts on this event. The files are made, locked and removed behind a gate, so that nobody waits for one that is gone.
    fn wait_for(turns: &Path, key: &Key) -> io::Result<Self> {
        fs::create_dir_all(turns)?;
        let name: String = key.txid.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = turns.join(name);
        loop {
            let gate = gate_of(turns)?;
            let file = open_or_make(&path)?;
            match file.try_lock() {
                Ok(()) => return Ok(Self { turns: turns.to_path_buf(), path, file: Some(file) }),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(error)) => return Err(error),
            }
            drop((file, gate));
            thread::sleep(BETWEEN_TWO_LOOKS);
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        // Without the gate the file stays, empty: the next one for this event takes it, and nothing else is lost.
        if let Ok(_gate) = gate_of(&self.turns) {
            self.file = None;
            fs::remove_file(&self.path).ok();
        }
    }
}

/// One at a time, for an instant.
fn gate_of(turns: &Path) -> io::Result<File> {
    let gate = open_or_make(&turns.join("gate"))?;
    gate.lock()?;
    Ok(gate)
}

fn open_or_make(file: &Path) -> io::Result<File> {
    File::options().write(true).create(true).truncate(false).open(file)
}

/// How many events a folder knows. The mark of its secret is none.
pub fn count_in(things: &Things) -> Result<usize, NotOpened> {
    Ok(things.count() - usize::from(has_a_secret(things)?))
}

fn has_a_secret(things: &Things) -> Result<bool, NotOpened> {
    Ok(mark_in(things)?.is_some())
}

fn mark_in(things: &Things) -> Result<Option<Vec<u8>>, NotOpened> {
    let mark = things.get(&MARK).map_err(|error| refused(error.to_string()))?;
    Ok(mark.map(|mark| mark.text))
}

fn refused(reason: impl Into<String>) -> NotOpened {
    NotOpened::Failed(reason.into())
}

/// What makes an event the same as another: here, the whole line, but for the spaces at its end, that Windows has there. If yours have a number,
/// and a date that changes when they are sent again, give the number alone.
fn event_of(line: &[u8]) -> &[u8] {
    line.trim_ascii_end()
}
