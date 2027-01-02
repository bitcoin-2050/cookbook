//! Plays a script: shows each command, then what it says, one after the other or side by side, and leaves nothing behind.

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::io::{self, BufRead as _, BufReader, PipeReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::script::{Act, Hole, Script, Stays};
use crate::shell::{leaves_something_at_work, read};
use crate::workshop::Built;

/// A command that takes longer has no end: its page is wrong, or the computer is stuck.
const LONGEST_COMMAND: Duration = Duration::from_secs(120);
/// The longest wait for the first words of a program that stays.
const LONGEST_START: Duration = Duration::from_secs(100);
/// For a program that does not say when it is ready.
const TIME_TO_BE_READY: Duration = Duration::from_secs(1);
/// A program has ended, and what it said is not all read yet: on a busy computer, whoever reads it comes late.
const LONGEST_READING: Duration = Duration::from_secs(30);
/// The programs that stay say their last words within this time.
const LAST_WORDS: Duration = Duration::from_millis(600);
const BETWEEN_TWO_LOOKS: Duration = Duration::from_millis(20);
/// Somebody reads the screen before they type: a program that waits for another one has the time to find it.
const BEFORE_A_LINE: Duration = Duration::from_millis(1200);
/// In the place of a line: somebody waits, and types nothing.
const A_PAUSE: &str = "…";

/// An answer of more lines than this is cut: its first lines are shown, then its last ones.
const MOST_LINES: usize = 30;
const FIRST_LINES: usize = 12;
const LAST_LINES: usize = 2;
/// A line longer than this fills the screen by itself.
const MOST_LETTERS: usize = 400;

/// Where the play is shown. Several programs speak at once: each line goes there in one piece.
#[derive(Clone)]
pub struct Screen(Arc<Mutex<dyn io::Write + Send>>);

impl Screen {
    pub fn new(place: impl io::Write + Send + 'static) -> Self {
        Self(Arc::new(Mutex::new(place)))
    }

    fn show(&self, text: &str) {
        let mut place = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Whoever reads it may stop at the first lines, as `head` does: the play goes to its end, and cleans.
        let _ = writeln!(place, "{text}");
    }

    fn show_what_is_typed(&self, typed: &[String]) {
        if !typed.is_empty() {
            let lines: Vec<&str> =
                typed.iter().map(String::as_str).filter(|line| *line != A_PAUSE).collect();
            self.show(&format!("  (and somebody types: {})", lines.join(", then ")));
        }
    }
}

/// The folder of the play that stands for the one of the account: what a program remembers of a key goes away with it.
pub const OF_THE_ACCOUNT: &str = "of-the-account";

pub struct Stage<'play> {
    screen: Screen,
    folder: &'play Path,
    built: &'play Built,
    /// Where the commands look for the programs, and what these keep for the account of somebody.
    environment: BTreeMap<&'static str, OsString>,
    shell: PathBuf,
    staying: Vec<Staying>,
    /// Those that listen to what a command left at work behind it, with `&`.
    listening: Vec<Listener>,
}

/// Types what somebody types, then holds the keyboard.
type Keyboard = JoinHandle<ChildStdin>;
type Listener = JoinHandle<io::Result<String>>;

/// A program that runs beside the others.
struct Staying {
    child: Child,
    /// Held as long as the program: one whose keyboard is gone thinks that somebody has left.
    _keyboard: Option<Keyboard>,
    heard: Arc<Heard>,
    /// Shows what it says; over once the program and its children have closed their output.
    listener: JoinHandle<()>,
}

/// What a program that stays has said until now.
#[derive(Default)]
struct Heard {
    text: Mutex<String>,
    has_said_more: Condvar,
}

