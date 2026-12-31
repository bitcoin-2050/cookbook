//! A table that goes row by row to a compressed CSV file, and comes back the same way. Neither side holds it in memory.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::borrow::Cow;
use std::io::{self, BufRead, Read, Write};

use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::stream::{read::Decoder, write::Encoder};

const TITLES: &str = "order,city,cents";

pub struct Order {
    pub number: u64,
    pub city: String,
    pub cents: u64,
}

/// The encoder is a `Write`: whatever writes to a file writes to it, a CSV or JSON library too.
pub fn export<File: Write>(
    orders: impl IntoIterator<Item = Order>,
    file: File,
) -> io::Result<File> {
    let mut table = Encoder::new(file, CompressionLevel::DEFAULT);
    writeln!(table, "{TITLES}")?;
    for order in orders {
        writeln!(table, "{},{},{}", order.number, cell(&order.city), order.cents)?;
    }
    table.finish() // without it, the last rows are missing
}

/// A customer chooses what is in it: a comma would move the columns, an end of line would cut the row, and a spreadsheet runs what starts
/// with `=`.
fn cell(text: &str) -> Cow<'_, str> {
    let is_formula = text.starts_with(['=', '+', '-', '@', '\t']);
    if !is_formula && !text.contains([',', '"', '\n', '\r']) {
        return Cow::Borrowed(text);
    }
    let text = text.replace(['\n', '\r'], " ").replace('"', "\"\"");
    Cow::Owned(format!("\"{}{text}\"", if is_formula { "'" } else { "" }))
}

/// The number of rows and the sum of the last column. The decoder is a `BufRead`: it gives lines by itself.
pub fn total(file: impl Read) -> io::Result<(u64, u64)> {
    let mut lines = Decoder::new(file).lines();
    if lines.next().transpose()?.as_deref() != Some(TITLES) {
        return Err(io::Error::other("this is not a table of orders"));
    }
    let (mut rows, mut cents) = (0_u64, 0_u64);
    for line in lines {
        rows += 1;
        let line = line?;
        // From the end: a city may have a comma.
        let row_cents = line.rsplit_once(',').and_then(|(_, cents)| cents.parse().ok());
        let sum = row_cents.and_then(|row_cents| cents.checked_add(row_cents));
        cents = sum.ok_or_else(|| io::Error::other(format!("row {rows} is not an order")))?;
    }
    Ok((rows, cents))
}
