use std::time::{Duration, Instant};

use bitcoin2050_primitives::{BlockHash, Hash256, hex};

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

fn blocks() -> Vec<(BlockHash, Vec<u8>)> {
    let lines = include_str!("../../sample/blocks.hex").lines();
    let blocks = lines.map(|line| hex::decode(line).unwrap());
    blocks.map(|block| (hash_of_whole(&block).unwrap(), block)).collect()
}

fn filled(room_bytes: usize) -> BlockCache {
    let mut cache = BlockCache::with_room_for(room_bytes);
    for (hash, block) in blocks() {
        cache.put(hash, &block).unwrap();
        assert!(cache.records.used_bytes() <= room_bytes);
    }
    cache
}

#[test]
fn passing_every_block_comes_back() {
    let mut cache = filled(1_000_000);
    assert_eq!(cache.records.len(), blocks().len());
    for (hash, block) in blocks() {
        assert!(cache.get(&hash) == Some(block));
    }
}

#[test]
fn breaking_a_list_that_is_wrong_is_told_by_its_line() {
    let folder = TestFolder::new("memory-breaking");
    let good = hex::encode(&blocks()[0].1);
    for (line, reason) in [("xyz", "line 2: "), (&good[..200], "line 2: "), ("", "line 2: ")] {
        let list = folder.write("blocks.hex", format!("{good}\n{line}\n").as_bytes());
        let error = refusal(hold(&list, 1_000_000));
        assert!(error.starts_with(&format!("{}, {reason}", list.display())), "{error}");
    }
}

/// The memory of a computer fails too, once in a while.
#[test]
fn breaking_a_damaged_record_is_dropped_and_not_given() {
    let mut cache = filled(1_000_000);
    let (hash, block) = blocks().swap_remove(113);
    let mut record = cache.records.get(&hash).unwrap().to_vec();
    let middle = record.len() / 2;
    record[middle] ^= 1;
    cache.records.put(hash, 32, record);
    assert_eq!(cache.get(&hash), None);
    assert_eq!(cache.records.get(&hash), None);
    cache.put(hash, &block).unwrap();
    assert_eq!(cache.get(&hash), Some(block));
}

#[test]
fn neutral_a_block_too_large_for_the_room_pushes_nothing_out() {
    let (small, large) = (blocks().swap_remove(1), blocks().swap_remove(113));
    let mut cache = BlockCache::with_room_for(1_000);
    cache.put(small.0, &small.1).unwrap();
    cache.put(large.0, &large.1).unwrap();
    assert_eq!(cache.get(&large.0), None);
    assert_eq!(cache.get(&small.0), Some(small.1));
}

#[test]
fn inverse_the_block_asked_for_last_leaves_last() {
    let all = blocks();
    let mut cache = BlockCache::with_room_for(3_000);
    for (hash, block) in &all[1..4] {
        cache.put(*hash, block).unwrap();
    }
    assert_eq!(cache.records.len(), 3);
    cache.get(&all[1].0).unwrap();
    for (hash, block) in &all[4..6] {
        cache.put(*hash, block).unwrap();
    }
    assert!(cache.get(&all[1].0).is_some());
    assert!(cache.get(&all[2].0).is_none());
}

/// Going through the whole list at each reading took 22 seconds for that many.
#[test]
fn derived_a_hundred_thousand_blocks_are_found_at_once() {
    let block = &blocks()[0].1;
    let mut cache = BlockCache::with_room_for(1_000_000_000);
    let hash = |number: u32| BlockHash::from_hash(Hash256::double_sha256(&number.to_le_bytes()));
    for number in 0..100_000 {
        cache.put(hash(number), block).unwrap();
    }
    let start = Instant::now();
    assert!((0..100_000).all(|number| cache.get(&hash(number)).is_some()));
    assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
}
