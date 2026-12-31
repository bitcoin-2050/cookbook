//! Somebody on the way between two programs, whatever these say: they hold the line, see every byte, and may change what passes.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::thread;
use std::time::Duration;

/// Long enough for the one who is attacked to hang up by themselves.
const PATIENCE: Duration = Duration::from_secs(15);
/// Whoever has more to say, and waits for no answer first, has said it by then.
const PAUSE: Duration = Duration::from_secs(2);
/// In a million bytes drawn at random, a run of sixteen readable ones is rare.
const SHORTEST_TEXT: usize = 16;
/// Of what came back. What the caller said is shown to the end: the passwords are there.
const MOST_TEXTS: usize = 20;
const NO_TEXT: &str = "no text to read in them";
/// A call that is no longer is shown in full.
const SHORT_CALL: usize = 1_000;
const SHORTEST_WORD: usize = 4;
/// In bytes drawn at random, a word of four signs or more comes once in so many.
const BYTES_FOR_A_WORD_BY_CHANCE: usize = 80;
/// An attack that has attacked nothing must not reassure.
const NOTHING_WAS_CHANGED: &str = "nothing was changed, this says nothing of your program";

/// What they do with the bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Listen,
    ChangeABit,
    SayItAgain,
}

/// What somebody on the way has after a call.
#[derive(Default)]
pub struct Loot {
    /// Every byte that went by, those of the caller first.
    pub bytes: Vec<u8>,
    /// What there is to say of it.
    pub lines: Vec<String>,
    /// What went by and is too short to be told from chance, as a code of four digits is. A person can tell.
    pub to_judge: Vec<String>,
}

impl Loot {
    /// The lines for a screen. Nobody is told that a short call has no text: they have it in front of them.
    pub fn shown(&self) -> impl Iterator<Item = &String> {
        let is_in_full = self.bytes.len() <= SHORT_CALL && !self.to_judge.is_empty();
        let lines = self.lines.iter().filter(move |line| !is_in_full || *line != NO_TEXT);
        lines.chain(&self.to_judge)
    }
}

/// Passes a call on to `target`, and does what it can with the bytes.
pub fn on_the_line(caller: &TcpStream, target: SocketAddr, does: Does) -> io::Result<Loot> {
    let (caller, answered) = carry(caller, target, does == Does::ChangeABit)?;
    let bytes = [caller.said.as_slice(), &answered].concat();
    let counts =
        format!("{} bytes came from the caller, {} went back", caller.said.len(), answered.len());
    let mut lines = vec![counts];
    lines.extend(texts_in(&bytes, texts_of(&caller.said).count()));
    match does {
        Does::Listen => {}
        Does::ChangeABit => lines.push(match caller.change {
            Some(change) => change.told(),
            None => change_in_a_new_call(caller.said.clone(), target),
        }),
        Does::SayItAgain => {
            let outcome = say_again(&caller.said, target)?;
            lines.push(format!("the same bytes again, in a new call: {outcome}"));
        }
    }
    let to_judge = if bytes.len() <= SHORT_CALL {
        let (said, answered) = (in_full(&caller.said), in_full(&answered));
        vec![format!("the caller said {said}"), format!("and heard {answered}")]
    } else {
        vec![words_in(&bytes, words_of(&caller.said).count())]
    };
    Ok(Loot { bytes, lines, to_judge })
}

/// Passes the bytes both ways until one side hangs up, and gives a copy of those of each.
fn carry(
    caller: &TcpStream,
    target: SocketAddr,
    changes_a_bit: bool,
) -> io::Result<(Passed, Vec<u8>)> {
    let target = TcpStream::connect(target)?;
    let (from_caller, to_target) = (caller.try_clone()?, target.try_clone()?);
    let caller_side = thread::spawn(move || pass(from_caller, to_target, changes_a_bit));
    let answered = pass(target, caller.try_clone()?, false).said;
    Ok((caller_side.join().unwrap_or_default(), answered))
}

/// What one side said, as it went on to the other.
#[derive(Default)]
struct Passed {
    said: Vec<u8>,
    change: Option<Change>,
}

/// The first byte that was changed.
struct Change {
    place: usize,
    before: u8,
    after: u8,
}

impl Change {
    /// Changes one bit of `bytes`, which come after `place` others: in the middle, and for a text in the middle of its first line, where a
    /// request says what it wants.
    fn made_in(bytes: &mut [u8], place: usize) -> Self {
        let end_of_line = |byte: &u8| matches!(byte, b'\r' | b'\n');
        let first_line = bytes.iter().position(end_of_line).filter(|_| is_text(bytes));
        let middle = first_line.unwrap_or(bytes.len()) / 2;
        let before = bytes[middle];
        bytes[middle] ^= 1;
        Self { place: place + middle + 1, before, after: bytes[middle] }
    }

    fn told(&self) -> String {
        let (before, after) = (in_full(&[self.before]), in_full(&[self.after]));
        format!("one bit was changed: byte {} of the caller, {before} became {after}", self.place)
    }
}

fn pass(mut from: TcpStream, mut to: TcpStream, changes_a_bit: bool) -> Passed {
    let mut passed = Passed::default();
    let mut piece = [0; 16 * 1024];
    // An error is the end of the call, as a hang-up is: what went by until then is what we have.
    while let Ok(count @ 1..) = from.read(&mut piece) {
        let bytes = &mut piece[..count];
        if changes_a_bit && may_be_changed(bytes, passed.said.is_empty(), &from) {
            let change = Change::made_in(bytes, passed.said.len());
            passed.change.get_or_insert(change);
        }
        passed.said.extend_from_slice(bytes);
        if to.write_all(bytes).is_err() {
            break;
        }
    }
    to.shutdown(Shutdown::Write).ok(); // it may be closed already
    passed
}

