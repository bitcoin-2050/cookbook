//! A large file that one program keeps in memory, line by line, and that the others ask.
//!
//! It has both sides: `Table` for the program that keeps the file, and `find` for those that ask.

#![allow(dead_code, reason = "most programs take one side")]

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bitcoin2050_ipc::rpc::ExceptionInfo;
use bitcoin2050_ipc::rpc::client::ClientError;
use bitcoin2050_ipc::rpc::server::{Capability, IncomingCall};
use bitcoin2050_ipc::schema::{Execution, InterfaceId, Method};
use bitcoin2050_ipc::wire::{PointerField, StructSize};

use crate::socket::Caller;

/// Any numbers will do, as long as both sides have the same ones.
const TABLE: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0004);
const FOUND: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0005);
/// To the table: which lines start with this text? It answers with an object, that has them.
const FIND: Method =
    Method { interface: TABLE, ordinal: 0, name: "find", execution: Execution::OnEventLoop };
/// To this object: the next lines, or nothing once there are none.
const NEXT: Method =
    Method { interface: FOUND, ordinal: 0, name: "next", execution: Execution::OnEventLoop };

/// Every message here has no number, and one thing: the text, the object, or lines. A file may hold any bytes, and lines come as they are.
const MESSAGE: StructSize = StructSize::new(0, 1);
const TEXT: PointerField = PointerField::new(0);
const OBJECT: PointerField = PointerField::new(0);
const LINES: PointerField = PointerField::new(0);

/// An answer goes in pieces: a message has 64 MiB at most, and nobody waits long for the first lines.
const PIECE_BYTES: usize = 1 << 20;
/// What is compared at a time when the file is looked at again.
const COMPARED_BYTES: usize = 1 << 20;

const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);
/// A file that was written since less than this may not be whole yet.
const TIME_TO_WRITE: Duration = Duration::from_secs(1);
/// A log is written without an end: it is read again so often.
const TIME_BETWEEN_READS_OF_A_LOG: Duration = Duration::from_secs(10);
/// Some programs take a file away before they write the next one. After this, it is no longer that.
const TIME_TO_COME_BACK: Duration = Duration::from_secs(10);

/// Where a line starts and ends in the text of its part.
type Place = (usize, usize);

/// A piece of the file, from the start of a line to the end of another.
struct Part {
    text: Vec<u8>,
    /// Its lines, in the order of their letters.
    places: Vec<Place>,
}

impl Part {
    fn new(text: Vec<u8>) -> Arc<Self> {
        let mut places = Vec::new();
        let mut start = 0;
        for line in text.split_inclusive(|byte| *byte == b'\n') {
            let content = line.strip_suffix(b"\n").unwrap_or(line);
            let content = content.strip_suffix(b"\r").unwrap_or(content);
            places.push((start, start + content.len()));
            start += line.len();
        }
        places.sort_unstable_by_key(|(start, end)| &text[*start..*end]);
        Arc::new(Self { text, places })
    }

    fn line(&self, (start, end): Place) -> &[u8] {
        &self.text[start..end]
    }

    /// The lines that start so, in the order of the file. In a sorted list they are side by side: cutting it in two, again and again, finds
    /// the first one, then the last.
    fn find(&self, start: &[u8]) -> Vec<Place> {
        let first = self.places.partition_point(|place| self.line(*place) < start);
        let from_there = &self.places[first..];
        let count = from_there.partition_point(|place| self.line(*place).starts_with(start));
        let mut found = from_there[..count].to_vec();
        found.sort_unstable();
        found
    }
}

/// The file as it was at one moment. When it is read again, the parts that are still the same are kept, and shared: a log that gets longer is never in
/// memory twice.
#[derive(Default)]
struct Lines {
    parts: Vec<Arc<Part>>,
}

