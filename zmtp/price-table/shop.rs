//! A shop: its own copy of the prices, always whole, in a file that the cash desk reads even when the line is cut.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::path::Path;

use crate::link::{Line, LinkError};
use crate::table::{Prices, write_prices};
use crate::whole_file::write_whole;

/// What the shop has, and up to which change.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Copy {
    pub prices: Prices,
    start: Vec<u8>,
    pub changes: u64,
}

impl Copy {
    /// Calls the office, and gives the table to `see` each time that it changes, until the line ends. The copy keeps what it has: the next
    /// call asks for the rest.
    pub fn follow(
        &mut self,
        line: &Line,
        address: &str,
        key_file: &Path,
        mut see: impl FnMut(&Self) -> Result<(), Box<dyn Error>>,
    ) -> Result<(), Box<dyn Error>> {
        let mut office = line.call(address, key_file)?;
        office.say(&[&self.start, &self.changes.to_le_bytes()])?;
        let mut next = self.clone();
        while let Some(message) = office.hear()? {
            match message.iter().map(Vec::as_slice).collect::<Vec<_>>().as_slice() {
                [b"all"] => next.prices.clear(),
                [b"price", lines @ ..] if lines.len().is_multiple_of(2) => {
                    for [name, price] in lines.as_chunks().0 {
                        let (name, price) = (str::from_utf8(name)?, str::from_utf8(price)?);
                        next.prices.insert(name.to_owned(), price.to_owned());
                    }
                }
                [b"gone", names @ ..] => {
                    for name in names {
                        next.prices.remove(str::from_utf8(name)?);
                    }
                }
                [b"so far", start, changes] => {
                    next.start = start.to_vec();
                    next.changes = u64::from_le_bytes((*changes).try_into()?);
                    if let Err(error) = see(&next) {
                        office.decline(&error.to_string()).ok(); // the office knows that this shop has old prices
                        return Err(error);
                    }
                    self.clone_from(&next);
                    office.say(&[b"thank you"])?;
                }
                _ => return Err(LinkError::NotTheOtherEnd.into()),
            }
        }
        Ok(())
    }

    /// For the cash desk.
    pub fn write_to(&self, file: &Path) -> Result<(), String> {
        write_whole(file, write_prices(&self.prices).as_bytes())
    }
}