/// The first bytes of an encrypted call are the key of the caller: to change them says nothing of what follows. A first piece that is a text is
/// no key, and when nothing follows, it is all that the caller says.
fn may_be_changed(bytes: &[u8], are_the_first: bool, from: &TcpStream) -> bool {
    !are_the_first || (is_text(bytes) && nothing_follows(from))
}

fn is_text(bytes: &[u8]) -> bool {
    let is_of_a_text = |sign: char| sign.is_whitespace() || !sign.is_control();
    str::from_utf8(bytes).is_ok_and(|text| text.chars().all(is_of_a_text))
}

fn nothing_follows(from: &TcpStream) -> bool {
    if from.set_read_timeout(Some(PAUSE)).is_err() {
        return false;
    }
    let follows = matches!(from.peek(&mut [0]), Ok(1..));
    // Without this, the next silence would be taken for the end of the call.
    from.set_read_timeout(None).is_ok() && !follows
}

/// For a caller who said everything in one piece that is no text: it went by as it was, since it may have been a key.
fn change_in_a_new_call(mut said: Vec<u8>, target: SocketAddr) -> String {
    if said.is_empty() {
        return NOTHING_WAS_CHANGED.to_owned();
    }
    let change = Change::made_in(&mut said, 0).told();
    match say_again(&said, target) {
        Ok(outcome) => format!("said again in a new call, {change}: {outcome}"),
        Err(_) => NOTHING_WAS_CHANGED.to_owned(),
    }
}

/// Calls the target, and says every byte of the call that was kept.
fn say_again(said: &[u8], target: SocketAddr) -> io::Result<String> {
    let mut target = TcpStream::connect(target)?;
    target.set_read_timeout(Some(PATIENCE))?;
    let written = target.write_all(said).and_then(|()| target.shutdown(Shutdown::Write));
    let mut answer = Vec::new();
    let ended = target.read_to_end(&mut answer);
    let outcome = if written.is_ok() && ended.is_ok() { "hung up" } else { "cut the line" };
    Ok(format!("{} bytes came back, then the other end {outcome}", answer.len()))
}

/// What a person can read in these bytes: every run of letters, digits and signs that chance does not explain. Those of the caller come first,
/// and are all there.
pub fn texts_in(bytes: &[u8], count_of_the_caller: usize) -> Vec<String> {
    let count = texts_of(bytes).count();
    let most = MOST_TEXTS.max(count_of_the_caller);
    let mut texts: Vec<String> = texts_of(bytes).take(most).map(str::to_owned).collect();
    if count == 0 {
        texts.push(NO_TEXT.to_owned());
    } else if count > most {
        let more = if count - most == 1 { "text" } else { "texts" };
        texts.push(format!("and {} more {more} in what came back", count - most));
    }
    texts
}

fn texts_of(bytes: &[u8]) -> impl Iterator<Item = &str> {
    runs_of(bytes).filter(|run| signs_of(run) >= SHORTEST_TEXT)
}

/// Every run of readable signs, accents included.
fn runs_of(bytes: &[u8]) -> impl Iterator<Item = &str> {
    let is_readable =
        |sign: char| matches!(sign, ' '..='~') || (!sign.is_ascii() && sign.is_alphanumeric());
    bytes.utf8_chunks().flat_map(move |chunk| chunk.valid().split(move |sign| !is_readable(sign)))
}

/// The accents do not count: chance writes them too.
fn signs_of(run: &str) -> usize {
    run.bytes().filter(u8::is_ascii).count()
}

/// The runs that are too short to be texts. When they are many, and chance writes as many, nobody finds one of theirs among them.
fn words_in(bytes: &[u8], count_of_the_caller: usize) -> String {
    let (count, by_chance) = (words_of(bytes).count(), bytes.len() / BYTES_FOR_A_WORD_BY_CHANCE);
    // Chance rarely strays from its mean by more than four times the square root of it.
    if count > MOST_TEXTS && count <= by_chance + 4 * by_chance.isqrt() {
        return format!(
            "{count} words of 4 to 15 signs, where chance alone writes about {by_chance}: a short secret would not stand out"
        );
    }
    let most = MOST_TEXTS.max(count_of_the_caller);
    let words: Vec<String> =
        words_of(bytes).take(most).map(|word| in_full(word.as_bytes())).collect();
    if words.is_empty() {
        return "no word of 4 to 15 signs".to_owned();
    }
    let more = count - words.len();
    let ending = if more == 0 { String::new() } else { format!(" and {more} more") };
    format!("words of 4 to 15 signs, by chance or not: {}{ending}", words.join(" "))
}

fn words_of(bytes: &[u8]) -> impl Iterator<Item = &str> {
    runs_of(bytes).filter(|run| (SHORTEST_WORD..SHORTEST_TEXT).contains(&signs_of(run)))
}

/// Every byte, those that are no text as `\xff`.
fn in_full(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "nothing".to_owned();
    }
    let mut text = String::new();
    for chunk in bytes.utf8_chunks() {
        text.extend(chunk.valid().escape_debug());
        text.extend(chunk.invalid().escape_ascii().map(char::from));
    }
    format!("\"{text}\"")
}
