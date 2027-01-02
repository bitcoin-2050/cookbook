//! The settings that several programs share, kept by one of them, in a file that you can read and change: a line for each, `name=value`.
//!
//! It has both sides: `Settings` for the program that keeps them, and `set`, `read` and `watch` for the others.

#![allow(dead_code, reason = "most programs take one side")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, Permissions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use bitcoin2050_ipc::rpc::ExceptionInfo;
use bitcoin2050_ipc::rpc::client::ClientError;
use bitcoin2050_ipc::rpc::server::{Cancellation, Capability, IncomingCall};
use bitcoin2050_ipc::schema::{Execution, InterfaceId, Method};
use bitcoin2050_ipc::wire::{DataField, PointerField, StructSize};

use crate::socket::{Caller, in_words};
use crate::whole_file::{hold, remove_unfinished, write_whole_with};

/// Any number will do, as long as both sides have the same one.
const SETTINGS: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0001);
const SET: Method =
    Method { interface: SETTINGS, ordinal: 0, name: "set", execution: Execution::OnEventLoop };
/// It waits: on a thread of its own, it hears when its caller leaves.
const READ: Method =
    Method { interface: SETTINGS, ordinal: 1, name: "read", execution: Execution::OnItsOwnThread };

/// What a call takes, and what it answers: a number, and two texts.
const MESSAGE: StructSize = StructSize::new(1, 2);
/// How many times the setting was changed. A reader gives the number that it knows, and waits for another one.
const VERSION: DataField<u64> = DataField::new(0, 0);
const NAME: PointerField = PointerField::new(0);
const VALUE: PointerField = PointerField::new(1);

const COMMENT: char = '#';

/// Of no setting: a reader who gives it has an answer at once.
pub const UNKNOWN_VERSION: u64 = u64::MAX;
/// A reader is answered after so long, change or not, and asks again: it knows that the daemon is not frozen.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// For the one who calls: a wait, and a little more.
pub const PATIENCE: Duration = Duration::from_secs(70);
const PAUSE_BEFORE_CALLING_AGAIN: Duration = Duration::from_secs(1);
/// A file that was written since less than this may not be whole yet. The editor of the tests may be late, on a busy computer.
const TIME_TO_WRITE: Duration = Duration::from_secs(if cfg!(test) { 4 } else { 1 });
const PAUSE_FOR_AN_EDITOR: Duration = Duration::from_millis(100);
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setting {
    /// 0 when nobody has set it.
    pub version: u64,
    pub value: String,
}

struct Shared {
    file: PathBuf,
    /// Held as long as we run: a second daemon would write over what this one keeps.
    held: File,
    known: Mutex<Known>,
    changed: Condvar,
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.held.unlock().ok(); // closing is not enough: see `Door`
    }
}

/// What the file holds, as we know it.
#[derive(Default)]
struct Known {
    /// Word for word. When the file has another one, somebody wrote it by hand.
    text: String,
    values: BTreeMap<String, String>,
    /// How many times each was changed. One that is taken away keeps its count, for those who wait until it comes back.
    versions: BTreeMap<String, u64>,
    /// Those of the file when we last saw it. It may hold a password: when it comes back, nobody else reads it either.
    rights: Option<Permissions>,
}

impl Known {
    fn setting(&self, name: &str) -> Setting {
        let Some(value) = self.values.get(name) else {
            return Setting::default();
        };
        Setting { version: self.versions.get(name).copied().unwrap_or(1), value: value.clone() }
    }

    fn change_to(&mut self, values: BTreeMap<String, String>, text: String) {
        for name in self.values.keys().chain(values.keys()).collect::<BTreeSet<_>>() {
            if self.values.get(name) != values.get(name) {
                *self.versions.entry(name.clone()).or_default() += 1;
            }
        }
        (self.values, self.text) = (values, text);
    }
}

pub struct Settings(Arc<Shared>);

impl Settings {
    pub fn open(file: &Path) -> Result<Self, String> {
        // By its true name: the file may be reached by a link, which stays one.
        let file = file.canonicalize().unwrap_or_else(|_| file.to_owned());
        let held = hold(&file)?;
        remove_unfinished(&file)?;
        let text = text_of(&file)?.unwrap_or_default();
        let mut known = Known { rights: rights_of(&file), ..Known::default() };
        known.change_to(values_in(&text, &file)?, text);
        let (known, changed) = (Mutex::new(known), Condvar::new());
        Ok(Self(Arc::new(Shared { file, held, known, changed })))
    }