impl Lines {
    /// The file as it is now, and whether it starts with all that was there `before`.
    fn read(path: &Path, before: &Self) -> io::Result<(Self, bool)> {
        let mut file = BufReader::with_capacity(COMPARED_BYTES, File::open(path)?);
        let mut parts = Vec::new();
        for part in &before.parts {
            if !comes_next(&mut file, &part.text)? {
                break;
            }
            parts.push(Arc::clone(part));
        }
        let is_longer = parts.len() == before.parts.len();

        // What is new becomes a part. So that there are never many, it takes with it those that are not larger than itself, and a line that had no end.
        let end = file.seek(SeekFrom::End(0))?;
        let mut start: u64 = parts.iter().map(|part| part.text.len() as u64).sum();
        while let Some(last) = parts.last() {
            let is_small = last.text.len() as u64 <= end.saturating_sub(start);
            if !is_small && last.text.ends_with(b"\n") {
                break;
            }
            start -= last.text.len() as u64;
            parts.pop();
        }
        file.seek(SeekFrom::Start(start))?;
        let mut text = Vec::new();
        file.read_to_end(&mut text)?;
        // The last line may have no end yet: it is a part of its own, or the whole would have to be read again with it.
        let cut = text.iter().rposition(|byte| *byte == b'\n').map_or(0, |last| last + 1);
        let without_an_end = text.split_off(cut);
        parts.extend(
            [text, without_an_end].into_iter().filter(|text| !text.is_empty()).map(Part::new),
        );
        Ok((Self { parts }, is_longer))
    }

    fn is_the_same_as(&self, other: &Self) -> bool {
        let are_the_same = |(one, other): (&Arc<Part>, &Arc<Part>)| {
            Arc::ptr_eq(one, other) || one.text == other.text
        };
        self.parts.len() == other.parts.len()
            && self.parts.iter().zip(&other.parts).all(are_the_same)
    }

    fn count(&self) -> usize {
        self.parts.iter().map(|part| part.places.len()).sum()
    }

    /// The lines that start so, in the order of the file, each with the number of its part.
    fn find(&self, start: &str) -> Vec<(usize, Place)> {
        let in_part = |(number, part): (usize, &Arc<Part>)| {
            part.find(start.as_bytes()).into_iter().map(move |place| (number, place))
        };
        self.parts.iter().enumerate().flat_map(in_part).collect()
    }

    fn line(&self, (number, place): (usize, Place)) -> &[u8] {
        self.parts[number].line(place)
    }
}

/// Whether the file goes on with this text. It is not kept: only compared, a little at a time.
fn comes_next(file: &mut impl BufRead, mut text: &[u8]) -> io::Result<bool> {
    while !text.is_empty() {
        let found = file.fill_buf()?;
        let count = found.len().min(text.len());
        if count == 0 || found[..count] != text[..count] {
            return Ok(false);
        }
        text = &text[count..];
        file.consume(count);
    }
    Ok(true)
}

/// The file, and its lines as they were when it was last read.
pub struct Table {
    file: PathBuf,
    lines: Mutex<Arc<Lines>>,
    seen: Mutex<Seen>,
}

struct Seen {
    /// When the file that we have was written. None while it is young: a disk counts time by steps, of a few thousandths of a second on
    /// Linux, and a line written just after we looked can leave the same date. It is read once more when it is old enough.
    written: Option<SystemTime>,
    /// Since when it is no longer the one that we have.
    changed: Option<Instant>,
    /// Since when nobody can see it.
    gone: Option<Instant>,
}

impl Table {
    pub fn open(file: &Path) -> Result<Self, String> {
        let written = written(file).filter(|written| is_finished(*written));
        let seen = Mutex::new(Seen { written, changed: None, gone: None });
        let (lines, _) = read_named(file, &Lines::default())?;
        Ok(Self { file: file.to_owned(), lines: Mutex::new(Arc::new(lines)), seen })
    }

    pub fn count(&self) -> usize {
        self.lines().count()
    }

    /// Looks at the file every second, for ever. Give it a thread. `tell` hears how many lines there are each time that it was read again, or why it
    /// could not be: the lines of before stay then, and the same trouble is told once.
    pub fn keep_up_to_date(&self, mut tell: impl FnMut(Result<usize, &str>)) -> ! {
        let mut last_trouble = None;
        loop {
            thread::sleep(TIME_BETWEEN_LOOKS);
            let looked = self.look();
            if looked == Ok(true) {
                tell(Ok(self.count()));
            }
            let trouble = looked.err();
            if let Some(trouble) = trouble.as_ref().filter(|_| trouble != last_trouble) {
                tell(Err(trouble));
            }
            last_trouble = trouble;
        }
    }

