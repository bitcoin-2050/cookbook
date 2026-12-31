//! The night of a bus depot. Each validator calls when its bus comes home: it gives the validations of the day, each line once even when
//! the Wi-Fi of the yard cuts, and takes the blocked cards that are worth the most for the memory that it has.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::fmt::Display;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bitcoin2050_private_line::KnownPeer;

use crate::new_file::{Held, NewFile, hold};
use crate::order::Thing;
use crate::pack::pack;

/// Both ends give this name: a call to the depot is worth nothing in another program that has the same keys.
pub const PURPOSE: &str = "night-sync v1";
/// A piece of a journal or of a pack: a message holds a mebibyte at most.
const PIECE_BYTES: usize = 512 * 1024;
/// Somebody who holds the line can keep a message back, and let it go tomorrow: what is older than this is not obeyed.
pub const OLDEST_WORD: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 30 });
/// What a validator has on board: the list of the packs to use, and two folders. The packs of a night are in one, those of the night before in the other
/// until the list has changed.
const LIST: &str = "tonight.list";
const FOLDERS: [&str; 2] = ["packs-a", "packs-b"];
/// Beside them, an empty file that stays: whoever brings packs on board holds it.
const LOCK: &str = ".lock";
/// `number,time,card,line,stop,result`
const CELLS_OF_A_VALIDATION: usize = 6;

const A_NEW_COUNT: &str =
    "One that counts from 1 takes a name that no other had: `new-keys bus-4012-b`, for instance";

/// A name that becomes a file: nothing that leads to another folder, nothing hidden.
fn is_a_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':', '\n', '\r'])
}

/// The number that begins a validation. It goes up by one at each validation of a bus, and never starts again.
pub fn number_of(line: &str) -> Option<u64> {
    line.split(',').next()?.trim().parse().ok()
}

/// A line that has its number and its six cells.
fn is_whole(line: &str) -> bool {
    number_of(line).is_some() && line.split(',').count() == CELLS_OF_A_VALIDATION
}

/// What a validator may carry: tables, and packs of blocked cards that are of no use without their table.
pub struct Catalogue {
    names: Vec<String>,
    things: Vec<Thing>,
    contents: Vec<Vec<u8>>,
}

impl Catalogue {
    /// `catalogue.csv` has `name,worth,needs` under a line of titles, with `;` between several needs, and `packs/<name>.txt` holds each
    /// pack. The worth is what the pack saved last month, in cents: 0 for a table.
    pub fn read(folder: &Path) -> Result<Self, String> {
        let file = folder.join("catalogue.csv");
        let text =
            fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let at = |line: usize| format!("{}, line {line}", file.display());
        let mut rows = Vec::new();
        for (index, line) in text.lines().enumerate().skip(1) {
            if line.trim().is_empty() {
                continue;
            }
            let cells: Vec<&str> = line.split(',').map(str::trim).collect();
            let [name, worth, needs] = cells.as_slice() else {
                return Err(format!(
                    "{}: a name, a worth and what it needs are expected",
                    at(index + 1)
                ));
            };
            if !is_a_plain_name(name) {
                return Err(format!("{}: {name:?} is not a name for a pack", at(index + 1)));
            }
            let brings: i64 = worth.parse().ok().filter(|worth| *worth >= 0).ok_or_else(|| {
                format!("{}: the worth `{worth}` is no whole number", at(index + 1))
            })?;
            rows.push(((*name).to_owned(), brings, (*needs).to_owned(), index + 1));
        }
        // A program that writes it again in its place empties it first.
        if rows.is_empty() || !text.ends_with('\n') {
            let why = "it is empty, or its last line has no end: is somebody writing it?";
            return Err(format!("{}: {why}", file.display()));
        }
        let names: Vec<String> = rows.iter().map(|row| row.0.clone()).collect();
        let (mut things, mut contents) = (Vec::new(), Vec::new());
        for (name, brings, needs, line) in rows {
            if names.iter().filter(|other| **other == name).count() > 1 {
                return Err(format!("{}: `{name}` is there twice", at(line)));
            }
            let mut places = Vec::new();
            for needed in needs.split(';').map(str::trim).filter(|needed| !needed.is_empty()) {
                let place = names.iter().position(|other| other == needed).ok_or_else(|| {
                    format!(
                        "{}: `{name}` needs `{needed}`, which is not in the catalogue",
                        at(line)
                    )
                })?;
                places.push(place);
            }
            let path = folder.join("packs").join(format!("{name}.txt"));
            let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            let takes =
                i64::try_from(bytes.len()).ok().filter(|size| *size > 0).ok_or_else(|| {
                    format!("{}: an empty pack takes no room, and cannot be chosen", path.display())
                })?;
            things.push(Thing { brings, takes, needs: places });
            contents.push(bytes);
        }
        let catalogue = Self { names, things, contents };
        // Packs that need one another in a circle are told now, and not to the first bus.
        catalogue.best_for(0).map_err(|circle| format!("{}: {circle}", file.display()))?;
        Ok(catalogue)
    }

