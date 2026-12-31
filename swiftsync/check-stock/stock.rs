//! Whatever came in must have gone out, or be on the shelves: each thing by its serial number, and not only their count.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::thread;

use crate::lists::{Printer, Sums};

/// An error that a thread can give back.
type Failure = Box<dyn Error + Send + Sync>;

/// A count for each product: a few dozen bytes, whether it has ten serial numbers or ten million.
pub type Stock = BTreeMap<String, Count>;

#[derive(Debug, Default, Clone, Copy)]
pub struct Count {
    /// Here what came in, there what went out or is still on the shelves.
    sums: Sums,
    pub came_in: u64,
    pub went_out: u64,
    pub on_shelves: u64,
}

impl Count {
    pub fn is_right(&self) -> bool {
        self.sums.are_equal()
    }

    fn add(&mut self, other: Self) {
        self.sums.add(other.sums);
        self.came_in += other.came_in;
        self.went_out += other.went_out;
        self.on_shelves += other.on_shelves;
    }
}

#[derive(Clone, Copy)]
enum Movement {
    In,
    Out,
    OnTheShelves,
}

/// What the files say, each one read by its own thread: the sums do not depend on who comes first.
pub fn count(shelves: &str, movements: &[&str]) -> Result<Stock, Failure> {
    let printer = Printer::new()?;
    let parts = for_each_file(shelves, movements, |file, is_shelves| {
        let mut stock = Stock::new();
        read(file, is_shelves, |movement, product, serial| {
            // Only the first thing of a product needs a name of its own.
            if !stock.contains_key(product) {
                stock.insert(product.to_owned(), Count::default());
            }
            let count = stock.entry(product.to_owned()).or_default();
            let print = printer.print_of(serial.as_bytes());
            match movement {
                Movement::In => {
                    count.came_in += 1;
                    count.sums.add_here(&print);
                }
                Movement::Out => {
                    count.went_out += 1;
                    count.sums.add_there(&print);
                }
                Movement::OnTheShelves => {
                    count.on_shelves += 1;
                    count.sums.add_there(&print);
                }
            }
            Ok(())
        })?;
        Ok(stock)
    })?;
    let mut whole = Stock::new();
    for (product, count) in parts.into_iter().flatten() {
        whole.entry(product).or_default().add(count);
    }
    Ok(whole)
}

/// The things of the wrong products, one by one: how many are missing from the shelves, or too many when it is negative. The files are
/// read again, and only these products are held in memory.
pub fn wrong_things(
    stock: &Stock,
    shelves: &str,
    movements: &[&str],
) -> Result<BTreeMap<String, i64>, Failure> {
    let wrong = stock.iter().filter(|(_, count)| !count.is_right());
    let wrong: BTreeSet<&str> = wrong.map(|(product, _)| product.as_str()).collect();
    if wrong.is_empty() {
        return Ok(BTreeMap::new());
    }
    let parts = for_each_file(shelves, movements, |file, is_shelves| {
        let mut missing: BTreeMap<String, i64> = BTreeMap::new();
        read(file, is_shelves, |movement, product, serial| {
            if wrong.contains(product) {
                let step = if matches!(movement, Movement::In) { 1 } else { -1 };
                *missing.entry(serial.to_owned()).or_default() += step;
            }
            Ok(())
        })?;
        Ok(missing)
    })?;
    let mut missing: BTreeMap<String, i64> = BTreeMap::new();
    for (serial, count) in parts.into_iter().flatten() {
        *missing.entry(serial).or_default() += count;
    }
    missing.retain(|_, count| *count != 0);
    Ok(missing)
}

fn for_each_file<Part: Send>(
    shelves: &str,
    movements: &[&str],
    work: impl Fn(&str, bool) -> Result<Part, Failure> + Sync,
) -> Result<Vec<Part>, Failure> {
    let named = |file: &str, is_shelves| {
        work(file, is_shelves).map_err(|error| Failure::from(format!("{file}{error}")))
    };
    let named = &named;
    thread::scope(|scope| {
        let mut readers = vec![scope.spawn(move || named(shelves, true))];
        readers.extend(movements.iter().map(|file| scope.spawn(move || named(file, false))));
        let stopped = |_| Err("a thread stopped".into());
        readers.into_iter().map(|reader| reader.join().unwrap_or_else(stopped)).collect()
    })
}

/// Gives each line to `work`: the movement, the product, and the serial number, which holds the product before its last dash.
fn read(
    file: &str,
    is_shelves: bool,
    mut work: impl FnMut(Movement, &str, &str) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let lines = BufReader::new(File::open(file).map_err(|error| format!(": {error}"))?).lines();
    for (number, line) in (1..).zip(lines) {
        let line = line.map_err(|error| format!(", line {number}: {error}"))?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (movement, serial) = if is_shelves {
            (Movement::OnTheShelves, line)
        } else if let Some(serial) = line.strip_prefix("in ") {
            (Movement::In, serial.trim_start())
        } else if let Some(serial) = line.strip_prefix("out ") {
            (Movement::Out, serial.trim_start())
        } else {
            return Err(format!(", line {number}: neither `in` nor `out`").into());
        };
        let product = serial.rsplit_once('-').map(|(product, _)| product);
        let product = product.ok_or_else(|| format!(", line {number}: no serial number"))?;
        work(movement, product, serial)?;
    }
    Ok(())
}