    /// On the disk first: what a program was told is kept is kept.
    pub fn set(&self, name: &str, value: &str) -> Result<(), String> {
        if name.is_empty() || name.contains(['=', '\n']) || value.contains('\n') {
            return Err("a setting is one line, and its name has no =".to_owned());
        }
        if name.trim() != name {
            return Err(format!("{name}: take away the spaces around this name"));
        }
        if name.starts_with(COMMENT) {
            return Err(format!("{name}: a line that starts with {COMMENT} is a comment"));
        }
        let mut known = self.0.lock();
        while self.0.take_what_was_written_by_hand(&mut known)? == ByHand::NotFinished {
            thread::sleep(PAUSE_FOR_AN_EDITOR);
        }
        let mut values = known.values.clone();
        values.insert(name.to_owned(), value.to_owned());
        let text = with_setting(&known.text, name, value);
        write_whole_with(&self.0.file, text.as_bytes(), known.rights.clone())?;
        known.change_to(values, text);
        self.0.changed.notify_all();
        Ok(())
    }

    /// Somebody may change the file by hand too: looks every second, for ever, and those who watch hear of it. Give it a thread. A mistake in the
    /// file goes to `trouble`, once.
    pub fn look_at_the_file(&self, mut trouble: impl FnMut(&str)) -> ! {
        let mut last_mistake = None;
        loop {
            let mistake = self.look().err();
            if let Some(mistake) = mistake.as_ref().filter(|_| mistake != last_mistake) {
                trouble(mistake);
            }
            last_mistake = mistake;
            thread::sleep(TIME_BETWEEN_LOOKS);
        }
    }

    pub fn look(&self) -> Result<(), String> {
        self.0.take_what_was_written_by_hand(&mut self.0.lock()).map(|_| ())
    }