    /// The packs that are worth the most in this room, each after the tables that it needs. Their places, and their bytes together.
    pub fn best_for(&self, room_bytes: i64) -> Result<(Vec<usize>, i64), String> {
        let chosen = pack(&self.things, room_bytes.max(0))
            .map_err(|error| error.in_words(|place| self.names[place].clone()))?;
        Ok((chosen.contents, chosen.takes))
    }
}

/// The validations of one bus, as the depot keeps them: a file for each bus, and each line once.
pub struct Journal {
    file: File,
    path: PathBuf,
    last_number: u64,
}

impl Journal {
    /// A last line that a power cut left without its end is taken away: the bus sends it again.
    pub fn open(folder: &Path, bus: &str) -> Result<Self, String> {
        if !is_a_plain_name(bus) {
            return Err(format!("{bus:?} is not a name for a bus"));
        }
        fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        let path = folder.join(format!("{bus}.csv"));
        let told = |error: std::io::Error| format!("{}: {error}", path.display());
        // Opened to write, and not to append: Windows does not shorten a file that was opened so.
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        let mut file = options.open(&path).map_err(told)?;
        let mut text = Vec::new();
        file.read_to_end(&mut text).map_err(told)?;
        let whole = text.iter().rposition(|byte| *byte == b'\n').map_or(0, |place| place + 1);
        if whole < text.len() {
            file.set_len(whole as u64).map_err(told)?;
        }
        file.seek(SeekFrom::Start(whole as u64)).map_err(told)?;
        let last_line = text[..whole].split(|byte| *byte == b'\n').rfind(|line| !line.is_empty());
        let last_number = match last_line {
            None => 0,
            Some(line) => number_of(&String::from_utf8_lossy(line)).ok_or_else(|| {
                format!(
                    "{}: its last line has no number: look at it before the next night",
                    path.display()
                )
            })?,
        };
        Ok(Self { file, path, last_number })
    }

    /// The number of the last validation that is kept: the bus sends what comes after.
    pub fn last_number(&self) -> u64 {
        self.last_number
    }

    /// Whether this line, of a number that is kept, is the one that is kept. A line that somebody has taken out, to make room, is not looked for.
    pub fn has_the_same(&self, line: &str) -> Result<bool, String> {
        let kept = fs::read(&self.path);
        let kept = kept.map_err(|error| format!("{}: {error}", self.path.display()))?;
        // An old line that the disk has damaged keeps no bus at the door.
        let kept = String::from_utf8_lossy(&kept);
        let number = number_of(line);
        let ours = kept.lines().rev().find(|ours| number_of(ours) == number);
        Ok(ours.is_none_or(|ours| ours == line))
    }

