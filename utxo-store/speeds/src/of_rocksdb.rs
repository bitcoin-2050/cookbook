//! RocksDB, set up as its documentation advises for rows that are looked up by their key.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{available_parallelism, scope};

use rocksdb::{
    BlockBasedOptions, DB, IngestExternalFileOptions, IteratorMode, Options, SstFileWriter,
    WriteBatch,
};

use crate::rows::{Round, Row, Rows, TEXT_BYTES};
use crate::{Outcome, Store};

/// Most looks for a row that is not there then need no read of the disk.
const FILTER_BITS_FOR_EACH_KEY: f64 = 10.0;
const ROWS_IN_A_BATCH: usize = 1_000;
const NUMBER_BYTES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedBy {
    /// Each thread writes tables apart, and the store takes them in as they are.
    Tables,
    /// Each thread gives its rows to the store, which sorts them and writes them again as it grows.
    Batches,
}

fn options() -> Options {
    let mut table = BlockBasedOptions::default();
    table.set_bloom_filter(FILTER_BITS_FOR_EACH_KEY, false);
    let mut options = Options::default();
    options.create_if_missing(true);
    options.set_block_based_table_factory(&table);
    options.increase_parallelism(i32::try_from(threads()).unwrap_or(1));
    options
}

fn threads() -> usize {
    available_parallelism().map_or(1, usize::from)
}

fn value_of(row: &Row) -> [u8; NUMBER_BYTES + TEXT_BYTES] {
    let mut value = [0; NUMBER_BYTES + TEXT_BYTES];
    value[..NUMBER_BYTES].copy_from_slice(&row.number.to_le_bytes());
    value[NUMBER_BYTES..].copy_from_slice(&row.text);
    value
}

pub fn load(folder: &Path, rows: Rows, way: LoadedBy) -> Outcome<()> {
    let options = options();
    let store = DB::open(&options, folder)?;
    let parts = rows.parts();
    match way {
        LoadedBy::Tables => {
            let name = |part: usize| folder.join(format!("part-{part}.sst"));
            by_every_thread(parts.len(), |part| {
                let mut table = SstFileWriter::create(&options);
                table.open(name(part))?;
                for row in parts[part].clone().map(|place| rows.row(place)) {
                    table.put(row.key, value_of(&row))?;
                }
                table.finish()
            })?;
            let tables: Vec<PathBuf> = (0..parts.len()).map(name).collect();
            let mut taken = IngestExternalFileOptions::default();
            taken.set_move_files(true); // rather than a second copy of each
            store.ingest_external_file_opts(&taken, tables)?;
        }
        LoadedBy::Batches => {
            by_every_thread(parts.len(), |part| {
                let places: Vec<u64> = parts[part].clone().collect();
                for places in places.chunks(ROWS_IN_A_BATCH) {
                    let mut batch = WriteBatch::default();
                    for row in places.iter().map(|place| rows.row(*place)) {
                        batch.put(row.key, value_of(&row));
                    }
                    store.write(batch)?;
                }
                Ok(())
            })?;
            store.flush()?;
        }
    }
    drop(store);
    // The crate waits for the disk itself, and not only for the system.
    for file in fs::read_dir(folder)? {
        File::open(file?.path())?.sync_all()?;
    }
    Ok(())
}

/// Each part is for the first thread that is free.
fn by_every_thread(
    parts: usize,
    work: impl Fn(usize) -> Result<(), rocksdb::Error> + Sync,
) -> Result<(), rocksdb::Error> {
    let next = AtomicUsize::new(0);
    let work_until_the_end = || {
        while let Some(part) =
            Some(next.fetch_add(1, Ordering::Relaxed)).filter(|part| *part < parts)
        {
            work(part)?;
        }
        Ok(())
    };
    scope(|scope| {
        let working: Vec<_> = (0..threads()).map(|_| scope.spawn(work_until_the_end)).collect();
        working.into_iter().try_for_each(|thread| thread.join().unwrap_or(Ok(())))
    })
}

pub struct Rocks(DB);

impl Rocks {
    /// Its own option waits for the system, which on macOS answers before the disk has it all. The crate waits for the disk, and so does this one.
    fn wait_for_the_disk(&self) -> Outcome<()> {
        let files = fs::read_dir(self.0.path())?.flatten().map(|file| file.path());
        let journals = files.filter(|file| file.extension().is_some_and(|ending| ending == "log"));
        let last = journals.max().ok_or("RocksDB has no journal")?;
        Ok(File::open(last)?.sync_all()?)
    }
}

impl Store for Rocks {
    fn open(folder: &Path) -> Outcome<Self> {
        Ok(Self(DB::open(&options(), folder)?))
    }

    fn renew(&mut self, round: &Round) -> Outcome<()> {
        // The crate refuses to take out what is not there: so does this one.
        for old in self.0.multi_get(round.rows.iter().map(|row| row.key)) {
            old?.ok_or("a row is not there")?;
        }
        let mut batch = WriteBatch::default();
        for row in &round.rows {
            batch.put(row.key, value_of(row));
        }
        self.0.write(batch)?;
        self.wait_for_the_disk()
    }

    fn sum(&self) -> Outcome<(u64, u64)> {
        let (mut count, mut sum) = (0, 0);
        for row in self.0.iterator(IteratorMode::Start) {
            let (_, value) = row?;
            let number = value.first_chunk().ok_or("a row without its number")?;
            count += 1;
            sum += u64::from_le_bytes(*number);
        }
        Ok((count, sum))
    }
}
