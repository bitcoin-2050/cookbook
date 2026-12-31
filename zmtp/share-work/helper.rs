//! Helps: takes a file, works on it, and sends back the result. When the line is cut, the work goes on, and its result leaves at the next
//! call.

#![allow(dead_code, reason = "who gives the work takes nothing of it")]

use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::again::PAUSES;
use crate::giver::{check_ending, receive_file, send_file};
use crate::link::{Line, Link, LinkError};

/// In the command, the file to read and the file to write.
pub const IN: &str = "IN";
pub const OUT: &str = "OUT";
const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(10);
/// Who gives the work is started again, or its machine is, and we wait for it. After that, it is over.
const LONGEST_ABSENCE: Duration = Duration::from_secs(600);

/// Works until nothing is left, in `folder`, and says how many files it did. `work` is ours: the one that gives the files gives nothing
/// else. It reads the first file and writes the second one, or says why it could not.
pub fn help(
    line: &Line,
    address: &str,
    key_file: &Path,
    folder: &Path,
    work: impl Fn(&Path, &Path) -> Result<(), String> + Sync,
) -> Result<usize, Box<dyn Error>> {
    let mut helper = Helper { folder, work, finished: None, done: 0 };
    let mut giver = line.call(address, key_file)?;
    loop {
        match helper.work_for(&mut giver) {
            Ok(()) => return Ok(helper.done),
            Err(error) if !is_of_the_line(&*error) => return Err(error),
            Err(error) => (line.report)(format!("{address}: {error}, calling again")),
        }
        giver = call_again(line, address, key_file)?;
    }
}

fn is_of_the_line(error: &(dyn Error + 'static)) -> bool {
    error.downcast_ref::<LinkError>().is_some_and(LinkError::may_pass)
}

fn call_again(line: &Line, address: &str, key_file: &Path) -> Result<Link, LinkError> {
    let (started, mut pause) = (Instant::now(), None);
    loop {
        let next_pause = PAUSES.next(pause, Duration::ZERO);
        thread::sleep(next_pause);
        pause = Some(next_pause);
        match line.call(address, key_file) {
            Err(error) if error.may_pass() && started.elapsed() < LONGEST_ABSENCE => {}
            link_or_error => return link_or_error,
        }
    }
}

struct Helper<'folder, Work> {
    folder: &'folder Path,
    work: Work,
    /// A result that the giver did not say that it has.
    finished: Option<Finished>,
    done: usize,
}

struct Finished {
    id: Vec<u8>,
    place: Place,
}

impl<Work: Fn(&Path, &Path) -> Result<(), String> + Sync> Helper<'_, Work> {
    fn work_for(&mut self, giver: &mut Link) -> Result<(), Box<dyn Error>> {
        loop {
            if let Some(finished) = &self.finished {
                finished.send_to(giver)?;
                self.finished = None;
                self.done += 1;
            }
            giver.say(&[b"next"])?;
            let message = giver.hear()?.ok_or(LinkError::HungUp)?;
            match message.iter().map(Vec::as_slice).collect::<Vec<_>>().as_slice() {
                [b"file", id, ending, result_ending] => {
                    let (ending, result_ending) =
                        (read_ending(ending)?, read_ending(result_ending)?);
                    let place = Place::new(self.folder, &ending, &result_ending);
                    receive_file(giver, &place.input, u64::MAX)??;
                    match self.work_on(&place, giver) {
                        Ok(()) => self.finished = Some(Finished { id: id.to_vec(), place }),
                        Err(reason) => {
                            giver.say(&[b"failed", id, reason.as_bytes()])?;
                            expect_thanks(giver)?;
                        }
                    }
                }
                [b"over"] => {
                    giver.hang_up().ok(); // nothing is on its way any more
                    return Ok(());
                }
                _ => return Err(LinkError::NotTheOtherEnd.into()),
            }
        }
    }

    /// The giver may be cut off meanwhile: the work goes on, and nobody has to do it again.
    fn work_on(&self, place: &Place, giver: &mut Link) -> Result<(), String> {
        let worked = thread::scope(|scope| {
            let working = scope.spawn(|| (self.work)(&place.input, &place.output));
            let mut is_there = true;
            while !working.is_finished() {
                if is_there {
                    let heard = giver.hear_within(TIME_BETWEEN_LOOKS);
                    is_there = matches!(heard, Err(LinkError::NothingSaid));
                } else {
                    thread::sleep(TIME_BETWEEN_LOOKS);
                }
            }
            working.join()
        });
        worked.map_err(|_| "the work stopped in the middle".to_owned())??;
        match fs::metadata(&place.output) {
            Ok(_) => Ok(()),
            Err(error) => Err(format!("no result was written: {error}")),
        }
    }
}

impl Finished {
    /// The giver has it already when its thanks were lost on the way.
    fn send_to(&self, giver: &mut Link) -> Result<(), Box<dyn Error>> {
        giver.say(&[b"result", &self.id])?;
        let answer = giver.hear()?.ok_or(LinkError::HungUp)?;
        if answer == [b"send it"] {
            let output = &self.place.output;
            let file = File::open(output).map_err(|error| format!("{}: {error}", output.display()));
            send_file(&mut file?, giver)?;
            expect_thanks(giver)?;
        }
        Ok(())
    }
}

