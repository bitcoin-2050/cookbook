//! The server of a fleet. Each sensor keeps its line open, and all of them are heard at once: what somebody does on one line stops no other. A reading that is
//! told is on the disk already, so one that comes again after a stop is known.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_p521_schnorr::PublicKey;
use bitcoin2050_timed_stream::TimedReader;

use crate::files::{named, open_lock, open_ours};
use crate::list::{read_list, write_list};
use crate::server::{
    Came, LastNumbers, Line, Place, SignedLine, from_lines, read_what_is_there, refuse_the_false,
    to_lines,
};

/// Whoever is not one of our sensors is let go after this, whatever they say. More than the time between two of your readings: a sensor may call just after
/// one, and have nothing to say until the next.
pub const TIME_FOR_A_TRUE_LINE: Duration = Duration::from_secs(if cfg!(test) { 4 } else { 150 });
/// A sensor that says nothing for this long has left, and calls again.
const LONGEST_SILENCE: Duration = Duration::from_secs(if cfg!(test) { 20 } else { 600 });
/// More than your sensors. One more, and somebody who has given no new reading leaves, the one who has been there for the longest time first.
pub const MOST_LINES_OPEN: usize = if cfg!(test) { 50 } else { 500 };
/// A line that carries so many false readings is not that of a sensor, and what is told of them would fill a disk.
const MOST_FALSE_READINGS: usize = 1_000;
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);
/// What one line of a sensor waits for in memory: a reading has 64 KB at most.
const BYTES_AT_ONCE: usize = 1 << 16;

/// Every good reading, as it came, one a line, in the order of their coming.
pub const LOG: &str = "readings.log";
/// How far each sensor went, and how much of the log says it: the next start reads only what came after.
const LAST_NUMBERS: &str = "last-numbers";
const LOCK: &str = "lock";
const ON_ANOTHER_DISK: &str =
    "this is on another disk: put the log away on the disk where it is, then copy it";
const BYTES_BETWEEN_TWO_NOTES: u64 = 1 << 20;

/// What came, on the disk.
pub struct Readings {
    log: File,
    log_path: PathBuf,
    /// Where the last whole line of the log ends.
    whole_bytes: u64,
    /// How much of it `last-numbers` knows.
    noted_bytes: u64,
    numbers_path: PathBuf,
    last_numbers: LastNumbers,
    _alone: File,
}

