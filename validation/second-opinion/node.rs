//! Asks the node where it stands. Its files do not say it: a block that it refused stays in them, good or bad.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Ordering;
use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

const BETWEEN_QUESTIONS: Duration = Duration::from_secs(10);
/// A block is in the files before the node has judged it, and the node may take one after we have looked.
const TIME_TO_JUDGE_A_BLOCK: Duration = Duration::from_secs(60);
/// No block is judged while the command works: it has a moment, and no more.
const TIME_TO_ANSWER: Duration = Duration::from_secs(5);
const BETWEEN_LOOKS_AT_THE_COMMAND: Duration = Duration::from_millis(20);
/// A node that was stopped for an update is back sooner. After that, nobody knows whether it takes the good blocks.
pub const LONGEST_SILENCE: Duration = Duration::from_secs(10 * 60);

/// `Ask` gives the height of the last block that the node took.
pub struct Node<Ask> {
    ask: Ask,
    next_question: Option<Instant>,
    /// Which one is behind, the node or us, at which block, and since when.
    behind: Option<(Ordering, usize, Instant)>,
    silent_since: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Standing {
    /// At the same block as us.
    WithUs,
    /// Behind us, for now.
    Late,
    /// It has stayed for a minute at that height, below a good block of its own files.
    Stuck { height: usize },
    /// Ahead of us, for now: it took a block that we have not read yet.
    Ahead,
    /// It has been above us for a minute, while the files brought us no good block: they are not those of that node, one of them is damaged, or
    /// the node took a block that breaks a rule.
    OutOfSight { height: usize },
    /// It is off, or starting, or its command does not end.
    Silent(String),
    /// It has said nothing for ten minutes.
    Lost(String),
}

impl<Ask: FnMut() -> Result<usize, String>> Node<Ask> {
    pub fn new(ask: Ask) -> Self {
        Self { ask, next_question: None, behind: None, silent_since: None }
    }

    /// Nothing when it was asked a moment ago.
    pub fn compare(&mut self, our_height: usize, now: Instant) -> Option<Standing> {
        if self.next_question.is_some_and(|next| now < next) {
            return None;
        }
        self.next_question = Some(now + BETWEEN_QUESTIONS);
        let height = match (self.ask)() {
            Ok(height) => height,
            Err(error) => {
                self.behind = None;
                let since = *self.silent_since.get_or_insert(now);
                let is_lost = now.duration_since(since) >= LONGEST_SILENCE;
                return Some(if is_lost { Standing::Lost(error) } else { Standing::Silent(error) });
            }
        };
        self.silent_since = None;
        let side = height.cmp(&our_height);
        if side == Ordering::Equal {
            self.behind = None;
            return Some(Standing::WithUs);
        }
        // Whoever is behind may be catching up, for hours the first time. Only the one that does not move is stuck.
        let lower = height.min(our_height);
        let since = self.behind.filter(|(who, place, _)| (*who, *place) == (side, lower));
        let since = since.map_or(now, |(.., since)| since);
        self.behind = Some((side, lower, since));
        let is_stuck = now.duration_since(since) >= TIME_TO_JUDGE_A_BLOCK;
        Some(match (side, is_stuck) {
            (Ordering::Less, false) => Standing::Late,
            (Ordering::Less, true) => Standing::Stuck { height },
            (_, false) => Standing::Ahead,
            (_, true) => Standing::OutOfSight { height },
        })
    }
}

/// The number that a command prints: the program that talks to your node, with `getblockcount`.
pub fn height_told_by(command: &[&str]) -> Result<usize, String> {
    height_told_within(TIME_TO_ANSWER, command)
}

/// The same, with the time that the command has. One that has not ended by then is stopped, and what it printed is no answer: it may be half of a number.
pub fn height_told_within(time: Duration, command: &[&str]) -> Result<usize, String> {
    let (program, words) = command.split_first().ok_or("no command to ask the node")?;
    let in_words = |error: io::Error| format!("{program}: {error}");
    let asked = Command::new(program)
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut asked = asked.map_err(in_words)?;
    let (said, complaint) = (all_of(asked.stdout.take()), all_of(asked.stderr.take()));
    let end = Instant::now() + time;
    let too_long = || format!("{program} gave no answer in {} seconds", time.as_secs());
    while asked.try_wait().map_err(in_words)?.is_none() {
        if Instant::now() >= end {
            asked.kill().and_then(|()| asked.wait()).map_err(in_words)?;
            return Err(too_long());
        }
        thread::sleep(BETWEEN_LOOKS_AT_THE_COMMAND);
    }
    // A program that it started may still hold its outputs.
    let left = || end.saturating_duration_since(Instant::now());
    let said = said.recv_timeout(left()).map_err(|_| too_long())?;
    let complaint = complaint.recv_timeout(left()).map_err(|_| too_long())?;
    let said = String::from_utf8_lossy(&said);
    said.trim().parse().map_err(|_| {
        let complaint = String::from_utf8_lossy(&complaint);
        let words = [complaint.trim(), said.trim()].into_iter().find(|words| !words.is_empty());
        match words.and_then(|words| words.lines().next()) {
            Some(words) => format!("{program} gave no height: {words}"),
            None => format!("{program} gave no height, and said nothing"),
        }
    })
}

/// Reads an output on a thread of its own, up to its end: a command that prints much would wait for us otherwise, and we for it.
fn all_of(output: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if output.is_some_and(|mut output| output.read_to_end(&mut bytes).is_ok()) {
            let _ = sender.send(bytes); // nobody waits for it any more, after the time that the command had
        }
    });
    receiver
}