fn expect_thanks(giver: &mut Link) -> Result<(), LinkError> {
    let answer = giver.hear()?.ok_or(LinkError::HungUp)?;
    if answer == [b"thanks"] { Ok(()) } else { Err(LinkError::NotTheOtherEnd) }
}

fn read_ending(ending: &[u8]) -> Result<String, Box<dyn Error>> {
    let ending = str::from_utf8(ending)?;
    check_ending(ending)?;
    Ok(ending.to_owned())
}

/// A place of our own among the files that the system does not keep. The other accounts do not look at the photos in it, and two helpers of
/// one machine have one each.
pub struct OwnFolder {
    pub path: PathBuf,
    /// Locked for as long as the program is there.
    in_use: Option<File>,
}

const FOLDER_NAME: &str = "share-work-";
const IN_USE: &str = "in-use";

impl OwnFolder {
    pub fn new(place: &Path) -> Result<Self, Box<dyn Error>> {
        remove_what_stopped_programs_left(place);
        let path = place.join(format!("{FOLDER_NAME}{}", std::process::id()));
        let named = |error: std::io::Error| format!("{}: {error}", path.display());
        let mut options = fs::DirBuilder::new();
        options.recursive(false); // one that is there already belongs to somebody else
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut options, 0o700);
        options.create(&path).map_err(named)?;
        let in_use = File::create_new(path.join(IN_USE)).map_err(named)?;
        in_use.lock().map_err(named)?;
        Ok(Self { path, in_use: Some(in_use) })
    }
}

impl Drop for OwnFolder {
    fn drop(&mut self) {
        drop(self.in_use.take()); // Windows keeps a folder that has an open file in it
        fs::remove_dir_all(&self.path).ok(); // the next program removes what stays
    }
}

/// `Ctrl-C` leaves the film that was being worked on. The lock of its program is gone, and those of other accounts are closed to us. A folder that seems to be
/// in use, and is not, stays for the next program that starts.
fn remove_what_stopped_programs_left(place: &Path) {
    let folders = fs::read_dir(place).into_iter().flatten().flatten().map(|entry| entry.path());
    for folder in folders {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let is_ours = name.strip_prefix(FOLDER_NAME).is_some_and(|id| id.parse::<u32>().is_ok());
        let is_free = || File::open(folder.join(IN_USE)).is_ok_and(|file| file.try_lock().is_ok());
        if is_ours && is_free() {
            fs::remove_dir_all(&folder).ok(); // another program that starts may be faster
        }
    }
}

/// The two files of one work. They go away with it.
struct Place {
    input: PathBuf,
    output: PathBuf,
}

impl Place {
    fn new(folder: &Path, input_ending: &str, output_ending: &str) -> Self {
        let named = |name: &str, ending: &str| match ending {
            "" => folder.join(name),
            _ => folder.join(format!("{name}.{ending}")),
        };
        Self { input: named("in", input_ending), output: named("out", output_ending) }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        for file in [&self.input, &self.output] {
            fs::remove_file(file).ok(); // the work may have left none
        }
    }
}

/// Runs a command, where `IN` and `OUT` are the two files.
pub fn run(command: &[&str], input: &Path, output: &Path) -> Result<(), String> {
    let (program, arguments) = command.split_first().ok_or("give a command")?;
    let (input, output) = (with_slashes(input), with_slashes(output));
    let arguments = arguments.iter().map(|argument| with_the_files(argument, &input, &output));
    let ended = Command::new(program).args(arguments).stdin(Stdio::null()).status();
    match ended {
        Ok(ended) if ended.success() => Ok(()),
        Ok(ended) if input.contains(' ') && has_bare_words(command) => {
            let advice = "a path has a space here, write \"IN\" and \"OUT\" between quotes";
            Err(format!("{program}: {ended}: {advice}"))
        }
        Ok(ended) => Err(format!("{program}: {ended}")),
        Err(error) => Err(format!("{program}: {error}")),
    }
}

/// `IN` and `OUT` are the files where they are words of their own, and not in `INFO` or in `/home/MARTIN`.
pub fn with_the_files(argument: &str, input: &str, output: &str) -> String {
    let (mut written, mut word) = (String::new(), String::new());
    for letter in argument.chars().map(Some).chain([None]) {
        match letter {
            Some(letter) if letter.is_alphanumeric() || letter == '_' => word.push(letter),
            _ => {
                written += match word.as_str() {
                    IN => input,
                    OUT => output,
                    other => other,
                };
                word.clear();
                written.extend(letter);
            }
        }
    }
    written
}

/// Whether `IN` or `OUT` is without quotes in a command for a shell, that would cut `C:/Users/Ana Lee/in.jpg` in two.
fn has_bare_words(command: &[&str]) -> bool {
    let is_bare = |word: &str| matches!(word.trim_start_matches(['<', '>']), IN | OUT);
    let has_one = |argument: &&str| argument.contains(' ') && argument.split(' ').any(is_bare);
    command.iter().any(has_one)
}

/// The `\` of Windows has a meaning for a shell, and its programs take `/` too.
fn with_slashes(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) { path.replace('\\', "/") } else { path.into_owned() }
}