impl Heard {
    fn text(&self) -> MutexGuard<'_, String> {
        self.text.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<'play> Stage<'play> {
    pub fn new(
        screen: Screen,
        folder: &'play Path,
        built: &'play Built,
    ) -> Result<Self, Box<dyn Error>> {
        let programs = built.values().filter_map(|program| program.parent());
        let mut path: Vec<PathBuf> = programs.map(Path::to_owned).collect();
        path.dedup();
        path.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
        let of_the_account = folder.join(OF_THE_ACCOUNT);
        let environment = BTreeMap::from([
            ("PATH", env::join_paths(path)?),
            ("XDG_STATE_HOME", of_the_account.clone().into()),
            ("CURL_HOME", of_the_account.clone().into()),
            ("LOCALAPPDATA", of_the_account.clone().into()),
            ("PROGRAMDATA", of_the_account.into()),
        ]);
        Ok(Self {
            screen,
            folder,
            built,
            environment,
            shell: shell()?,
            staying: vec![],
            listening: vec![],
        })
    }

    /// Plays every command. One that is refused ends with an error, and the play goes on: this is often what there is to see.
    pub fn play(&mut self, script: &Script) -> Result<(), Box<dyn Error>> {
        let mut answers: Vec<(String, String)> = vec![];
        for act in &script.acts {
            let act = Act {
                command: without_holes(&act.command, &script.holes, &answers),
                ..act.clone()
            };
            if let Some(stays) = &act.stays {
                self.start(&act, stays)?;
            } else {
                let answer = self.run(&act)?;
                answers.push((act.command, answer));
            }
        }
        for listener in std::mem::take(&mut self.listening) {
            wait_until(LONGEST_COMMAND, || listener.is_finished());
        }
        thread::sleep(LAST_WORDS);
        Ok(())
    }

    /// Runs a command to its end, and gives back what it said.
    fn run(&mut self, act: &Act) -> Result<String, Box<dyn Error>> {
        self.screen.show(&format!("\n$ {}", act.command.replace('\n', "\n> ")));
        self.screen.show_what_is_typed(&act.typed);
        let mut command = Command::new(&self.shell);
        command.args(["-c", &act.command]);
        // Nobody holds the keyboard: it goes once the last line is typed, and the program knows that this is all.
        let (mut child, output, _) = self.spawn(command, &act.typed)?;
        let screen = self.screen.clone();
        let listener: Listener = thread::spawn(move || shown_answer(&screen, output));

        let mut status = None;
        wait_until(LONGEST_COMMAND, || {
            status = child.try_wait().ok().flatten();
            status.is_some()
        });
        let Some(status) = status else {
            child.kill()?;
            child.wait()?;
            return Err(format!("`{}` does not end", act.command).into());
        };
        // What it left at work, with `&`, may speak for longer: the next command does not wait for that.
        let is_over = !leaves_something_at_work(&act.command);
        let longest = if is_over { LONGEST_READING } else { LAST_WORDS };
        wait_until(longest, || listener.is_finished());
        if !listener.is_finished() {
            self.listening.push(listener);
            return Ok(String::new());
        }
        let answer = listener.join().map_err(|_| "what the program said is lost")??;
        if let Some(code) = status.code().filter(|code| *code != 0) {
            self.screen.show(&format!("(it ends with {code}, that a script sees)"));
        }
        // Those that stay may have something to say of it.
        thread::sleep(BETWEEN_TWO_LOOKS * 5);
        Ok(answer)
    }

    /// Starts a program that stays, and waits until it is ready.
    fn start(&mut self, act: &Act, stays: &Stays) -> Result<(), Box<dyn Error>> {
        let number = self.staying.len() + 1;
        self.screen.show(&format!(
            "\n$ {}\n  (it stays, as in another terminal: its lines start with [{number}])",
            act.command
        ));
        self.screen.show_what_is_typed(&act.typed);
        let words = read(&act.command).words;
        let (program, arguments) = words.split_first().ok_or("a command without a word")?;
        let mut command =
            Command::new(self.built.get(program).map_or(Path::new(program), PathBuf::as_path));
        command.args(arguments);
        let (child, output, keyboard) = self.spawn(command, &act.typed)?;
        let heard = Arc::new(Heard::default());
        let its_words = Arc::clone(&heard);
        let screen = self.screen.clone();
        let listener = thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                screen.show(&format!("[{number}] {line}"));
                its_words.text().push_str(&[&line, "\n"].concat());
                its_words.has_said_more.notify_all();
            }
        });
        self.staying.push(Staying { child, _keyboard: keyboard, heard, listener });
        self.wait_for(number - 1, &stays.until, &act.command)
    }

    fn wait_for(&mut self, index: usize, words: &str, command: &str) -> Result<(), Box<dyn Error>> {
        let staying = &mut self.staying[index];
        let ended = || format!("`{command}` ended before it was ready: it says why above");
        if words.is_empty() {
            thread::sleep(TIME_TO_BE_READY);
            // Another program had its port, for example: those that come next would speak to that one.
            if staying.child.try_wait()?.is_some() {
                wait_until(LONGEST_READING, || staying.listener.is_finished());
                return Err(ended().into());
            }
            return Ok(());
        }
        let start = Instant::now();
        while start.elapsed() < LONGEST_START {
            let text = staying.heard.text();
            let (text, _) = staying
                .heard
                .has_said_more
                .wait_timeout_while(text, BETWEEN_TWO_LOOKS, |text| !text.contains(words))
                .unwrap_or_else(PoisonError::into_inner);
            if text.contains(words) {
                return Ok(());
            }
            drop(text);
            if staying.child.try_wait()?.is_some() {
                // Its last words may still be on their way to the screen.
                wait_until(LONGEST_READING, || staying.listener.is_finished());
                if staying.heard.text().contains(words) {
                    return Ok(());
                }
                return Err(ended().into());
            }
        }
        Err(format!("`{command}` never said \"{words}\"").into())
    }

    /// Starts a command in the folder of the play. What it says on both outputs comes in one, in its order.
    fn spawn(
        &self,
        mut command: Command,
        typed: &[String],
    ) -> Result<(Child, PipeReader, Option<Keyboard>), Box<dyn Error>> {
        let (output, input_of_the_child) = io::pipe()?;
        command.current_dir(self.folder).envs(&self.environment);
        command.stdout(input_of_the_child.try_clone()?).stderr(input_of_the_child);
        command.stdin(if typed.is_empty() { Stdio::null() } else { Stdio::piped() });
        let name = command.get_program().to_string_lossy().into_owned();
        let mut child = command.spawn().map_err(|error| format!("{name}: {error}"))?;
        let keyboard = child.stdin.take().map(|mut keyboard| {
            let lines = typed.to_vec();
            thread::spawn(move || {
                for line in lines {
                    thread::sleep(BEFORE_A_LINE);
                    if line == A_PAUSE {
                        continue;
                    }
                    // A program may end before it has read them all: nobody is there to read the next ones.
                    let _ = writeln!(keyboard, "{line}");
                }
                thread::sleep(BEFORE_A_LINE);
                keyboard
            })
        });
        Ok((child, output, keyboard))
    }
}

