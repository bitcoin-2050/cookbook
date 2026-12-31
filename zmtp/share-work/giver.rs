//! Holds the work: a folder of files, each to be worked on by one of the machines that come and help.

#![allow(dead_code, reason = "a helper takes a part of it")]

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::link::{Line, Link, LinkError, Report};
use crate::whole_file::{create_beside, open_ours, remove_unfinished};

use crate::held_file;

pub const PIECE_BYTES: usize = 256 * 1024;
const LARGEST_MESSAGE_BYTES: usize = PIECE_BYTES + 1024;
/// A helper that is silent for so long is lost, and its file goes to another.
const LONGEST_SILENCE: Duration = Duration::from_secs(30);
/// Of a large film, much waits in the systems while a slow line takes it.
const LONGEST_DELAY: Duration = Duration::from_secs(600);
/// How long a thread that has no file to give waits before it looks whether its helper is still there.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);
/// At the end, for the helpers to hear that it is over.
const TIME_TO_SAY_GOODBYE: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });
/// A file that fails so many times is at fault, and not the machines.
const MOST_TRIES: u32 = 3;
/// In the folder of the results, a line for each one that came: what it was made from, then the name of the file. The last line of a name counts.
const NOTES: &str = ".share-work";
/// No result takes more: a helper that goes mad does not fill the disk.
const LARGEST_RESULT_BYTES: u64 = 20_000_000_000;

pub fn line(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_MESSAGE_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "share-work 1", largest_bytes, longest_silence, longest_delay, report }
}

struct Job {
    name: String,
    /// What the helpers call it. It stays the same when this program starts again: a result that was on its way still finds its place.
    id: Vec<u8>,
    tries: u32,
    state: State,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Waiting,
    /// A helper has it. The number is that of this turn: the same file may have been given before.
    Given(u64),
    Done,
    /// It failed everywhere, and this is the last reason.
    Failed(String),
}

#[derive(Default)]
struct Work {
    jobs: Vec<Job>,
    /// The places of those that wait, and of some that another helper has done meanwhile.
    queue: VecDeque<usize>,
    turns: u64,
    helpers: usize,
}

impl Work {
    fn is_over(&self) -> bool {
        self.jobs.iter().all(|job| matches!(job.state, State::Done | State::Failed(_)))
    }

    /// Behind the others, unless it was tried too many times.
    fn try_again(&mut self, place: usize, reason: String) {
        let job = &mut self.jobs[place];
        job.tries += 1;
        if job.tries < MOST_TRIES {
            job.state = State::Waiting;
            self.queue.push_back(place);
        } else {
            job.state = State::Failed(reason);
        }
    }
}

pub struct Folder {
    /// The folders and the links that are there too: nobody works on them.
    pub aside: Vec<String>,
    /// The files whose name starts with a dot, that a system or a program keeps for itself. Nobody works on them either.
    pub hidden: Vec<String>,
    files: PathBuf,
    results: PathBuf,
    /// The kind of the results, `webp` for example.
    ending: String,
    work: Mutex<Work>,
    /// Something came back, done or not, or a helper left.
    changed: Condvar,
}

/// How it ended.
#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub done: usize,
    pub failed: BTreeMap<String, String>,
}

/// Gives the files to the helpers whose key is in `keys`, and comes back once all are done.
pub fn share(
    line: &Line,
    listener: TcpListener,
    keys: &Path,
    folder: Folder,
) -> Result<Summary, Box<dyn Error>> {
    let folder = Arc::new(folder);
    let (given, keys, line) = (Arc::clone(&folder), keys.to_owned(), line.clone());
    thread::spawn(move || {
        let report = Arc::clone(&line.report);
        line.serve(&listener, &keys, move |name, helper| {
            given.lock()?.helpers += 1;
            let ended = given.work_with(name, helper, &report);
            given.lock()?.helpers -= 1;
            given.changed.notify_all();
            ended
        })
    });
    folder.wait()
}

