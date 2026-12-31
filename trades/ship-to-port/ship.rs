//! Aboard: each watch is signed when it ends, and kept on three of the computers of the ship, so that two of them may burn.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::path::{Path, PathBuf};

use bitcoin2050_shrincs::SecretKey;

use crate::files::{Readers, named, read_small, replace};
use crate::signed_pages::{Binder, Page, Seal, last_number, page_file};

/// How many computers keep each watch.
pub const COPIES: usize = 3;
pub const MOST_PAGE_BYTES: usize = 64 << 20;

pub struct Ship {
    name: String,
    /// The bridge first: it signs, and has every watch. The others have some of them, in turn.
    computers: Vec<PathBuf>,
}

/// What `mend` found and did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Mended {
    pub watches: u64,
    pub copies_made_again: usize,
    /// No computer has a good copy of these.
    pub lost: Vec<u64>,
    /// The computers that could not take the copy that is theirs, once each.
    pub silent: Vec<String>,
}

/// The watch with this number, if these are its bytes and the ship signed them.
pub fn good_watch(
    bytes: &[u8],
    number: u64,
    ship: &str,
    public_key: &[u8],
) -> Result<Page, String> {
    let page = Page::from_bytes(bytes, ship, public_key)?;
    if page.number == number {
        Ok(page)
    } else {
        Err(format!("it is watch {}, not {number}", page.number))
    }
}

impl Ship {
    pub fn new(name: &str, computers: Vec<PathBuf>) -> Result<Self, String> {
        if computers.len() < COPIES {
            return Err(format!("a ship needs {COPIES} computers: a watch is on as many of them"));
        }
        Ok(Self { name: name.to_owned(), computers })
    }

    /// The computers in the order in which they are asked to keep this watch: the bridge, then the others, each time from another one on.
    fn in_turn(&self, watch: u64) -> Vec<&Path> {
        let (bridge, others) = self.computers.split_at(1);
        let first = usize::try_from(watch).unwrap_or(0) % others.len();
        bridge
            .iter()
            .chain(&others[first..])
            .chain(&others[..first])
            .map(PathBuf::as_path)
            .collect()
    }

    /// Signs a watch, and gives its number, its seal and how many computers have it. One that is silent is passed over: the next one takes
    /// the copy.
    pub fn end_watch(&self, lines: &[u8], key: &SecretKey) -> Result<(u64, Seal, usize), String> {
        if lines.is_empty() {
            return Err("a watch without a line: write at least who was there".to_owned());
        }
        let bridge = &self.computers[0];
        let mut binder = Binder::open(bridge, &self.name)?;
        // A new bridge that began again at 1 would write over the first watches of the others.
        let is_ahead = |computer: &&PathBuf| last_number(computer).unwrap_or(0) > binder.count();
        if let Some(computer) = self.computers.iter().find(is_ahead) {
            let why = format!("it has later watches than {}: mend first", bridge.display());
            return Err(named(computer, &why));
        }
        let seal = binder.add(lines, key)?;
        let watch = binder.count();
        let page = read_small(&page_file(bridge, watch), MOST_PAGE_BYTES)?;
        let others = self.in_turn(watch).into_iter().skip(1);
        let kept = others.filter(|computer| keep(computer, watch, &page).is_ok()).take(COPIES - 1);
        Ok((watch, seal, 1 + kept.count()))
    }

    /// Reads every copy again, and makes those that are missing or damaged from a good one. The bridge burned? An empty folder in its place has
    /// every watch after this.
    pub fn mend(&self, public_key: &[u8]) -> Mended {
        let mut mended = Mended::default();
        let lasts = self.computers.iter().map(|computer| last_number(computer).unwrap_or(0));
        mended.watches = lasts.max().unwrap_or(0);
        for watch in 1..=mended.watches {
            self.mend_watch(watch, public_key, &mut mended);
        }
        mended
    }

    fn mend_watch(&self, watch: u64, public_key: &[u8], mended: &mut Mended) {
        let copy_of = |computer: &Path| {
            let bytes = read_small(&page_file(computer, watch), MOST_PAGE_BYTES).ok()?;
            good_watch(&bytes, watch, &self.name, public_key).ok().map(|_| bytes)
        };
        let copies: Vec<(&Path, Option<Vec<u8>>)> =
            self.in_turn(watch).into_iter().map(|computer| (computer, copy_of(computer))).collect();
        let Some(good) = copies.iter().find_map(|(_, copy)| copy.as_ref()) else {
            mended.lost.push(watch);
            return;
        };
        let mut count = copies.iter().filter(|(_, copy)| copy.is_some()).count();
        for (place, (computer, _)) in copies.iter().enumerate().filter(|(_, one)| one.1.is_none()) {
            // The bridge has every watch, and the others take what is missing.
            if place > 0 && count >= COPIES {
                break;
            }
            if keep(computer, watch, good).is_ok() {
                count += 1;
                mended.copies_made_again += 1;
            } else {
                let name = computer.display().to_string();
                if !mended.silent.contains(&name) {
                    mended.silent.push(name);
                }
            }
        }
    }
}

/// Whole, or not there. The folder of another computer that is not there today is not made: the copy would be on this one.
fn keep(computer: &Path, watch: u64, page: &[u8]) -> Result<(), String> {
    let path = page_file(computer, watch);
    if !fs::metadata(computer).is_ok_and(|folder| folder.is_dir()) {
        return Err(named(computer, &"this computer does not answer"));
    }
    replace(&path, Readers::Everybody, page).map_err(|error| named(&path, &error))
}