/// Those that stay are stopped, whatever happened.
impl Drop for Stage<'_> {
    fn drop(&mut self) {
        // The last one first: it may call one that was there before it.
        for staying in self.staying.iter_mut().rev() {
            // One that has ended already cannot be stopped again.
            let _ = staying.child.kill();
            let _ = staying.child.wait();
        }
    }
}

/// Shows what a command says as it comes, the middle of a long answer left out, and gives it back whole.
fn shown_answer(screen: &Screen, output: PipeReader) -> io::Result<String> {
    let mut output = BufReader::new(output);
    let mut answer = String::new();
    let mut after_the_first: Vec<String> = vec![];
    let mut count = 0;
    loop {
        let mut line = vec![];
        if output.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&line).into_owned();
        answer.push_str(&line);
        count += 1;
        if count <= FIRST_LINES {
            screen.show(&shortened(line.trim_end()));
        } else {
            after_the_first.push(line);
        }
    }
    let left_out = if count > MOST_LINES { after_the_first.len() - LAST_LINES } else { 0 };
    if left_out > 0 {
        let lines = if left_out == 1 { "line" } else { "lines" };
        screen.show(&format!("… {left_out} {lines} more …"));
    }
    for line in &after_the_first[left_out..] {
        screen.show(&shortened(line.trim_end()));
    }
    Ok(answer)
}

/// The command, where each hole has the first word of the last line that another command said.
fn without_holes(command: &str, holes: &[Hole], answers: &[(String, String)]) -> String {
    let mut filled = command.to_owned();
    for hole in holes {
        let of_this_one =
            answers.iter().rev().find(|(said_by, _)| said_by.starts_with(&hole.filled_by));
        let last_line = of_this_one.and_then(|(_, answer)| answer.lines().last());
        let word = last_line.and_then(|line| line.split_whitespace().next()).unwrap_or_default();
        filled = filled.replace(&hole.mark, word);
    }
    filled
}

/// Looks again and again until it is so, or until this time has passed.
fn wait_until(longest: Duration, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() && start.elapsed() < longest {
        thread::sleep(BETWEEN_TWO_LOOKS);
    }
}

fn shortened(line: &str) -> String {
    match line.char_indices().nth(MOST_LETTERS) {
        Some((end, _)) => [&line[..end], "…"].concat(),
        None => line.to_owned(),
    }
}

/// The shell of the pages: `sh`, that Git brings on Windows.
fn shell() -> Result<PathBuf, Box<dyn Error>> {
    if !cfg!(windows) {
        return Ok(PathBuf::from("sh"));
    }
    if is_on_this_computer("sh") {
        return Ok(PathBuf::from("sh"));
    }
    let its_programs = Command::new("git").arg("--exec-path").output();
    let its_programs =
        its_programs.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let beside_git = its_programs.ok().and_then(|folder| {
        let root = Path::new(&folder).ancestors().nth(3)?.to_owned();
        Some(root.join("bin/sh.exe")).filter(|shell| shell.is_file())
    });
    beside_git.ok_or_else(|| {
        "the commands of the pages are for Git Bash: https://git-scm.com installs it".into()
    })
}

/// Whether a terminal would find this program.
pub fn is_on_this_computer(program: &str) -> bool {
    let folders = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&folders).any(|folder| {
        let file = folder.join(program);
        file.is_file() || file.with_extension("exe").is_file()
    })
}