impl Folder {
    /// Every file of `files` that has no result yet: a work that was stopped goes on where it was.
    pub fn open(files: &Path, results: &Path, ending: &str) -> Result<Self, Box<dyn Error>> {
        check_ending(ending)?;
        fs::create_dir_all(results).map_err(|error| format!("{}: {error}", results.display()))?;
        if fs::canonicalize(files).ok() == fs::canonicalize(results).ok() {
            // They would be new files to work on, the next time.
            return Err(format!("{}: the results go in another folder", results.display()).into());
        }
        let (mut jobs, mut aside, mut hidden) = (Vec::new(), Vec::new(), Vec::new());
        let listed =
            fs::read_dir(files).map_err(|error| format!("{}: {error}", files.display()))?;
        for entry in listed {
            let entry = entry?;
            let name = entry.file_name().into_string();
            let name = name.map_err(|name| format!("{}: not in UTF-8", name.display()))?;
            if name.starts_with('.') {
                hidden.push(name);
            } else if entry.file_type()?.is_file() {
                let id = version_of(&name, &entry.metadata()?);
                jobs.push(Job { name, id, tries: 0, state: State::Waiting });
            } else {
                aside.push(name);
            }
        }
        jobs.sort_by(|one, other| one.name.cmp(&other.name));
        aside.sort_unstable();
        hidden.sort_unstable();
        let mut folder = Self {
            aside,
            hidden,
            files: files.to_owned(),
            results: results.to_owned(),
            ending: ending.to_owned(),
            work: Mutex::default(),
            changed: Condvar::new(),
        };
        folder.remove_what_is_unfinished(&jobs)?;
        let notes = folder.notes()?;
        jobs.retain(|job| !folder.has_result_of(job, &notes));
        folder.work =
            Mutex::new(Work { queue: (0..jobs.len()).collect(), jobs, ..Work::default() });
        Ok(folder)
    }

    pub fn left(&self) -> Result<usize, Box<dyn Error>> {
        Ok(self.lock()?.queue.len())
    }

    /// `photo-1.jpg.webp` for `photo-1.jpg`: two files that differ by their ending alone have two results.
    fn result_of(&self, name: &str) -> PathBuf {
        self.results.join(format!("{name}.{}", self.ending))
    }

    /// The dates do not say it all: a photo of last year may take the place of one of today, and a file may change while it is worked on. Without a
    /// note, a result that is older than its file was made from the one before.
    fn has_result_of(&self, job: &Job, notes: &HashMap<String, String>) -> bool {
        let written = |path: &Path| fs::metadata(path).and_then(|file| file.modified()).ok();
        let Some(result) = written(&self.result_of(&job.name)) else { return false };
        match notes.get(&in_one_line(&job.name)) {
            Some(made_from) => *made_from == in_digits(&job.id),
            None => Some(result) >= written(&self.files.join(&job.name)),
        }
    }

    /// What each result was made from. A line that a power cut left unfinished says nothing: that file is done again.
    fn notes(&self) -> Result<HashMap<String, String>, Box<dyn Error>> {
        let path = self.results.join(NOTES);
        let notes = match fs::read(&path) {
            Ok(notes) => notes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(HashMap::new()),
            Err(error) => return Err(format!("{}: {error}", path.display()).into()),
        };
        let notes = String::from_utf8_lossy(&notes);
        let noted = notes.lines().filter_map(|line| line.split_once(' '));
        Ok(noted.map(|(id, name)| (name.to_owned(), id.to_owned())).collect())
    }

    fn note(&self, name: &str, id: &[u8]) -> Result<(), String> {
        let path = self.results.join(NOTES);
        // In front, the end of a line that a power cut may have left unfinished.
        let line = format!("\n{} {}\n", in_digits(id), in_one_line(name));
        let noted = open_ours(&path, OpenOptions::new().append(true)).and_then(|mut notes| {
            notes.write_all(line.as_bytes())?;
            notes.sync_all()
        });
        noted.map_err(|error: io::Error| format!("{}: {error}", path.display()))
    }

