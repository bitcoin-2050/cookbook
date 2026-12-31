//! Lists of numbers, one for each day, in a few bits a number. One day is read without the others.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_swiftsync::{Hintsfile, HintsfileWriter, UnspentIndices};

/// The format was made for the outputs of a block, and there are never more than 111,110. A list whose numbers go higher takes several
/// pages, each with this many numbers.
const NUMBERS_PER_PAGE: u32 = 100_000;
const MOST_PAGES_WITHOUT_MEMBERS: u32 = 10;
const CHECKSUM_BYTES: usize = 32;

/// Packs the days, the first one at the front. The numbers of a day may come in any order, and twice.
pub fn pack(days: &[Vec<u32>]) -> Result<Vec<u8>, Box<dyn Error>> {
    let days: Vec<Vec<u32>> = days.iter().map(|day| in_order(day.iter().copied())).collect();
    // Everybody who came at least once. A day then gives the place of each one in this list: a small number, however large that of the
    // member is.
    let members = in_order(days.iter().flatten().copied());
    let place_of = |number: &u32| {
        let place = members.binary_search(number).map_err(|_| "a member was lost")?;
        u32::try_from(place).map_err(|_| "too many members")
    };
    let places: Result<Vec<Vec<u32>>, _> =
        days.iter().map(|day| day.iter().map(place_of).collect()).collect();
    let mut packed = write(&members, &places?)?;

    // For small numbers, the list of the members may take more than it saves.
    if pages_for(&days) <= MOST_PAGES_WITHOUT_MEMBERS {
        let as_they_are = write(&[], &days)?;
        if as_they_are.len() < packed.len() {
            packed = as_they_are;
        }
    }
    // The format has no checksum: a list with one bit changed could be read as another list.
    packed.extend(Sha256::digest(&packed));
    Ok(packed)
}

/// The list of the members, then one for each day.
fn write(members: &[u32], days: &[Vec<u32>]) -> Result<Vec<u8>, Box<dyn Error>> {
    let member_pages = if members.is_empty() { 0 } else { pages_for(&[members]) };
    let pages_a_day = pages_for(days);
    let day_pages = u32::try_from(days.len())?.checked_mul(pages_a_day);
    let page_count = day_pages.and_then(|count| count.checked_add(member_pages));
    let mut writer = HintsfileWriter::new(page_count.ok_or("too many days")?);
    write_list(&mut writer, members, member_pages)?;
    for day in days {
        write_list(&mut writer, day, pages_a_day)?;
    }
    let lists = writer.finish()?;
    Ok([member_pages.to_le_bytes().as_slice(), &pages_a_day.to_le_bytes(), &lists].concat())
}

/// How many pages each of these lists needs, all of them as many.
fn pages_for(lists: &[impl AsRef<[u32]>]) -> u32 {
    let highest = lists.iter().filter_map(|list| list.as_ref().last()).max();
    highest.map_or(1, |highest| highest / NUMBERS_PER_PAGE + 1)
}

fn in_order(numbers: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut numbers: Vec<u32> = numbers.collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// Writes numbers that are in order, on `page_count` pages.
fn write_list(
    writer: &mut HintsfileWriter,
    numbers: &[u32],
    page_count: u32,
) -> Result<(), Box<dyn Error>> {
    let mut left = numbers;
    for page in 0..page_count {
        let count = left.partition_point(|number| number / NUMBERS_PER_PAGE == page);
        let (in_page, after) = left.split_at(count);
        let in_page = in_page.iter().map(|number| number % NUMBERS_PER_PAGE).collect();
        writer.add_block(&UnspentIndices::new(in_page)?)?;
        left = after;
    }
    Ok(())
}

/// A packed file, open.
pub struct Days<'file> {
    pages: Hintsfile<'file>,
    /// Everybody who came at least once, in order. Nobody when the days hold the numbers themselves.
    members: Vec<u32>,
    member_pages: u32,
    pages_a_day: u32,
}

impl<'file> Days<'file> {
    /// Checks that not a bit has changed.
    pub fn open(file: &'file [u8]) -> Result<Self, Box<dyn Error>> {
        let (packed, checksum) =
            file.split_last_chunk::<CHECKSUM_BYTES>().ok_or("this file is cut")?;
        if Sha256::digest(packed) != *checksum {
            return Err("this file is damaged, or is not one of ours".into());
        }
        let (member_pages, packed) = packed.split_first_chunk().ok_or("this file is cut")?;
        let (pages_a_day, pages) = packed.split_first_chunk().ok_or("this file is cut")?;
        let mut days = Self {
            pages: Hintsfile::parse(pages)?,
            members: Vec::new(),
            member_pages: u32::from_le_bytes(*member_pages),
            pages_a_day: u32::from_le_bytes(*pages_a_day).max(1),
        };
        days.members = days.read_list(1, days.member_pages)?;
        Ok(days)
    }

    pub fn day_count(&self) -> u32 {
        self.pages.target_height().saturating_sub(self.member_pages) / self.pages_a_day
    }

    /// The numbers of that day, counted from 1, in order. The other days are not decoded.
    pub fn numbers_of(&self, day: u32) -> Result<Vec<u32>, Box<dyn Error>> {
        if !(1..=self.day_count()).contains(&day) {
            return Err(format!("{day}: give a day from 1 to {}", self.day_count()).into());
        }
        let first_page = self.member_pages + (day - 1) * self.pages_a_day + 1;
        let places = self.read_list(first_page, self.pages_a_day)?;
        if self.members.is_empty() {
            return Ok(places);
        }
        let member = |place: u32| self.members.get(usize::try_from(place).ok()?).copied();
        let numbers: Option<Vec<u32>> = places.into_iter().map(member).collect();
        Ok(numbers.ok_or("this day has somebody who is no member")?)
    }

    fn read_list(&self, first_page: u32, page_count: u32) -> Result<Vec<u32>, Box<dyn Error>> {
        let mut numbers = Vec::new();
        for page in 0..page_count {
            let in_page = self.pages.block_unspent_indices(first_page + page)?;
            let start = page * NUMBERS_PER_PAGE;
            numbers.extend(in_page.as_slice().iter().map(|number| start + number));
        }
        Ok(numbers)
    }
}

/// Those who are in both lists, which are in order.
pub fn in_both(one: &[u32], other: &[u32]) -> usize {
    one.iter().filter(|number| other.binary_search(number).is_ok()).count()
}
