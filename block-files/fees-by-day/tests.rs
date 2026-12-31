use std::fs;

use bitcoin2050_block_files::NetworkMagic;

use super::*;

fn sample() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks")
}

fn chain() -> NodeChain {
    NodeChain::open(&sample(), NetworkMagic::REGTEST).unwrap()
}

/// A miner may take the reward of the block and its fees, and those of the sample took both, to the last satoshi.
#[test]
fn passing_the_fees_are_what_the_miners_took_above_their_reward() {
    let chain = chain();
    let mut reader = chain.reader();
    let mut taken_sats = 0;
    for (_, block) in chain.blocks().skip(1) {
        let block = reader.read_block(block).unwrap().decode().unwrap();
        taken_sats +=
            block.transactions[0].outputs().iter().map(|output| output.value().0).sum::<i64>();
    }
    let fees_sats: i64 = days_of(&chain).unwrap().days.values().map(|day| day.fees_sats).sum();
    assert!(fees_sats > 0);
    assert_eq!(fees_sats, taken_sats - 122 * 5_000_000_000);
}

#[test]
fn breaking_without_the_coins_spent_the_block_is_named() {
    let folder = std::env::temp_dir().join(format!("fees-by-day-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    for file in ["blk00000.dat", "xor.dat"] {
        fs::copy(sample().join(file), folder.join(file)).unwrap();
    }
    let chain = NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap();
    let error = days_of(&chain).unwrap_err().to_string();
    fs::remove_dir_all(&folder).unwrap();
    assert!(error.starts_with("block 1: rev00000.dat"), "{error}");
}

#[test]
fn neutral_the_block_that_lost_is_not_counted() {
    let chain = chain();
    assert_eq!(chain.stale_blocks().len(), 1);
    let table = days_of(&chain).unwrap();
    assert_eq!(table.days.values().map(|day| day.blocks).sum::<usize>(), 123);
    assert_eq!(table.blocks_left, 0);
}

/// A copy of the sample, whose `rev00000.dat` is changed. Removed at the end.
struct Changed(std::path::PathBuf);

impl Changed {
    /// `change` gets the bytes, and the place where each record starts: one for each block, but the first.
    fn new(name: &str, change: impl FnOnce(&mut Vec<u8>, &[usize])) -> Self {
        let name = format!("fees-by-day-{}-{name}", std::process::id());
        let folder = Self(std::env::temp_dir().join(name));
        fs::create_dir_all(&folder.0).unwrap();
        for file in ["blk00000.dat", "xor.dat"] {
            fs::copy(sample().join(file), folder.0.join(file)).unwrap();
        }
        let mut bytes = fs::read(sample().join("rev00000.dat")).unwrap();
        let mask = fs::read(sample().join("xor.dat")).unwrap();
        let mut starts = vec![0];
        loop {
            let start = *starts.last().unwrap();
            // Four bytes, the size of the coins, the coins, and a checksum of 32 bytes.
            let size = (start + 4..start + 8).map(|place| bytes[place] ^ mask[place % mask.len()]);
            let size = u32::from_le_bytes(size.collect::<Vec<_>>().try_into().unwrap());
            let end = start + 8 + usize::try_from(size).unwrap() + 32;
            if size == 0 || end + 8 > bytes.len() {
                starts.pop(); // after the last one, the node keeps zeros
                break;
            }
            starts.push(end);
        }
        change(&mut bytes, &starts);
        fs::write(folder.0.join("rev00000.dat"), bytes).unwrap();
        folder
    }

    fn table(&self) -> Result<Table, String> {
        let chain = NodeChain::open(&self.0, NetworkMagic::REGTEST).unwrap();
        days_of(&chain).map_err(|error| error.to_string())
    }
}

impl Drop for Changed {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A block is in `blk*.dat` before the node has checked it, and written what it spent. The table was refused whole for it, four times out of ten with a node that works.
#[test]
fn passing_the_blocks_that_the_node_has_not_checked_yet_wait_for_the_next_time() {
    let whole = days_of(&chain()).unwrap();
    for blocks_left in [1, 2, 7] {
        let folder = Changed::new(&format!("ahead-{blocks_left}"), |bytes, starts| {
            bytes.truncate(starts[starts.len() - blocks_left]);
        });
        let table = folder.table().unwrap();
        assert_eq!(table.blocks_left, blocks_left);
        let count = |table: &Table| table.days.values().map(|day| day.blocks).sum::<usize>();
        assert_eq!(count(&table), count(&whole) - blocks_left);
    }
}

/// In the middle of the chain, the coins of a block are not late: they are damaged, and the table would be false.
#[test]
fn breaking_coins_that_are_damaged_are_not_taken_for_late_ones() {
    for damaged in [1, 2, 3] {
        let folder = Changed::new(&format!("damaged-{damaged}"), |bytes, starts| {
            for start in &starts[60..60 + damaged] {
                bytes[start + 9] ^= 1;
            }
        });
        let error = folder.table().unwrap_err();
        assert!(error.contains(": rev00000.dat, coins spent by the block "), "{error}");
    }
}

#[test]
fn inverse_the_days_together_hold_every_transaction() {
    let chain = chain();
    let mut reader = chain.reader();
    let mut count = 0;
    for (_, block) in chain.blocks() {
        count += reader.read_block(block).unwrap().decode().unwrap().transactions.len();
    }
    let table = days_of(&chain).unwrap();
    assert_eq!(table.days.values().map(|day| day.transactions).sum::<usize>(), count);
}

/// Dates that a calendar gives, those around the 29th of February among them.
#[test]
fn derived_the_dates_are_those_of_the_calendar() {
    let known = [
        (0, "1970-01-01"),
        (364, "1970-12-31"),
        (11_016, "2000-02-29"),
        (11_017, "2000-03-01"),
        (14_247, "2009-01-03"),
        (19_781, "2024-02-28"),
        (19_782, "2024-02-29"),
        (20_088, "2024-12-31"),
        (20_813, "2026-12-26"),
        (47_541, "2100-03-01"),
    ];
    for (day_number, date) in known {
        assert_eq!(date_of(day_number), date);
    }
}