    /// The file as it is now. `None` when it is there no more.
    fn version_now(&self, name: &str) -> Option<Vec<u8>> {
        fs::metadata(self.files.join(name)).ok().map(|file| version_of(name, &file))
    }

    /// Left by a program that was stopped. Nothing else is touched.
    fn remove_what_is_unfinished(&self, jobs: &[Job]) -> Result<(), Box<dyn Error>> {
        let ours: HashSet<String> =
            jobs.iter().map(|job| format!("{}.{}", job.name, self.ending)).collect();
        let mut left = HashSet::new();
        for entry in fs::read_dir(&self.results)? {
            // `photo-1.jpg.webp.0f3c5a7e9b1d2468.unfinished`, the name that a result has until all of it is there.
            let name = entry?.file_name().to_string_lossy().into_owned();
            let result = name.strip_suffix(".unfinished").and_then(|rest| rest.rsplit_once('.'));
            left.extend(result.and_then(|(result, _)| ours.get(result)));
        }
        for result in left {
            remove_unfinished(&self.results.join(result))?;
        }
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Work>, Box<dyn Error>> {
        self.work.lock().map_err(|_| "a thread stopped".into())
    }

    /// Answers one helper, until it says goodbye or is cut off. It may come back with a result, even that of another turn.
    fn work_with(
        &self,
        name: &str,
        helper: &mut Link,
        report: &Report,
    ) -> Result<(), Box<dyn Error>> {
        let mut turn = None;
        while let Some(message) = helper.hear()? {
            match message.iter().map(Vec::as_slice).collect::<Vec<_>>().as_slice() {
                [b"next"] => turn = self.give_next(helper, report)?,
                [b"failed", _, reason] => {
                    let reason = String::from_utf8_lossy(reason).into_owned();
                    if let Some(Turn { place, number, .. }) = &turn {
                        let file = self.fail(*place, *number, reason.clone())?;
                        report(format!("{name}: {file} failed: {reason}"));
                    }
                    helper.say(&[b"thanks"])?;
                }
                [b"result", id] => {
                    if let Some(said) = self.take_result(id, helper)? {
                        report(format!("{name}: {said}"));
                    }
                    helper.say(&[b"thanks"])?;
                }
                _ => return Err("this is not a helper".into()),
            }
        }
        drop(turn);
        Ok(())
    }

    /// Sends the next file, once there is one: that of another helper may come back.
    fn give_next(
        &self,
        helper: &mut Link,
        report: &Report,
    ) -> Result<Option<Turn<'_>>, Box<dyn Error>> {
        loop {
            let Some((mut turn, name)) = self.next_job(helper)? else {
                helper.say(&[b"over"])?;
                return Ok(None);
            };
            let path = self.files.join(&name);
            let mut file = match self.check_that_it_can_be_done(&path, &name) {
                Ok(file) => file,
                Err(reason) => {
                    // No machine can do anything about it, and the others do not wait behind it.
                    self.fail_for_good(turn.place, reason.clone())?;
                    report(format!("{name} failed: {reason}"));
                    continue;
                }
            };
            // It may have changed since the folder was read: what comes back is the result of what leaves now.
            turn.id = version_of(&name, &file.metadata()?);
            self.lock()?.jobs[turn.place].id.clone_from(&turn.id);
            // Many programs look at the ending of a file. The rest of its name stays here.
            let ending = path.extension().and_then(|ending| ending.to_str());
            let ending = ending.filter(|ending| check_ending(ending).is_ok()).unwrap_or_default();
            helper.say(&[b"file", &turn.id, ending.as_bytes(), self.ending.as_bytes()])?;
            send_file(&mut file, helper)?;
            return Ok(Some(turn));
        }
    }

    /// Before an hour of work, and not after it: can it be read, and can its result be written?
    fn check_that_it_can_be_done(&self, path: &Path, name: &str) -> Result<File, String> {
        let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let result = self.result_of(name);
        let written = create_beside(&result, None).and_then(|(unfinished, written)| {
            drop(written);
            fs::remove_file(unfinished)
        });
        written.map_err(|error| format!("{}: {error}", result.display()))?;
        Ok(file)
    }