impl Readings {
    /// The first time makes the folder. After a stop, however it came, each reading of the log is known, and half a line at its end goes away: its sensor was
    /// never told that it had come.
    pub fn open(folder: &Path) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        let alone = open_lock(&folder.join(LOCK)).map_err(|error| named(folder, &error))?;
        alone.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => named(folder, &"another server has these readings"),
            TryLockError::Error(error) => named(folder, &error),
        })?;
        let (log_path, numbers_path) = (folder.join(LOG), folder.join(LAST_NUMBERS));
        // To write, and not to append: Windows lets nobody shorten a file that is open to append.
        let mut options = OpenOptions::new();
        let log = open_ours(&log_path, options.read(true).write(true));
        let log = log.map_err(|error| named(&log_path, &error))?;
        let (noted_bytes, last_numbers) = read_note(&numbers_path)?;
        let mut readings = Self {
            log,
            log_path,
            whole_bytes: 0,
            noted_bytes,
            numbers_path,
            last_numbers,
            _alone: alone,
        };
        readings.read_the_end_of_the_log()?;
        readings.note()?;
        Ok(readings)
    }

    /// Moves the log to `place`, on the same disk, for you to keep it: the next one starts empty, and each number stays known. Cut in the middle, it is done
    /// again: a log that is still here is read from its start, and its numbers are known already.
    pub fn put_away(mut self, place: &Path) -> Result<(), String> {
        if place.symlink_metadata().is_ok() {
            return Err(named(place, &"is there already"));
        }
        self.whole_bytes = 0;
        self.note()?;
        // Windows moves no file that is open to write.
        let Self { log, log_path, _alone: alone, .. } = self;
        drop(log);
        let moved = fs::rename(&log_path, place).map_err(|error| match error.kind() {
            ErrorKind::CrossesDevices => named(place, &ON_ANOTHER_DISK),
            _ => named(place, &error),
        });
        drop(alone);
        moved
    }

    /// The last number of each sensor, and its holes.
    pub fn last_numbers(&self) -> &LastNumbers {
        &self.last_numbers
    }

    fn read_the_end_of_the_log(&mut self) -> Result<(), String> {
        let in_log = |error: io::Error| named(&self.log_path, &error);
        let length = self.log.metadata().map_err(in_log)?.len();
        if length < self.noted_bytes {
            let why = "a part of it is not here any more, with numbers that nothing else knows: old readings would be taken again. Put it back as it was. To \
                       keep it elsewhere, `signed-readings put-away` moves it";
            return Err(named(&self.log_path, &why));
        }
        self.whole_bytes = self.noted_bytes;
        self.log.seek(SeekFrom::Start(self.whole_bytes)).map_err(in_log)?;
        let mut lines = BufReader::new(&self.log);
        let mut line = Vec::new();
        while lines.read_until(b'\n', &mut line).map_err(in_log)? > 0 {
            if line.last() != Some(&b'\n') {
                break;
            }
            let Some((sensor, number)) = numbers_of(&line) else {
                let place = self.whole_bytes;
                return Err(named(&self.log_path, &format!("no reading at the byte {place}")));
            };
            self.last_numbers.entry(sensor).or_default().add(number);
            self.whole_bytes += line.len() as u64;
            line.clear();
        }
        self.log.set_len(self.whole_bytes).map_err(in_log)
    }

    fn note(&mut self) -> Result<(), String> {
        let text = format!("{}\n{}", self.whole_bytes, to_lines(&self.last_numbers));
        write_list(&self.numbers_path, &text)?;
        self.noted_bytes = self.whole_bytes;
        Ok(())
    }

    /// Writes the new readings among these lines, for good, and says of each line whether it is late, or why it is refused. After an error, none of them has
    /// come: their sensor sends them again.
    fn keep(
        &mut self,
        lines: &[Result<SignedLine, String>],
    ) -> io::Result<Vec<Result<Place, String>>> {
        let (mut text, mut before) = (Vec::new(), BTreeMap::new());
        let mut places = Vec::with_capacity(lines.len());
        for line in lines {
            places.push(line.as_ref().map_err(Clone::clone).and_then(|good| {
                let came = self.last_numbers.entry(good.sensor).or_default();
                let place = came.place_of(good.sensor, good.number)?;
                before.entry(good.sensor).or_insert_with(|| came.clone());
                came.add(good.number);
                text.extend_from_slice(&good.line);
                text.push(b'\n');
                Ok(place)
            }));
        }
        let bytes_before = self.whole_bytes;
        if let Err(error) = self.write(&text).and_then(|()| self.note_when_due()) {
            self.last_numbers.extend::<BTreeMap<u32, Came>>(before);
            self.whole_bytes = bytes_before; // the next reading is written there
            return Err(error);
        }
        Ok(places)
    }

    /// The first reading of a log comes with its note, or has not come: without a note, nobody would miss a log that is gone at the next start.
    fn note_when_due(&mut self) -> io::Result<()> {
        let is_first = self.noted_bytes == 0 && self.whole_bytes > 0;
        if is_first {
            return self.note().map_err(io::Error::other);
        }
        if self.whole_bytes - self.noted_bytes > BYTES_BETWEEN_TWO_NOTES {
            self.note().ok(); // the log has everything: the next start reads more of it
        }
        Ok(())
    }

    fn write(&mut self, text: &[u8]) -> io::Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let written = self.write_at_the_end(text);
        written.map_err(|error| {
            self.log.set_len(self.whole_bytes).ok(); // whoever reads the log finds no half of a line
            io::Error::new(error.kind(), named(&self.log_path, &error))
        })?;
        self.whole_bytes += text.len() as u64;
        Ok(())
    }

    fn write_at_the_end(&mut self, text: &[u8]) -> io::Result<()> {
        // What an error had left behind the last whole line.
        self.log.set_len(self.whole_bytes)?;
        self.log.seek(SeekFrom::Start(self.whole_bytes))?;
        self.log.write_all(text)?;
        self.log.sync_data()
    }
}

/// Nothing the first time.
fn read_note(path: &Path) -> Result<(u64, LastNumbers), String> {
    if !path.exists() {
        return Ok((0, LastNumbers::new()));
    }
    let list = read_list(path)?;
    let note = list
        .split_once('\n')
        .and_then(|(bytes, lines)| Some((bytes.parse().ok()?, from_lines(lines)?)));
    note.ok_or_else(|| named(path, &"these are not the last numbers"))
}

/// `7 2501 …`, of a line that was checked when it came.
fn numbers_of(line: &[u8]) -> Option<(u32, u64)> {
    let mut words = line.splitn(3, |byte| *byte == b' ').map(str::from_utf8);
    Some((words.next()?.ok()?.parse().ok()?, words.next()?.ok()?.parse().ok()?))
}

struct Server<Tell> {
    keys: HashMap<u32, PublicKey>,
    readings: Mutex<Readings>,
    room: Room,
    tell: Tell,
}

