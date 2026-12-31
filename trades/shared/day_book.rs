//! Lines written as they come, then closed in a signed page once a day. A power cut takes no line that was said to be written, puts none in
//! two pages, and leaves no half of one. A line is never refused because there are too many: a long day is closed in several pages.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::SecretKey;

use crate::files::{Readers, named, replace};
use crate::signed_pages::{Binder, LOCK, MOST_BODY_BYTES, Seal, last_number};
use crate::whole_lines::{Wait, WholeLines};

/// The lines that are in no page yet, beside the pages.
const TODAY: &str = "today.lines";
/// Its first line, `page 12 of ward-b 3f9a01bc`: where these lines go, and whose they are. When that page is there, those that a page takes are in it
/// already. The end is a check of the rest: a line that the disk has damaged says nothing, and is not taken for that of somebody else.
const PAGE: &str = "page ";
const OF: &str = " of ";
const CHECK_BYTES: usize = 4;
/// A longer one is no first line that the disk has damaged: it is not looked at letter by letter.
const MOST_FIRST_LINE_BYTES: usize = 200;

struct FirstLine {
    page: u64,
    /// Nothing in a book of before, where this line had the number alone.
    owner: Option<String>,
}

impl FirstLine {
    fn text(page: u64, owner: &str) -> String {
        let text = format!("{PAGE}{page}{OF}{owner}");
        format!("{text} {}\n", check_of(&text))
    }

    fn read(line: &str) -> Option<Self> {
        let number = line.strip_prefix(PAGE)?;
        if let Ok(page) = number.parse() {
            return Some(Self { page, owner: None });
        }
        let (text, check) = line.rsplit_once(' ')?;
        let (page, owner) = text.strip_prefix(PAGE)?.split_once(OF)?;
        let is_whole = check == check_of(text);
        let page = page.parse().ok().filter(|_| is_whole)?;
        Some(Self { page, owner: Some(owner.to_owned()) })
    }

    /// The disk has changed one letter of it: the check at its end says which line it was.
    fn read_with_a_wrong_letter(line: &str) -> Option<Self> {
        if line.len() > MOST_FIRST_LINE_BYTES {
            return None;
        }
        for (place, wrong) in line.char_indices() {
            let (before, after) = (&line[..place], &line[place + wrong.len_utf8()..]);
            for letter in ' '..='~' {
                let mended = Self::read(&format!("{before}{letter}{after}"));
                if let Some(first) = mended.filter(|first| first.owner.is_some()) {
                    return Some(first);
                }
            }
        }
        None
    }
}

fn check_of(text: &str) -> String {
    hex::encode(&Sha256::digest(text.as_bytes())[..CHECK_BYTES])
}

pub struct DayBook {
    path: PathBuf,
    owner: String,
    /// A page was closed here, and it is no longer in the folder.
    has_lost_pages: bool,
    half_line: String,
    binder: Binder,
    today: WholeLines,
    /// The lines are in their page, and the disk did not let us take them out: that comes before the next line. These are the ones that stay.
    to_begin: Option<String>,
}

/// The whole lines that go in the next page, and those that are left for the one after.
fn one_page_of(lines: &[u8]) -> (&[u8], &[u8]) {
    let Some(room) = lines.get(..MOST_BODY_BYTES) else { return (lines, &[]) };
    let end = room.iter().rposition(|letter| *letter == b'\n').map_or(lines.len(), |end| end + 1);
    lines.split_at(end)
}

/// What a closing that was cut had still to put in a page.
fn left_after_a_page(lines: &str) -> String {
    String::from_utf8_lossy(one_page_of(lines.as_bytes()).1).into_owned()
}

/// The lines that are in no page yet, for somebody who only reads: another program may write in the book meanwhile. Nothing signs them.
pub fn lines_of_today(folder: &Path) -> Result<String, String> {
    let path = folder.join(TODAY);
    let text = match std::fs::read(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(String::new()),
        text => text.map_err(|error| named(&path, &error))?,
    };
    // One letter that the disk has changed hides its line, and not the others.
    let text = String::from_utf8_lossy(&text);
    let next_page = last_number(folder)? + 1;
    Ok(match first_line_and_lines(&text) {
        Some((first, lines)) if first.page < next_page => left_after_a_page(lines), // the others are in that page
        Some((_, lines)) => lines.to_owned(),
        None => text.into_owned(),
    })
}

/// Whether the file of the day that was open is gone, or empty. A book has it from its first instant, and a closing leaves its first line in it at least.
pub fn is_today_gone(folder: &Path) -> Result<bool, String> {
    let path = folder.join(TODAY);
    match std::fs::metadata(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            Ok(folder.exists() && (folder.join(LOCK).exists() || last_number(folder)? > 0))
        }
        found => Ok(found.map_err(|error| named(&path, &error))?.len() == 0),
    }
}