    /// `None` when nothing is left.
    fn next_job(&self, helper: &Link) -> Result<Option<(Turn<'_>, String)>, Box<dyn Error>> {
        let mut work = self.lock()?;
        loop {
            while let Some(place) = work.queue.pop_front() {
                if work.jobs[place].state == State::Waiting {
                    work.turns += 1;
                    let number = work.turns;
                    let job = &mut work.jobs[place];
                    job.state = State::Given(number);
                    let turn = Turn { folder: self, place, number, id: job.id.clone() };
                    return Ok(Some((turn, job.name.clone())));
                }
            }
            if work.is_over() {
                return Ok(None);
            }
            let waited = self.changed.wait_timeout(work, TIME_BETWEEN_LOOKS);
            drop(waited.map_err(|_| "a thread stopped")?);
            helper.speaker().still_here()?; // the others do not wait for this one to hear it
            work = self.lock()?;
        }
    }

    /// The result of a helper. Somebody else may have brought it already, and then it is not sent. What cannot be written here is a
    /// failure of this file; the outer error is that of the line. Gives a line for the report.
    fn take_result(&self, id: &[u8], helper: &mut Link) -> Result<Option<String>, Box<dyn Error>> {
        let (place, name) = {
            let work = self.lock()?;
            let is_wanted = |job: &Job| job.id == id && job.state != State::Done;
            let Some(place) = work.jobs.iter().position(is_wanted) else {
                return Ok(None);
            };
            (place, work.jobs[place].name.clone())
        };
        helper.say(&[b"send it"])?;
        let kept = receive_file(helper, &self.result_of(&name), LARGEST_RESULT_BYTES);
        match kept?.and_then(|()| self.note(&name, id)) {
            Ok(()) if self.version_now(&name).is_some_and(|now| now != id) => {
                self.give_again(place, "it changes each time that somebody works on it")?;
                Ok(Some(format!("{name} changed meanwhile: once more")))
            }
            Ok(()) => {
                self.set(place, State::Done)?;
                Ok(Some(format!("{name} is done")))
            }
            Err(reason) => {
                self.fail_for_good(place, reason.clone())?;
                Ok(Some(format!("{name} failed: {reason}")))
            }
        }
    }

    /// What is done stays done: of two helpers with the same result, the second one may fail.
    fn set(&self, place: usize, state: State) -> Result<(), Box<dyn Error>> {
        let mut work = self.lock()?;
        if work.jobs[place].state != State::Done {
            work.jobs[place].state = state;
        }
        self.changed.notify_all();
        Ok(())
    }

    fn fail_for_good(&self, place: usize, reason: String) -> Result<(), Box<dyn Error>> {
        self.set(place, State::Failed(reason))
    }

    /// The command of a helper failed on this file. Another one may do better. Gives the name of the file.
    fn fail(&self, place: usize, turn: u64, reason: String) -> Result<String, Box<dyn Error>> {
        let mut work = self.lock()?;
        let job = &mut work.jobs[place];
        let name = job.name.clone();
        if job.state == State::Given(turn) {
            work.try_again(place, reason);
        }
        self.changed.notify_all();
        Ok(name)
    }

    /// The result that came is that of a file that has changed since.
    fn give_again(&self, place: usize, reason: &str) -> Result<(), Box<dyn Error>> {
        self.lock()?.try_again(place, reason.to_owned());
        self.changed.notify_all();
        Ok(())
    }