    /// Keeps the lines that are new, and says how many. A line that was kept before a cut is passed over. One whose number does not
    /// follow is refused, and nothing of the piece is kept: half a day in a journal is worse than none.
    pub fn keep(&mut self, piece: &str) -> Result<u64, String> {
        let mut new_lines = String::new();
        let mut next = self.last_number + 1;
        for line in piece.lines() {
            let number = number_of(line).ok_or("a validation without its number")?;
            if number <= self.last_number {
                continue;
            }
            if number != next {
                return Err(format!("validation {next} is missing: {number} came in its place"));
            }
            if line.split(',').count() != CELLS_OF_A_VALIDATION {
                return Err(format!("validation {number} does not have its six cells"));
            }
            new_lines.push_str(line);
            new_lines.push('\n');
            next += 1;
        }
        let told = |error: std::io::Error| format!("{}: {error}", self.path.display());
        self.file.write_all(new_lines.as_bytes()).map_err(told)?;
        self.file.sync_data().map_err(told)?;
        let kept = next - 1 - self.last_number;
        self.last_number = next - 1;
        Ok(kept)
    }
}

/// The depot: where the journals are, where the catalogue is, and how many times each bus has called.
pub struct Depot {
    journals: PathBuf,
    catalogue: PathBuf,
    calls: Calls,
}

/// For each bus, the number of its last call.
pub type Calls = Mutex<HashMap<String, Arc<Mutex<u64>>>>;

/// The place of a call at the journal of its bus. The last call has it. When the Wi-Fi falls without a word, the depot waits for more than a minute
/// before it knows that the line is dead, and the bus that calls again is not to wait for that.
pub struct Place {
    last_call: Arc<Mutex<u64>>,
    this_call: u64,
}

impl Place {
    /// Takes the place of the call before, if there is one.
    pub fn of(bus: &str, calls: &Calls) -> Self {
        let last_call = Arc::clone(locked(calls).entry(bus.to_owned()).or_default());
        let this_call = {
            let mut number = locked(&last_call);
            *number += 1;
            *number
        };
        Self { last_call, this_call }
    }

    /// Does something with the journal, unless the bus has called again. No other call has the place before this ends: two of them never write in one
    /// journal.
    pub fn at_the_journal<Done>(
        &self,
        act: impl FnOnce() -> Result<Done, String>,
    ) -> Result<Done, String> {
        let last_call = locked(&self.last_call);
        if *last_call != self.this_call {
            return Err("this bus has called again, and that call goes on".to_owned());
        }
        act()
    }
}

/// A thread that stopped on a defect of ours, for example, does not keep the place of its bus.
fn locked<Held>(held: &Mutex<Held>) -> MutexGuard<'_, Held> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the depot did for one bus.
#[derive(Debug, PartialEq, Eq)]
pub struct Night {
    pub kept: u64,
    pub last_number: u64,
    /// The number of a validation that the bus has, and that is another one here: its count began again, and nothing of its day was kept.
    pub counted_twice: Option<u64>,
    pub packs: usize,
    pub bytes: i64,
}

impl Depot {
    /// A mistake in the catalogue is told now, and not to the first bus of the night.
    pub fn open(journals: &Path, catalogue: &Path) -> Result<Self, String> {
        Catalogue::read(catalogue)?;
        let (journals, catalogue) = (journals.to_owned(), catalogue.to_owned());
        Ok(Self { journals, catalogue, calls: Calls::default() })
    }

    /// Serves a bus that was let in: its name comes from its key, never from what it says.
    pub fn night_of(&self, bus: &mut KnownPeer) -> Result<Night, String> {
        let name = bus.person().name.clone();
        let room = bus.hear("room").map_err(|error| error.to_string())?;
        if bus.said_ago() > OLDEST_WORD {
            bus.decline("this was said too long ago: call again")
                .map_err(|error| error.to_string())?;
            return Err(format!("a question that was held back for {:?}", bus.said_ago()));
        }
        let room_bytes: i64 = String::from_utf8_lossy(&room)
            .parse()
            .map_err(|_| "the room of the bus is no number".to_owned())?;
        self.serve(bus, &name, room_bytes)
    }

