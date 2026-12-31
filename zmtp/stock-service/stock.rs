//! The stock of a shop, in a file that only grows: a line for each delivery and each order. A cut of power loses nothing that was answered.

#![allow(dead_code, reason = "who asks takes a part of it, and who answers another")]

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::whole_file::{hold, open_ours, sync_folder_of};

const LONGEST_WORD_BYTES: usize = 100;
/// In one order: its answer has them all, and it must fit in a message.
const MOST_PRODUCTS: usize = 100;
/// Before the sum at the end of a line: `out web/order-1 lamp=2 =3f9a21b0`. A product has a name, so no line of before had such a word, and none looks
/// like one of before for a bit that changed.
const SUM_MARK: &str = " =";

/// Products, and how many of each.
type Goods = BTreeMap<String, u64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// A delivery.
    In,
    /// An order.
    Out,
}

impl Way {
    fn word(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

/// What was done under a number, and what was answered.
struct Done {
    way: Way,
    goods: Goods,
    answer: String,
}

pub struct Stock {
    left: Goods,
    /// By who asked and the number that they gave: `web/order-1`.
    done: HashMap<String, Done>,
    path: PathBuf,
    journal: File,
    _held: File,
    /// Up to the last whole line.
    journal_bytes: u64,
}

impl Stock {
    /// Reads all that was done, and does it again.
    pub fn open(path: &Path) -> Result<Self, String> {
        let named = |error: std::io::Error| format!("{}: {error}", path.display());
        let (held, is_new) = (hold(path)?, !path.exists());
        let mut options = File::options();
        // To write rather than to append: Windows would not let us cut half a line at the end.
        options.read(true).write(true);
        let mut journal = open_ours(path, &options).map_err(named)?;
        if is_new {
            sync_folder_of(path).map_err(named)?; // the lines go down to the disk, and the name must too
        }
        let mut bytes = Vec::new();
        journal.read_to_end(&mut bytes).map_err(named)?;
        if last_end_is_changed(&bytes) {
            return Err(format!(
                "{}: the end of the last line has changed since it was written. Put your copy of the file back, or take out what comes after the sum of this line, and go to a new one",
                path.display()
            ));
        }
        let whole = end_of_the_whole_lines(&bytes);
        let cut_line = bytes.split_off(whole);
        if whole == 0 && !is_the_start_of_a_line(&cut_line) {
            return Err(format!("{}: this program did not write it", path.display()));
        }

        let mut stock = Self {
            left: Goods::new(),
            done: HashMap::new(),
            path: path.to_owned(),
            journal,
            _held: held,
            journal_bytes: whole as u64,
        };
        let mut must_have_a_sum = false; // the lines of before had none, and come first
        for (number, line) in (1..).zip(bytes.split_inclusive(|byte| *byte == b'\n')) {
            let line = line.trim_ascii_end();
            let named = |error: String| {
                let line = String::from_utf8_lossy(line);
                format!("{}, line {number}: {error}: {line}", path.display())
            };
            let (written, has_a_sum) = what_was_written(line, must_have_a_sum).map_err(named)?;
            stock.redo(&written).map_err(named)?;
            must_have_a_sum = has_a_sum;
        }
        // Not before: in a file of somebody else, nothing is cut.
        stock.journal.set_len(stock.journal_bytes).map_err(named)?;
        stock.journal.seek(SeekFrom::Start(stock.journal_bytes)).map_err(named)?;
        Ok(stock)
    }

    fn redo(&mut self, line: &str) -> Result<(), String> {
        let words: Vec<&str> = line.split(' ').collect();
        let (way, name, goods) = match words.as_slice() {
            ["in", name, goods @ ..] => (Way::In, *name, goods),
            ["out", name, goods @ ..] => (Way::Out, *name, goods),
            _ => return Err("this program did not write it".to_owned()),
        };
        let goods = goods_of(goods)?;
        let left = self.after(way, &goods)?;
        self.note(way, name, goods, left);
        Ok(())
    }

    pub fn count(&self, product: &str) -> Result<u64, String> {
        check_word(product)?;
        self.left.get(product).copied().ok_or_else(|| format!("we do not sell {product}"))
    }

    /// A whole delivery or a whole order, or nothing of it. Asked twice under the same number, it is done once and answered twice: the first
    /// answer may have been lost on the way.
    pub fn move_goods(
        &mut self,
        way: Way,
        who: &str,
        number: &str,
        goods: &[&str],
    ) -> Result<String, String> {
        check_word(number)?;
        let goods = goods_of(goods)?;
        let name = format!("{who}/{number}");
        if let Some(done) = self.done.get(&name) {
            if (done.way, &done.goods) != (way, &goods) {
                return Err(format!("{number} was already used, for something else"));
            }
            return Ok(done.answer.clone());
        }
        let left = self.after(way, &goods)?;
        self.write(way, &name, &goods)?;
        Ok(self.note(way, &name, goods, left))
    }

    /// What is left of these products once it is done.
    fn after(&self, way: Way, goods: &Goods) -> Result<Goods, String> {
        let mut after = Goods::new();
        for (product, count) in goods {
            let left = match way {
                Way::In => {
                    let left = self.left.get(product).copied().unwrap_or_default();
                    left.checked_add(*count).ok_or_else(|| format!("too many {product}"))?
                }
                Way::Out => {
                    let left = self.count(product)?;
                    left.checked_sub(*count).ok_or_else(|| format!("only {left} {product} left"))?
                }
            };
            after.insert(product.clone(), left);
        }
        Ok(after)
    }

    /// Down to the disk, before anybody is told.
    fn write(&mut self, way: Way, name: &str, goods: &Goods) -> Result<(), String> {
        let mut line = format!("{} {name}", way.word());
        for (product, count) in goods {
            let _ = write!(line, " {product}={count}"); // it never fails for a text
        }
        line = format!("{line}{SUM_MARK}{}\n", sum_of(&line));
        let written =
            self.journal.write_all(line.as_bytes()).and_then(|()| self.journal.sync_all());
        if let Err(error) = written {
            // The disk is full: half of a line must not stay before the next one.
            let _ = self.journal.set_len(self.journal_bytes);
            let _ = self.journal.seek(SeekFrom::Start(self.journal_bytes));
            return Err(format!("{}: {error}", self.path.display()));
        }
        self.journal_bytes += line.len() as u64;
        Ok(())
    }

    fn note(&mut self, way: Way, name: &str, goods: Goods, left: Goods) -> String {
        let lines: Vec<String> =
            left.iter().map(|(product, left)| format!("{product}: {left} left")).collect();
        let answer = format!("done, {}", lines.join(", "));
        self.left.extend(left);
        self.done.insert(name.to_owned(), Done { way, goods, answer: answer.clone() });
        answer
    }
}

/// A line without its sum, and whether it had one. A sum that is wrong is told: a stock that is false sells what is not there.
fn what_was_written(line: &[u8], must_have_a_sum: bool) -> Result<(String, bool), String> {
    let changed = |written: &str| {
        let sum = sum_of(written);
        format!(
            "this line has changed since it was written. Put your copy of the file back, or put the line right: as it is, it would end with{SUM_MARK}{sum}"
        )
    };
    let text = String::from_utf8_lossy(line);
    match text.rsplit_once(SUM_MARK) {
        Some((written, sum)) if sum == sum_of(written) => Ok((written.to_owned(), true)),
        Some((written, _)) => Err(changed(written)),
        None if must_have_a_sum => Err(changed(&text)),
        None if str::from_utf8(line).is_err() => Err("this program did not write it".to_owned()),
        None => Ok((text.into_owned(), false)),
    }
}

/// The start of its SHA-256: a line that the disk has changed passes once in four billion.
fn sum_of(line: &str) -> String {
    let digest: [u8; 32] = Sha256::digest(line).into();
    digest[..4].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The last line is whole, sum included, and its end is another byte than ours: no cut of power does that, and somebody was told that it was done.
fn last_end_is_changed(bytes: &[u8]) -> bool {
    let last = bytes.split_inclusive(|byte| *byte == b'\n').next_back().unwrap_or_default();
    let Some((end, line)) = last.split_last() else {
        return false;
    };
    let is_whole = what_was_written(line, true).is_ok();
    is_whole && !matches!(*end, b'\n' | 0)
}

/// A cut of power may leave a last line without its end, or with zeros where the disk had no time to write: nobody was told that it was done. Anything
/// may be in it.
fn end_of_the_whole_lines(bytes: &[u8]) -> usize {
    let last = bytes.split_inclusive(|byte| *byte == b'\n').next_back().unwrap_or_default();
    let is_whole = last.ends_with(b"\n") && !last.starts_with(&[0]);
    if is_whole { bytes.len() } else { bytes.len() - last.len() }
}

/// The first line of a new file may have been cut anywhere.
fn is_the_start_of_a_line(cut: &[u8]) -> bool {
    [Way::In, Way::Out].iter().any(|way| {
        let start = format!("{} ", way.word());
        cut.starts_with(start.as_bytes()) || start.as_bytes().starts_with(cut)
    })
}

/// Reads `lamp=2 chair=4`.
fn goods_of(words: &[&str]) -> Result<Goods, String> {
    let mut goods = Goods::new();
    for word in words {
        let (product, count) =
            word.split_once('=').ok_or_else(|| format!("{word}: say it as lamp=2"))?;
        check_word(product)?;
        let count: u64 = count.parse().map_err(|_| format!("{word}: this is not a count"))?;
        if count == 0 {
            return Err(format!("{word}: one at least"));
        }
        if goods.insert(product.to_owned(), count).is_some() {
            return Err(format!("{product} is there twice"));
        }
    }
    if goods.is_empty() {
        return Err("of what? Say it as lamp=2".to_owned());
    }
    if goods.len() > MOST_PRODUCTS {
        return Err(format!("{MOST_PRODUCTS} products at most in one order"));
    }
    Ok(goods)
}

/// A number of an order, a product: one word, that a line of the journal holds.
fn check_word(word: &str) -> Result<(), String> {
    let is_bad = |letter: char| letter.is_whitespace() || letter.is_control() || letter == '=';
    if word.len() > LONGEST_WORD_BYTES {
        return Err(format!("a word of {} bytes: {LONGEST_WORD_BYTES} at most", word.len()));
    }
    if word.is_empty() || word.contains(is_bad) {
        return Err(format!("{word:?}: one word, please, without ="));
    }
    Ok(())
}
