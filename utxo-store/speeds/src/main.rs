//! A table whose rows are named by hashes, loaded, then renewed: with the crate, and with RocksDB. Both do the same work, and all of it is on the disk at
//! the end.
//!
//! `utxo-store-speeds load <store> <folder> <rows>`: a new folder, by every processor
//! `utxo-store-speeds renew <store> <folder> <rounds>`: each round takes 6,000 rows out, puts them back changed, and waits for the disk
//! `utxo-store-speeds sum <store> <folder>`: what is in it, to see that all did the same
//!
//! `<store>` is `crate`; `rocksdb`, which gets its tables ready made, the fastest way that it has; or `rocksdb-batches`, which gets its rows a thousand at a
//! time, the way most programs write.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

mod of_rocksdb;
mod of_the_crate;
mod rows;
#[path = "../../shared/things.rs"]
mod things;

use of_rocksdb::{LoadedBy, Rocks};
use of_the_crate::Ours;
use rows::{Round, Rows};

const USAGE: &str = "usage: utxo-store-speeds <load, renew or sum> <crate, rocksdb or rocksdb-batches> <folder> [rows or rounds]";

type Outcome<Value> = Result<Value, Box<dyn Error>>;

/// What is asked of each of them.
trait Store: Sized {
    fn open(folder: &Path) -> Outcome<Self>;
    /// Takes the rows of a round out, which must be there, and puts them back changed. It is on the disk when this comes back.
    fn renew(&mut self, round: &Round) -> Outcome<()>;
    /// How many rows there are, and the sum of their numbers.
    fn sum(&self) -> Outcome<(u64, u64)>;
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("utxo-store-speeds: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str]) -> Outcome<String> {
    match words {
        ["load", store, folder, rows] => {
            let (folder, rows) = (Path::new(folder), Rows { count: rows.parse()? });
            match *store {
                "crate" => of_the_crate::load(folder, rows)?,
                "rocksdb" => of_rocksdb::load(folder, rows, LoadedBy::Tables)?,
                "rocksdb-batches" => of_rocksdb::load(folder, rows, LoadedBy::Batches)?,
                _ => return Err(USAGE.into()),
            }
            fs::write(count_beside(folder), format!("{} 0", rows.count))?;
            Ok(format!("{} rows", rows.count))
        }
        ["renew", "crate", folder, rounds] => renew::<Ours>(Path::new(folder), rounds.parse()?),
        ["renew", _, folder, rounds] => renew::<Rocks>(Path::new(folder), rounds.parse()?),
        ["sum", "crate", folder] => sum::<Ours>(Path::new(folder)),
        ["sum", _, folder] => sum::<Rocks>(Path::new(folder)),
        _ => Err(USAGE.into()),
    }
}

/// Beside the folder: how many rows it has, and how many rounds were done. The next ones take other rows, that are not in the memory already.
fn count_beside(folder: &Path) -> std::path::PathBuf {
    folder.with_extension("count")
}

fn renew<S: Store>(folder: &Path, rounds: u64) -> Outcome<String> {
    let counts = fs::read_to_string(count_beside(folder))?;
    let (rows, done) = counts.split_once(' ').ok_or("the count beside the folder was changed")?;
    let (rows, done) = (Rows { count: rows.parse()? }, done.parse::<u64>()?);
    let mut store = S::open(folder)?;
    for number in done..done + rounds {
        store.renew(&rows.round(number))?;
    }
    fs::write(count_beside(folder), format!("{} {}", rows.count, done + rounds))?;
    Ok(format!("{rounds} rounds, after {done}"))
}

fn sum<S: Store>(folder: &Path) -> Outcome<String> {
    let (count, sum) = S::open(folder)?.sum()?;
    Ok(format!("{count} rows, sum {sum}"))
}

#[cfg(test)]
mod tests;