    fn serve(&self, bus: &mut KnownPeer, name: &str, room_bytes: i64) -> Result<Night, String> {
        // 1. The validations, from where the journal stopped. The call before may still wait for a bus that is no longer there: it writes nothing more.
        let place = Place::of(name, &self.calls);
        let mut journal = place.at_the_journal(|| Journal::open(&self.journals, name))?;
        bus.say("from", journal.last_number().to_string().as_bytes())
            .map_err(|error| error.to_string())?;
        let (mut kept, mut counted_twice) = (0, None);
        loop {
            let (word, piece) = bus.hear_any().map_err(|error| error.to_string())?;
            match word.as_str() {
                "known" => {
                    let line = String::from_utf8_lossy(&piece);
                    if !place.at_the_journal(|| journal.has_the_same(&line))? {
                        counted_twice = number_of(&line);
                    }
                }
                "validations" if counted_twice.is_some() => {}
                "validations" => {
                    let text = String::from_utf8(piece);
                    let outcome = text
                        .map_err(|_| "validations that are no text".to_owned())
                        .and_then(|text| place.at_the_journal(|| journal.keep(&text)));
                    match outcome {
                        Ok(count) => kept += count,
                        Err(reason) => {
                            bus.decline(&reason).map_err(|error| error.to_string())?;
                            return Err(reason);
                        }
                    }
                }
                "end" => break,
                other => return Err(format!("`{other}` was not expected")),
            }
        }
        if let Some(number) = counted_twice {
            bus.say("another", number.to_string().as_bytes()).map_err(|error| error.to_string())?;
        }
        bus.say("kept", journal.last_number().to_string().as_bytes())
            .map_err(|error| error.to_string())?;

        // 2. The packs of tonight. The catalogue is read at each call: the depot changes it during the night.
        let chosen = Catalogue::read(&self.catalogue)
            .and_then(|catalogue| Ok((catalogue.best_for(room_bytes)?, catalogue)));
        let ((places, bytes), catalogue) = match chosen {
            Ok(chosen) => chosen,
            Err(reason) => {
                let told = "the depot cannot read its catalogue: your packs stay, call again";
                bus.decline(told).map_err(|error| error.to_string())?;
                return Err(reason);
            }
        };
        for place in &places {
            bus.say("pack", catalogue.names[*place].as_bytes())
                .map_err(|error| error.to_string())?;
            for piece in catalogue.contents[*place].chunks(PIECE_BYTES) {
                bus.say("piece", piece).map_err(|error| error.to_string())?;
            }
        }
        bus.say("packs", format!("{} {bytes}", places.len()).as_bytes())
            .map_err(|error| error.to_string())?;
        let last_number = journal.last_number();
        Ok(Night { kept, last_number, counted_twice, packs: places.len(), bytes })
    }
}

/// The folder of the packs of a bus, held from before the call until this goes away. A second program would empty the folder where the first has just
/// written its packs, and the list would name packs that are gone.
pub struct OnBoard {
    folder: PathBuf,
    _held: Held,
}

impl OnBoard {
    /// A program that was killed holds nothing any more: the next one goes on.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let told = |reason: &dyn Display| format!("{}: {reason}", folder.display());
        fs::create_dir_all(folder).map_err(|error| told(&error))?;
        let held = hold(&folder.join(LOCK)).map_err(|error| match error.kind() {
            ErrorKind::WouldBlock => {
                told(&"another program brings packs in it now: wait for it, then try again")
            }
            _ => error.to_string(),
        })?;
        Ok(Self { folder: folder.to_owned(), _held: held })
    }
}

/// What a bus has when it leaves the depot.
#[derive(Debug, PartialEq, Eq)]
pub struct Home {
    /// The depot keeps the validations up to this number: the validator may forget them.
    pub depot_has_up_to: u64,
    /// Why the day stopped, or did not leave: a line that nobody can read, or a count that began again. Tell somebody: the days that follow wait
    /// behind it.
    pub unread: Option<String>,
    /// The packs on board, tables before the packs that need them.
    pub packs: Vec<String>,
    pub bytes: usize,
}