    /// Reads the file again if somebody wrote it, once they have finished, and says whether its lines have changed. The questions go on meanwhile,
    /// on the lines of before.
    pub fn look(&self) -> Result<bool, String> {
        let mut seen = lock(&self.seen);
        let written = match fs::metadata(&self.file).and_then(|file| file.modified()) {
            Ok(written) => written,
            Err(error) => {
                seen.changed = None;
                let gone = *seen.gone.get_or_insert_with(Instant::now);
                let is_soon = gone.elapsed() < TIME_TO_COME_BACK;
                return if is_soon { Ok(false) } else { Err(in_file(&self.file, &error)) };
            }
        };
        seen.gone = None;
        if Some(written) == seen.written {
            seen.changed = None;
            return Ok(false);
        }
        let changed = *seen.changed.get_or_insert_with(Instant::now);
        let is_finished = is_finished(written);
        if !is_finished && changed.elapsed() < TIME_BETWEEN_READS_OF_A_LOG {
            return Ok(false);
        }
        let (lines, is_longer) = read_named(&self.file, &self.lines())?;
        // A log gets longer, and what it had is good. Another file may be the half of a new one: we wait for the end.
        if !is_finished && !is_longer {
            return Ok(false);
        }
        *seen = Seen { written: is_finished.then_some(written), changed: None, gone: None };
        let has_changed = !lines.is_the_same_as(&self.lines());
        *lock(&self.lines) = Arc::new(lines);
        Ok(has_changed)
    }

    fn lines(&self) -> Arc<Lines> {
        Arc::clone(&lock(&self.lines))
    }
}

fn read_named(file: &Path, before: &Lines) -> Result<(Lines, bool), String> {
    Lines::read(file, before).map_err(|error| in_file(file, &error))
}

fn in_file(file: &Path, error: &io::Error) -> String {
    format!("{}: {error}", file.display())
}

/// A thread that stopped left it whole: each is replaced in one step.
fn lock<Content>(shared: &Mutex<Content>) -> MutexGuard<'_, Content> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A date to come says nothing of the age: the clock was changed.
fn is_finished(written: SystemTime) -> bool {
    written.elapsed().map_or(true, |age| age > TIME_TO_WRITE)
}

fn written(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).and_then(|file| file.modified()).ok()
}

impl Capability for Table {
    fn interface(&self) -> InterfaceId {
        TABLE
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        (ordinal == FIND.ordinal).then_some(FIND)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let start = call.params().pointer(TEXT).text()?;
        let lines = self.lines();
        let places = lines.find(start);
        let found = Found { lines, places, given: Mutex::new(0) };
        let root = call.results().init_root(MESSAGE)?;
        Ok(call.results().set_capability(root, OBJECT, Arc::new(found))?)
    }
}

/// The answer to one question: the lines of that moment, even if the file is written again meanwhile. It goes away with the one who asked.
struct Found {
    lines: Arc<Lines>,
    places: Vec<(usize, Place)>,
    /// How many of them they have.
    given: Mutex<usize>,
}

impl Found {
    fn next(&self) -> Vec<u8> {
        let mut given = lock(&self.given);
        let mut piece = Vec::new();
        for place in &self.places[*given..] {
            let line = self.lines.line(*place);
            if !piece.is_empty() && piece.len() + line.len() > PIECE_BYTES {
                break;
            }
            piece.extend_from_slice(line);
            piece.push(b'\n');
            *given += 1;
        }
        piece
    }
}

impl Capability for Found {
    fn interface(&self) -> InterfaceId {
        FOUND
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        (ordinal == NEXT.ordinal).then_some(NEXT)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let root = call.results().init_root(MESSAGE)?;
        Ok(call.results().set_data(root, LINES, &self.next())?)
    }
}

/// From another program: gives to `see` the lines that start so, one after the other, and says how many there were.
pub fn find(table: &Caller, start: &str, mut see: impl FnMut(&[u8])) -> Result<usize, ClientError> {
    let answer = table.service.call(FIND, |params| {
        let root = params.init_root(MESSAGE)?;
        params.set_text(root, TEXT, start)
    })?;
    let found = answer.capability(OBJECT)?;
    let found = found.ok_or_else(|| ClientError::Protocol("no answer was given".to_owned()))?;
    let mut count = 0;
    loop {
        let piece = found.call(NEXT, |params| params.init_root(MESSAGE).map(|_| ()))?;
        let lines = piece.read(|results| {
            let lines = results.pointer(LINES).data()?;
            Ok(lines.unwrap_or_default().to_vec())
        })?;
        let Some(lines) = lines.strip_suffix(b"\n") else {
            return Ok(count);
        };
        for line in lines.split(|byte| *byte == b'\n') {
            see(line);
            count += 1;
        }
    }
}
