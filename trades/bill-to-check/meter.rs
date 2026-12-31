//! In the meter: a month is closed once, signed with a short signature, and kept until the office has it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bitcoin2050_shrincs::{FxmssStructure, KeyError, TreeShape};

use crate::bill::{Bill, CONTEXT, Euros, Month};
use crate::files::{Readers, named, read_small, write_new};
use crate::key_folder::{KeyFolder, Kind, PUBLIC_KEY};

/// 256 months: twenty-one years on a wall. After them, or if its memory comes back from a copy, the meter makes long signatures.
const TREE_DEPTH: u8 = 255;
const PATIENCE: Duration = Duration::from_secs(10);
const KEY: &str = "key";
const COUNTS: &str = "counts";
/// A month has 20 KB of quarters, and 12 KB of digits for the longest signature.
pub const MOST_BILL_BYTES: usize = 64 << 10;

/// The memory of a meter.
pub struct Meter {
    folder: PathBuf,
    /// Where the meter remembers how far its key went. Better in another memory than the key: a copy of one does not bring the other back.
    counts: PathBuf,
}

fn structure() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, TREE_DEPTH)
}

impl Meter {
    /// Makes the key of a new meter, at the factory. The public one goes on its face.
    pub fn make(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let meter = Self::at(folder);
        std::fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        KeyFolder::create(&folder.join(KEY), &meter.counts, structure()?)?;
        Ok(meter)
    }

    pub fn at(folder: &Path) -> Self {
        Self { folder: folder.to_owned(), counts: folder.join(COUNTS) }
    }

    pub fn public_key_file(&self) -> PathBuf {
        self.folder.join(KEY).join(PUBLIC_KEY)
    }

    /// Signs what was counted, as a bill without its price. Asked twice, for an answer that was lost on the way, it gives the same one: a month is
    /// signed once. Says too what is left of the key.
    pub fn close(&self, month: &Month) -> Result<(Bill, Option<Kind>), Box<dyn Error>> {
        let path = self.folder.join(format!("{}.closed", month.name));
        if path.exists() {
            let text = String::from_utf8(read_small(&path, MOST_BILL_BYTES)?)?;
            let closed = Bill::read(&text).map_err(|why| named(&path, &why))?;
            if closed.month != *month {
                return Err(format!("{} was closed already, with other numbers", month.name).into());
            }
            return Ok((closed, None));
        }
        let mut key =
            KeyFolder::open(&self.folder.join(KEY), &self.counts, structure()?, PATIENCE)?;
        let (signature, kind) = key.sign(month.statement().as_bytes(), CONTEXT)?;
        let bill = Bill { month: month.clone(), signature, price: Euros(0) };
        let text = bill.text();
        write_new(&path, Readers::OwnerOnly, |file| file.write_all(text.as_bytes()))?;
        Ok((bill, Some(kind)))
    }
}