    /// The setting once its version is no longer `known_version`, or after the longest wait, or once nobody waits any more.
    fn read(&self, name: &str, known_version: u64, caller: &Cancellation) -> Setting {
        let shared = Arc::clone(&self.0);
        caller.add_waker(Arc::new(move || {
            drop(shared.lock()); // whoever waits has looked, or will look after this
            shared.changed.notify_all();
        }));
        let is_too_early = |known: &mut Known| {
            known.setting(name).version == known_version && !caller.is_canceled()
        };
        let waited = self.0.changed.wait_timeout_while(self.0.lock(), LONGEST_WAIT, is_too_early);
        let (known, _) = waited.unwrap_or_else(PoisonError::into_inner);
        known.setting(name)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ByHand {
    Taken,
    /// An editor empties the file before it writes it: we look again later.
    NotFinished,
}

impl Shared {
    /// A thread that stopped left the settings whole: they are replaced all at once.
    fn lock(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An error is a mistake in the file. Nothing is written over it until somebody has corrected it.
    fn take_what_was_written_by_hand(&self, known: &mut Known) -> Result<ByHand, String> {
        known.rights = rights_of(&self.file).or(known.rights.take());
        // Removed by mistake, the file comes back at the next change, with everything.
        let Some(text) = text_of(&self.file)?.filter(|text| *text != known.text) else {
            return Ok(ByHand::Taken);
        };
        let written = fs::metadata(&self.file).and_then(|file| file.modified());
        let age = written.ok().and_then(|written| written.elapsed().ok());
        if age.is_some_and(|age| age < TIME_TO_WRITE) {
            return Ok(ByHand::NotFinished);
        }
        known.change_to(values_in(&text, &self.file)?, text);
        self.changed.notify_all();
        Ok(ByHand::Taken)
    }
}

fn rights_of(file: &Path) -> Option<Permissions> {
    fs::metadata(file).ok().map(|file| file.permissions())
}

fn text_of(file: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        text => text.map(Some).map_err(|error| format!("{}: {error}", file.display())),
    }
}

/// Not `lines`, which takes away the carriage return at the end of a value.
fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.strip_suffix('\n').unwrap_or(text).split('\n');
    lines.take(if text.is_empty() { 0 } else { usize::MAX })
}

fn is_setting(line: &str) -> bool {
    !line.trim().is_empty() && !line.starts_with(COMMENT)
}

/// The name and the value of a line. By hand, many people write `theme = red`: the spaces are then part of neither. A program writes no space before the
/// sign: what follows it is what the program gave, spaces included.
fn parts_of(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.split_once('=')?;
    let value = if name.ends_with(char::is_whitespace) { value.trim() } else { value };
    let name = name.trim();
    (!name.is_empty()).then_some((name, value))
}

/// The text with this setting in its line, or in a new one at the end. What else you wrote there stays, comments included.
fn with_setting(text: &str, name: &str, value: &str) -> String {
    let setting = format!("{name}={value}");
    let is_its_line =
        |line: &&str| is_setting(line) && parts_of(line).is_some_and(|(known, _)| known == name);
    let mut lines: Vec<&str> = lines_of(text).collect();
    match lines.iter().position(is_its_line) {
        Some(place) => lines[place] = &setting,
        None => lines.push(&setting),
    }
    lines.join("\n") + "\n"
}

fn values_in(text: &str, file: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    for (number, line) in (1..).zip(lines_of(text)).filter(|(_, line)| is_setting(line)) {
        let in_line = |fault: &str| format!("{}, line {number}: {fault}", file.display());
        let (name, value) = parts_of(line).ok_or_else(|| in_line("name=value"))?;
        if values.insert(name.to_owned(), value.to_owned()).is_some() {
            return Err(in_line(&format!("{name} is there twice")));
        }
    }
    Ok(values)
}

/// What the daemon does for each call that comes on the socket.
impl Capability for Settings {
    fn interface(&self) -> InterfaceId {
        SETTINGS
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        [SET, READ].into_iter().find(|method| method.ordinal == ordinal)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let params = call.params();
        let name = params.pointer(NAME).text()?;
        let setting = if call.method() == SET {
            let set = self.set(name, params.pointer(VALUE).text()?);
            set.map(|()| Setting::default()).map_err(ExceptionInfo::failed)?
        } else {
            self.read(name, params.get(VERSION), call.cancellation())
        };
        let results = call.results();
        let root = results.init_root(MESSAGE)?;
        results.set(root, VERSION, setting.version)?;
        Ok(results.set_text(root, VALUE, &setting.value)?)
    }
}

/// From another program: changes a setting.
pub fn set(daemon: &Caller, name: &str, value: &str) -> Result<(), ClientError> {
    daemon.service.call(SET, |params| {
        let root = params.init_root(MESSAGE)?;
        params.set_text(root, NAME, name)?;
        params.set_text(root, VALUE, value)
    })?;
    Ok(())
}

/// From another program: the setting, once its version is not `known_version`.
pub fn read(daemon: &Caller, name: &str, known_version: u64) -> Result<Setting, ClientError> {
    let answer = daemon.service.call(READ, |params| {
        let root = params.init_root(MESSAGE)?;
        params.set(root, VERSION, known_version)?;
        params.set_text(root, NAME, name)
    })?;
    answer.read(|results| {
        let value = results.pointer(VALUE).text()?.to_owned();
        Ok(Setting { version: results.get(VERSION), value })
    })
}

/// From another program: gives each new value to `see`, for ever. Give it a thread. When the daemon stops, `trouble` is told once, and the daemon is called
/// until it is back. Of two changes in the same millisecond, `see` may have the last one alone.
pub fn watch(
    socket: &Path,
    name: &str,
    mut see: impl FnMut(&str),
    mut trouble: impl FnMut(String),
) -> ! {
    let (mut last_value, mut is_away) = (None, false);
    loop {
        let ended = Caller::new(socket, Some(PATIENCE)).map(|daemon| {
            is_away = false;
            in_words(follow(&daemon, name, |value| {
                // A daemon that starts again tells the value again.
                if last_value.as_deref() != Some(value) {
                    see(value);
                    last_value = Some(value.to_owned());
                }
            }))
        });
        if !is_away {
            trouble(ended.unwrap_or_else(|reason| reason));
            is_away = true;
        }
        thread::sleep(PAUSE_BEFORE_CALLING_AGAIN);
    }
}

fn follow(daemon: &Caller, name: &str, mut see: impl FnMut(&str)) -> ClientError {
    let mut known_version = 0;
    loop {
        match read(daemon, name, known_version) {
            Err(error) => return error,
            Ok(setting) if setting.version == known_version => {}
            Ok(setting) => {
                see(&setting.value);
                known_version = setting.version;
            }
        }
    }
}