impl DayBook {
    /// Opens the book, or begins one, and gives the lines that are in no page yet. Writing a line asks for no key. The book of somebody else is refused: their
    /// day would be closed in a page that says our name.
    pub fn open(folder: &Path, owner: &str) -> Result<(Self, String), String> {
        let binder = Binder::open(folder, owner)?;
        let path = folder.join(TODAY);
        let next_page = binder.count() + 1;
        if !path.exists() {
            // Whole from its first instant: an empty one has lost its lines.
            let begun =
                replace(&path, Readers::OwnerOnly, FirstLine::text(next_page, owner).as_bytes());
            begun.map_err(|error| named(&path, &error))?;
        }
        let (today, text) = WholeLines::open(&path)?;
        let (first, lines) = match first_line_and_lines(&text) {
            // The power went after the page was written, and before its lines were taken out.
            Some((first, lines)) if first.page < next_page => {
                (Some(first), left_after_a_page(lines))
            }
            Some((first, lines)) => (Some(first), lines.to_owned()),
            // The first line is damaged, or not there yet: the others are kept.
            None => (None, text.clone()),
        };
        let theirs = first.as_ref().and_then(|first| first.owner.as_deref());
        if let Some(theirs) = theirs.filter(|theirs| *theirs != owner) {
            return Err(named(folder, &format!("it is of {theirs}, not of {owner}")));
        }
        let half_line = today.half_line().to_owned();
        let has_lost_pages = first.is_some_and(|first| first.page > next_page);
        let owner = owner.to_owned();
        let mut book =
            Self { path, owner, has_lost_pages, half_line, binder, today, to_begin: None };
        // The number of a page that is gone stays there until the next closing: whoever opens the book after us is told too.
        if !has_lost_pages && text != format!("{}{lines}", book.first_line()) {
            // With the end of the file as it is: whoever opens the book after us may know what it was.
            book.begin(&format!("{lines}{}", book.half_line))?;
        }
        Ok((book, lines))
    }

    /// Whether a page that was closed is no longer in the folder. Whoever must do a thing once cannot know what was in it.
    pub fn has_lost_pages(&self) -> bool {
        self.has_lost_pages
    }

    /// What is behind the last whole line, and goes away with the next one: half a line after a power cut, or a whole one whose end the disk has lost.
    pub fn half_line(&self) -> &str {
        &self.half_line
    }

    fn first_line(&self) -> String {
        FirstLine::text(self.binder.count() + 1, &self.owner)
    }

    /// Adds a line, whole or not at all. It survives the end of this program, and a power cut once `keep` was called.
    pub fn add(&mut self, line: &str) -> Result<(), String> {
        self.add_line(line, Wait::No)
    }

    /// Adds a line that is on the disk when this comes back. After an error it is not there, and nobody finds it later.
    pub fn add_and_keep(&mut self, line: &str) -> Result<(), String> {
        self.add_line(line, Wait::ForTheDisk)
    }

    fn add_line(&mut self, line: &str, wait: Wait) -> Result<(), String> {
        if line.contains(['\n', '\r']) {
            return Err("a line has no end of line in it".to_owned());
        }
        if line.len() >= MOST_BODY_BYTES {
            return Err(format!("a line of {} bytes is longer than a page", line.len()));
        }
        self.begin_if_needed()?;
        self.today.add(&format!("{line}\n"), wait)
    }

    /// Comes back once every line is on the disk.
    pub fn keep(&mut self) -> Result<(), String> {
        self.today.keep()
    }

    /// The size of the lines that are in no page yet, and of the line above them.
    pub fn waiting_bytes(&self) -> u64 {
        self.today.whole_bytes()
    }

    /// Closes the lines in a signed page and gives its seal, or nothing when there is no line. More lines than a page takes make several pages, and the
    /// seal of the last one stands for all of them. After an error, close again: the pages that are there stay, and the other lines wait.
    pub fn close(&mut self, secret_key: &SecretKey) -> Result<Option<Seal>, String> {
        let mut seal = None;
        loop {
            self.begin_if_needed()?;
            let text = std::fs::read(&self.path).map_err(|error| named(&self.path, &error))?;
            let after = |place: Option<usize>| place.map_or(0, |end| end + 1);
            let start = after(text.iter().position(|letter| *letter == b'\n'));
            let end = after(text.iter().rposition(|letter| *letter == b'\n'));
            let (lines, left) = one_page_of(&text[start..end]);
            if lines.is_empty() {
                return Ok(seal);
            }
            seal = Some(self.binder.add(lines, secret_key)?);
            self.to_begin = Some(String::from_utf8_lossy(left).into_owned());
            if left.is_empty() {
                // The last page is there, whatever comes now: its seal is told.
                self.begin_if_needed().ok();
                return Ok(seal);
            }
        }
    }

    fn begin_if_needed(&mut self) -> Result<(), String> {
        let Some(lines) = self.to_begin.take() else { return Ok(()) };
        let begun = self.begin(&lines);
        if begun.is_err() {
            self.to_begin = Some(lines);
        }
        begun
    }

    /// The file of the next page, with these lines.
    fn begin(&mut self, lines: &str) -> Result<(), String> {
        self.today.begin_again(&(self.first_line() + lines))
    }
}

fn first_line_and_lines(text: &str) -> Option<(FirstLine, &str)> {
    let (first, lines) = text.split_once('\n')?;
    let read = FirstLine::read(first).or_else(|| FirstLine::read_with_a_wrong_letter(first));
    Some((read?, lines))
}