/// Hears the sensors for ever, each on a thread of its own. `tell` has every line, good or refused, with the address that it came from; a good one is in
/// `readings.log` before. A line that is cut, or that ends badly, is told too, as a refusal.
pub fn listen(
    listener: &TcpListener,
    keys: HashMap<u32, PublicKey>,
    readings: Readings,
    tell: impl Fn(SocketAddr, Line<'_>) + Send + Sync + 'static,
) -> ! {
    let (readings, room) = (Mutex::new(readings), Room::default());
    let server = Arc::new(Server { keys, readings, room, tell });
    loop {
        let Ok((connection, address)) = listener.accept() else {
            thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
            continue;
        };
        let caller = server.room.enter(connection);
        let server = Arc::clone(&server);
        let heard = thread::Builder::new().spawn(move || {
            if let Err(error) = server.hear(&caller, address) {
                (server.tell)(address, Line::Refused(&format!("its line ends: {error}")));
            }
            server.room.leave(&caller);
        });
        if heard.is_err() {
            thread::sleep(PAUSE_AFTER_A_FAILED_CALL); // the system has no thread left: the caller tries again
        }
    }
}

impl<Tell: Fn(SocketAddr, Line<'_>)> Server<Tell> {
    fn hear(&self, caller: &Caller, address: SocketAddr) -> io::Result<()> {
        let end = Instant::now() + TIME_FOR_A_TRUE_LINE;
        let source = Until { caller, reader: TimedReader::new(&caller.connection), end };
        let mut source = BufReader::with_capacity(BYTES_AT_ONCE, source);
        let mut false_readings = 0;
        loop {
            let mut lines = read_what_is_there(&mut source, &self.keys)?;
            if lines.is_empty() {
                return Ok(());
            }
            // The slow work, with nothing held: whoever sends false readings makes nobody wait.
            refuse_the_false(&mut lines)?;
            let places = locked(&self.readings).keep(&lines)?;
            if lines.iter().any(Result::is_ok) {
                source.get_mut().end = Instant::now() + LONGEST_SILENCE;
            }
            if places.iter().any(Result::is_ok) {
                caller.has_given_a_reading();
            }
            for (line, place) in lines.iter().zip(&places) {
                let told = match (line, place) {
                    (Ok(good), Ok(place)) => Line::Good(good.reading(*place)),
                    (_, Err(why)) | (Err(why), _) => Line::Refused(why),
                };
                (self.tell)(address, told);
            }
            false_readings += lines.iter().filter(|line| line.is_err()).count();
            if false_readings > MOST_FALSE_READINGS {
                return Err(io::Error::other("too many false readings"));
            }
        }
    }
}

/// A connection that is read until a time, and not one byte later: a letter from time to time keeps no place.
struct Until<'caller> {
    caller: &'caller Caller,
    reader: TimedReader<&'caller TcpStream>,
    end: Instant,
}

impl Read for Until<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let too_late = || io::Error::new(ErrorKind::TimedOut, "no true reading came in time");
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(too_late());
        }
        let is_sent_away = || self.caller.is_sent_away.load(Ordering::Acquire);
        match self.reader.read_unless_left(buffer, left, is_sent_away) {
            Err(_) if is_sent_away() => Ok(0), // the end, as when they hang up
            Err(error) if error.kind() == ErrorKind::TimedOut => Err(too_late()),
            read => read,
        }
    }
}

/// Somebody on a line, who may be a sensor or not.
struct Caller {
    connection: TcpStream,
    /// Said before their connection is closed: Windows does not wake the thread that reads it.
    is_sent_away: AtomicBool,
    /// Whether a new reading came from them, and when the last one did, or when they called.
    given: Mutex<(bool, Instant)>,
}

impl Caller {
    fn has_given_a_reading(&self) {
        *locked(&self.given) = (true, Instant::now());
    }

    fn send_away(&self) {
        self.is_sent_away.store(true, Ordering::Release);
        self.connection.shutdown(Shutdown::Both).ok(); // they may have left
    }
}

/// Those who are on a line now.
#[derive(Default)]
struct Room(Mutex<Vec<Arc<Caller>>>);

impl Room {
    /// Whoever calls comes in. When there is no place left, the one who leaves is one who has given nothing, if there is one: strangers who take every place put
    /// out no sensor that has given a reading, and whoever has kept a line of a sensor, to send it again, is a stranger here. A sensor that says nothing at
    /// first is taken for a stranger, and calls again.
    fn enter(&self, connection: TcpStream) -> Arc<Caller> {
        let given = Mutex::new((false, Instant::now()));
        let caller = Arc::new(Caller { connection, is_sent_away: AtomicBool::new(false), given });
        let mut callers = locked(&self.0);
        if callers.len() >= MOST_LINES_OPEN {
            let first = (0..callers.len()).min_by_key(|place| *locked(&callers[*place].given));
            if let Some(first) = first {
                callers.swap_remove(first).send_away();
            }
        }
        callers.push(Arc::clone(&caller));
        caller
    }

    fn leave(&self, caller: &Arc<Caller>) {
        locked(&self.0).retain(|other| !Arc::ptr_eq(other, caller));
    }
}

/// A thread that stopped while it held one of these left nothing half done.
fn locked<Held>(held: &Mutex<Held>) -> MutexGuard<'_, Held> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}