/// What the depot does not have yet, after the number `from`, up to the first line that nobody can read, and what that one is. What comes behind it
/// waits: the depot refuses a number when the one before is missing. A number that does not go up stops it too: two validations have it. An old line
/// that the depot has already may be anything. The first line may be one of titles.
pub fn lines_after(from: u64, validations: &str) -> (Vec<&str>, Option<String>) {
    let (mut lines, mut unread) = (Vec::new(), None);
    let mut last = (from, "");
    for (place, line) in (1..).zip(validations.lines()) {
        let is_titles = place == 1 && !line.contains(|letter: char| letter.is_ascii_digit());
        if is_titles || line.trim().is_empty() {
            continue;
        }
        let Some(number) = number_of(line).filter(|_| is_whole(line)) else {
            unread.get_or_insert_with(|| {
                format!("line {place} is no validation, a number and five cells with commas between them, and waits on board with what comes behind it: {line}")
            });
            continue;
        };
        if !lines.is_empty() && number <= last.0 {
            if line == last.1 {
                continue; // written twice
            }
            unread.get_or_insert_with(|| {
                format!("line {place} has a number that came before it, and waits on board with what comes behind it: {line}")
            });
            break;
        }
        if number <= from.saturating_add(1) {
            unread = None; // the depot has all that comes before
        }
        if unread.is_some() {
            break;
        }
        if number > from {
            lines.push(line);
            last = (number, line);
        }
    }
    (lines, unread)
}

/// The last line of the day that the depot should have already. It goes with the day: when it is another one there, both count other validations.
pub fn last_known(from: u64, validations: &str) -> Option<&str> {
    let is_known = |line: &&str| number_of(line).is_some_and(|number| number <= from);
    validations.lines().rev().find(|line| is_whole(line) && is_known(line))
}