    /// Waits until nothing is left, and until the helpers know it.
    fn wait(&self) -> Result<Summary, Box<dyn Error>> {
        let mut work = self.lock()?;
        while !work.is_over() {
            work = self.changed.wait(work).map_err(|_| "a thread stopped")?;
        }
        let end = Instant::now() + TIME_TO_SAY_GOODBYE;
        while work.helpers > 0 && Instant::now() < end {
            let left = end.saturating_duration_since(Instant::now());
            work = self.changed.wait_timeout(work, left).map_err(|_| "a thread stopped")?.0;
        }
        let mut summary = Summary { done: 0, failed: BTreeMap::new() };
        // The list stays: a helper on a slow line may still bring what another one brought.
        for Job { name, state, .. } in &work.jobs {
            match state {
                State::Failed(reason) => _ = summary.failed.insert(name.clone(), reason.clone()),
                _ => summary.done += 1,
            }
        }
        Ok(summary)
    }
}

/// A file that a helper has. If the helper leaves without a result, it goes to another.
struct Turn<'folder> {
    folder: &'folder Folder,
    place: usize,
    number: u64,
    id: Vec<u8>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let Ok(mut work) = self.folder.lock() else { return };
        if work.jobs.get(self.place).is_some_and(|job| job.state == State::Given(self.number)) {
            work.jobs[self.place].state = State::Waiting;
            // Behind the others: this helper may be back soon, with the result.
            work.queue.push_back(self.place);
            self.folder.changed.notify_all();
        }
    }
}

/// Another size or another date is another file.
fn version_of(name: &str, file: &Metadata) -> Vec<u8> {
    let version = format!("{name}\n{}\n{:?}", file.len(), file.modified().ok());
    Sha256::digest(version).to_vec()
}

fn in_digits(id: &[u8]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The name of a file may have an end of line in it.
fn in_one_line(name: &str) -> String {
    name.escape_debug().to_string()
}

pub fn send_file(file: &mut File, link: &Link) -> Result<(), Box<dyn Error>> {
    loop {
        let mut piece = Vec::new();
        file.take(PIECE_BYTES as u64).read_to_end(&mut piece)?;
        if piece.is_empty() {
            return Ok(link.say(&[b"end"])?);
        }
        link.say(&[b"piece", &piece])?;
    }
}

/// Writes what comes under another name, down to the disk, then gives the file its own: it is there once all of it is. The outer error is that of
/// the line. The inner one is that of this machine, once all of the file has come: the line is ready for the next one.
pub fn receive_file(
    link: &mut Link,
    path: &Path,
    most_bytes: u64,
) -> Result<Result<(), String>, LinkError> {
    let named = |error: std::io::Error| format!("{}: {error}", path.display());
    let (unfinished, file) = match create_beside(path, None) {
        Ok((unfinished, file)) => (Some(unfinished), Ok(file)),
        Err(error) => (None, Err(named(error))),
    };
    let written = write_what_comes(link, file, most_bytes, named);
    let Some(unfinished) = unfinished else { return written };
    let kept = written
        .map(|written| written.and_then(|()| held_file::rename(&unfinished, path).map_err(named)));
    if !matches!(kept, Ok(Ok(()))) {
        fs::remove_file(&unfinished).ok(); // it may have its name already: what matters is the first error
    }
    kept
}

fn write_what_comes(
    link: &mut Link,
    mut kept: Result<File, String>,
    mut left_bytes: u64,
    named: impl Fn(std::io::Error) -> String,
) -> Result<Result<(), String>, LinkError> {
    loop {
        let message = link.hear()?.ok_or(LinkError::Cut)?;
        match message.iter().map(Vec::as_slice).collect::<Vec<_>>().as_slice() {
            [b"piece", piece] => {
                let bytes = piece.len() as u64;
                kept = kept.and_then(|mut file| {
                    left_bytes = left_bytes.checked_sub(bytes).ok_or("this file is too large")?;
                    file.write_all(piece).map_err(&named)?;
                    Ok(file)
                });
            }
            [b"end"] => return Ok(kept.and_then(|file| file.sync_all().map_err(&named))),
            _ => return Err(LinkError::NotTheOtherEnd),
        }
    }
}

/// It becomes a part of a name, on this machine and on the others.
pub fn check_ending(ending: &str) -> Result<(), String> {
    let is_good = ending.len() <= 16 && ending.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if is_good { Ok(()) } else { Err(format!("{ending:?}: an ending has letters and digits")) }
}
