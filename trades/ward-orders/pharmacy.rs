//! The pharmacy, with or without a network: it delivers an order once, and signs each evening what it delivered.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::path::Path;

use bitcoin2050_shrincs::SecretKey;

use crate::clock::{seconds_of, written};
use crate::day_book::{DayBook, is_today_gone, lines_of_today};
use crate::orders::{Doctors, Slip};
use crate::signed_pages::{Seal, each_page};

/// Between the lines of a slip, in the one line that it takes in the register. No field of an order may hold it.
const BETWEEN: &str = "\t";
const TODAY_IS_GONE: &str = "the register of today, `today.lines`, is gone or empty, and the orders that left since the last page would leave a second time: bring it back from the copy, or find their slips and write it again, `page` and the number of the next page, then a line for each. If nothing ever left this pharmacy, take the folder of the register away";
/// `2027-03-12 23:40`, before the slip.
const TIME_LETTERS: usize = "2027-03-12 23:40".len();

/// The register of a pharmacy, open to deliver.
pub struct Pharmacy {
    name: String,
    book: DayBook,
    /// When each order left, by its number, and by its signatures too for those of today, that no page has signed yet: the disk may have changed one
    /// letter of a line, and it leaves the others.
    delivered: BTreeMap<String, String>,
}

impl Pharmacy {
    /// Reads the whole register: an order of last week was delivered too. A page that cannot be read may hide one, so nothing leaves until it
    /// is brought back from the copy.
    pub fn open(folder: &Path, name: &str, public_key: &[u8]) -> Result<Self, String> {
        // Before the book opens, and begins an empty day in its place.
        if is_today_gone(folder)? {
            return Err(format!("{}: {TODAY_IS_GONE}", folder.display()));
        }
        let (mut book, today) = DayBook::open(folder, name)?;
        if book.has_lost_pages() {
            let why = "a page is gone, and the orders that it holds would leave a second time: bring it back from the copy";
            return Err(format!("{}: {why}", folder.display()));
        }
        let mut delivered = BTreeMap::new();
        let mut fault = None;
        each_page(folder, name, public_key, |number, page| {
            let read = page.and_then(|page| deliveries(&String::from_utf8_lossy(&page.body)));
            match read {
                Ok(orders) => {
                    delivered
                        .extend(orders.into_iter().map(|(when, slip)| (slip.order.number, when)));
                }
                Err(why) => {
                    fault.get_or_insert(format!(
                        "page {number}: {why}: bring it back from the copy"
                    ));
                }
            }
        })?;
        if let Some(fault) = fault {
            return Err(fault);
        }
        // There is no copy of today yet, but the slips are there.
        let of_today = deliveries(&today).map_err(|why| {
            format!("the register of today, {why}, and an order may have left under it: find its slip, and write the line again")
        })?;
        // Whole but for its end: the order may have left, and it is written again.
        let last = delivery_without_its_end(book.half_line());
        if let Some((line, ..)) = &last {
            book.add_and_keep(line)?;
        }
        for (when, slip) in of_today.into_iter().chain(last.map(|(_, when, slip)| (when, slip))) {
            delivered.extend(slip.marks().into_iter().map(|mark| (mark, when.clone())));
        }
        Ok(Self { name: name.to_owned(), book, delivered })
    }

    /// Checks the order, and writes that it left. Give the medicine once this has come back, and not before. Gives the doctors who signed.
    pub fn deliver(
        &mut self,
        slip: &Slip,
        doctors: &Doctors,
        now_seconds: u64,
    ) -> Result<Vec<String>, String> {
        let approved = doctors.approve(slip)?;
        let order = &slip.order;
        if order.pharmacy != self.name {
            return Err(format!("it is for {}, and this is {}", order.pharmacy, self.name));
        }
        if now_seconds >= order.until_seconds {
            return Err(format!("it was good until {}", written(order.until_seconds)));
        }
        if let Some(when) = slip.marks().iter().find_map(|mark| self.delivered.get(mark)) {
            return Err(format!("order {} was delivered already, on {when}", order.number));
        }
        let when = written(now_seconds);
        self.book.add_and_keep(&format!("{when} {}", in_one_line(slip)))?;
        self.delivered.insert(order.number.clone(), when);
        Ok(approved)
    }

    /// Signs the page of the day, for the twenty years to come.
    pub fn close_day(&mut self, secret_key: &SecretKey) -> Result<Option<Seal>, String> {
        self.book.close(secret_key)
    }
}