/// The side of the bus. `validations` is its file of the day, `on_board` the folder of its packs, held since before the call. Until the whole list of
/// tonight has come, that of yesterday stays: a validator without a list lets every blocked card in.
pub fn come_home(
    mut depot: KnownPeer,
    validations: &str,
    room_bytes: i64,
    on_board: &OnBoard,
) -> Result<Home, String> {
    let strange = |_| "the depot said a strange number".to_owned();
    let on_board = on_board.folder.as_path();

    // 1. What the depot does not have yet, in pieces of whole lines.
    depot.say("room", room_bytes.to_string().as_bytes()).map_err(|error| error.to_string())?;
    let from: u64 =
        String::from_utf8_lossy(&depot.hear("from").map_err(|error| error.to_string())?)
            .parse()
            .map_err(strange)?;
    let whole_lines = &validations[..validations.rfind('\n').map_or(0, |end| end + 1)];
    if let Some(line) = last_known(from, whole_lines) {
        depot.say("known", line.as_bytes()).map_err(|error| error.to_string())?;
    }
    let mut piece = String::new();
    let (mut lines, mut unread) = lines_after(from, validations);
    if let Some(line) = lines.pop_if(|line| validations.ends_with(*line)) {
        unread = Some(format!(
            "the last line has no end, it is cut or still being written, and waits on board: {line}"
        ));
    }
    for line in lines {
        if piece.len() + line.len() + 1 > PIECE_BYTES {
            depot.say("validations", piece.as_bytes()).map_err(|error| error.to_string())?;
            piece.clear();
        }
        piece.push_str(line);
        piece.push('\n');
    }
    depot.say("validations", piece.as_bytes()).map_err(|error| error.to_string())?;
    depot.say("end", b"").map_err(|error| error.to_string())?;
    let (mut word, mut number) = depot.hear_any().map_err(|error| error.to_string())?;
    if word == "another" {
        let another = String::from_utf8_lossy(&number);
        unread = Some(format!(
            "the depot has another validation {another} of this validator, whose count began again: nothing of this day has left. {A_NEW_COUNT}"
        ));
        (word, number) = depot.hear_any().map_err(|error| error.to_string())?;
    }
    if word != "kept" {
        return Err(format!("`{word}` was not expected"));
    }
    let depot_has_up_to: u64 = String::from_utf8_lossy(&number).parse().map_err(strange)?;

    // 2. The packs of tonight.
    let (mut packs, mut bytes) = (Vec::<(String, Vec<u8>)>::new(), 0_usize);
    let announced = loop {
        let (word, said) = depot.hear_any().map_err(|error| error.to_string())?;
        match word.as_str() {
            "pack" => {
                let name = String::from_utf8(said).ok().filter(|name| is_a_plain_name(name));
                packs.push((name.ok_or("the depot gave a pack a name that is none")?, Vec::new()));
            }
            "piece" => {
                bytes += said.len();
                if i64::try_from(bytes).map_or(true, |bytes| bytes > room_bytes) {
                    return Err("the depot sends more than the room that it was told".to_owned());
                }
                packs.last_mut().ok_or("a piece of no pack")?.1.extend_from_slice(&said);
            }
            "packs" => break String::from_utf8_lossy(&said).into_owned(),
            other => return Err(format!("`{other}` was not expected")),
        }
    };
    if announced != format!("{} {bytes}", packs.len()) {
        let word = if packs.len() == 1 { "pack" } else { "packs" };
        return Err(format!(
            "the depot announced `{announced}`, and {} {word} of {bytes} bytes came",
            packs.len()
        ));
    }
    if depot.said_ago() > OLDEST_WORD {
        return Err("this list was held back on the way: that of yesterday stays".to_owned());
    }
    if packs.is_empty() {
        // Whatever the reason, a list of nothing opens the door to every stolen card.
        depot.hang_up().ok();
        let kept = match packs_to_use(on_board)?.len() {
            0 => "and NONE is on board".to_owned(),
            count => format!("and the {count} of before stay on board"),
        };
        let unread = unread.map_or(String::new(), |line| format!("\n{line}"));
        return Err(format!(
            "the depot has the validations up to {depot_has_up_to}; it chose no pack for {room_bytes} bytes, {kept}{unread}"
        ));
    }
    // The packs of tonight go beside those of yesterday, and the list changes last: a cut before that keeps yesterday whole.
    let (in_use, free) = folders_of_the_packs(on_board)?;
    write_the_packs(&on_board.join(free), &packs)?;
    let names: Vec<String> = packs.into_iter().map(|(name, _)| name).collect();
    let list: String = names.iter().map(|name| format!("{free}/{name}.txt\n")).collect();
    let changed = NewFile::in_place_of(&on_board.join(LIST)).and_then(|mut file| {
        file.write_all(list.as_bytes())?;
        file.replace()
    });
    changed.map_err(|error| error.to_string())?;
    remove_folder(&on_board.join(in_use))?;
    // The goodbye tells the depot that every pack is on board.
    depot.hang_up().map_err(|error| error.to_string())?;
    Ok(Home { depot_has_up_to, unread, packs: names, bytes })
}

/// The files that the validator reads when it starts, tables before the packs that need them. None before the first night.
pub fn packs_to_use(on_board: &Path) -> Result<Vec<PathBuf>, String> {
    let list = on_board.join(LIST);
    match fs::read_to_string(&list) {
        Ok(text) => Ok(text.lines().map(|line| on_board.join(line)).collect()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("{}: {error}", list.display())),
    }
}

/// The folder that the list names, and the other one. Before the first night, no list names any.
fn folders_of_the_packs(on_board: &Path) -> Result<(&'static str, &'static str), String> {
    let [one, other] = FOLDERS;
    let is_in_the_first =
        packs_to_use(on_board)?.iter().any(|pack| pack.starts_with(on_board.join(one)));
    Ok(if is_in_the_first { (one, other) } else { (other, one) })
}

/// What a night that was cut had left in this folder goes first: no list names it.
fn write_the_packs(folder: &Path, packs: &[(String, Vec<u8>)]) -> Result<(), String> {
    remove_folder(folder)?;
    fs::create_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for (name, content) in packs {
        let kept = NewFile::create(&folder.join(format!("{name}.txt"))).and_then(|mut file| {
            file.write_all(content)?;
            file.keep()
        });
        kept.map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn remove_folder(folder: &Path) -> Result<(), String> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(format!("{}: {error}", folder.display()))
        }
        _ => Ok(()),
    }
}