/// A last line without its end is half a line after a power cut, and nobody was given anything: it is not read here. Or the disk has changed one
/// bit of its end, which is then another letter, and all the rest can be read.
fn delivery_without_its_end(half_line: &str) -> Option<(String, String, Slip)> {
    let mut without_the_last = half_line.chars();
    without_the_last.next_back()?;
    [half_line, without_the_last.as_str()].into_iter().find_map(|line| {
        let (when, slip) = delivery(line).filter(|(_, slip)| slip.has_whole_signatures())?;
        Some((line.to_owned(), when.to_owned(), slip))
    })
}

/// When a slip was written in these lines, the last time.
fn hour_of(slip: &str, lines: &str) -> Option<String> {
    let deliveries = lines.lines().filter_map(|line| line.split_at_checked(TIME_LETTERS));
    let mut of_this_slip = deliveries.filter(|(_, written)| written.trim_start() == slip);
    of_this_slip.next_back().map(|(when, _)| when.to_owned())
}

fn in_one_line(slip: &Slip) -> String {
    slip.text().trim_end().replace('\n', BETWEEN)
}

/// The hour and the slip of each order in the lines of a page. A line that cannot be read is an error, never a silence: the order that is
/// in it would leave a second time.
fn deliveries(lines: &str) -> Result<Vec<(String, Slip)>, String> {
    let numbered = (1..).zip(lines.lines());
    let read = |(number, line)| {
        let (when, slip) = delivery(line).ok_or_else(|| format!("line {number} cannot be read"))?;
        Ok((when.to_owned(), slip))
    };
    numbered.map(read).collect()
}

/// The hour of a line, and its slip.
fn delivery(line: &str) -> Option<(&str, Slip)> {
    let (when, slip) = line.split_at_checked(TIME_LETTERS)?;
    seconds_of(when).ok()?;
    let slip = Slip::read(&(slip.strip_prefix(' ')?.replace(BETWEEN, "\n") + "\n")).ok()?;
    Some((when, slip))
}

/// Whether this very slip was delivered: the page where it is, and the hour. One of today, that no page has yet, is an error that says so: the evening
/// signs it, and until then whoever has the folder can write there. It asks the signature of the pharmacy, which rests on SHA-256
/// alone, and not only those of the doctors, that a quantum computer could forge one day.
pub fn find(
    folder: &Path,
    pharmacy: &str,
    public_key: &[u8],
    slip: &Slip,
) -> Result<(u64, String), String> {
    let wanted = in_one_line(slip);
    let (mut found, mut unread) = (None, String::new());
    each_page(folder, pharmacy, public_key, |number, page| {
        let page = page.map_err(|why| {
            unread = format!("{unread}\npage {number}: {why}: it may be there");
        });
        let body = page.map(|page| page.body).unwrap_or_default();
        let body = String::from_utf8_lossy(&body);
        if let Some(when) = hour_of(&wanted, &body) {
            found = Some((number, when));
        }
    })?;
    if let Some(found) = found {
        return Ok(found);
    }
    // A doctor asks at one in the morning: "never" would give the morphine a second time.
    if is_today_gone(folder)? {
        return Err(format!("{}: {TODAY_IS_GONE}", folder.display()));
    }
    let today = lines_of_today(folder)?;
    let (whole_lines, half_line) = today.rsplit_once('\n').unwrap_or(("", &today));
    let marks = slip.marks();
    let is_this_one = |left: &Slip| left.marks().iter().any(|mark| marks.contains(mark));
    let last = delivery_without_its_end(half_line).filter(|(_, _, left)| is_this_one(left));
    let mut when_today = last.map(|(_, when, _)| when);
    for (number, line) in (1..).zip(whole_lines.lines()) {
        match delivery(line) {
            Some((when, left)) if is_this_one(&left) => when_today = Some(when.to_owned()),
            Some(_) => {}
            None => {
                unread = format!(
                    "{unread}\nthe register of today: line {number} cannot be read: it may be there"
                );
            }
        }
    }
    if let Some(when) = when_today {
        return Err(format!(
            "{pharmacy} delivered this on {when}, in the day that is not signed yet"
        ));
    }
    let never = "never delivered this: it is in no signed page";
    Err(match unread.as_str() {
        "" => format!("{pharmacy} {never}"),
        unread => format!("this is in no page that can be read{unread}"),
    })
}
