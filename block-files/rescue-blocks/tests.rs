use std::fs;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::PathBuf;

use bitcoin2050_block_files::{
    BlockFileNumber, IndexedBlock, NetworkMagic, NodeChain, encode_record,
};
use bitcoin2050_consensus::{NetworkParameters, check_proof_of_work};
use bitcoin2050_primitives::{
    Block, Transaction, TransactionEncoding, Witness, compute_merkle_root,
};

#[cfg(unix)]
#[path = "give_back_tests.rs"]
mod give_back_tests;

use super::*;
use crate::rescue::read_around_faults;

const HEADER_BYTES: usize = 80;
const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../sample/blocks");

/// A copy of the files of the sample, to be damaged, and room for what is saved. Removed at the end.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("rescue-blocks-{}-{name}", std::process::id()));
        fs::create_dir_all(folder.join("damaged")).unwrap();
        for file in ["blk00000.dat", "xor.dat"] {
            fs::write(
                folder.join("damaged").join(file),
                fs::read(Path::new(SAMPLE).join(file)).unwrap(),
            )
            .unwrap();
        }
        Self(folder)
    }

    fn damage(&self, change: impl FnOnce(&mut Vec<u8>)) {
        let path = self.0.join("damaged/blk00000.dat");
        let mut bytes = fs::read(&path).unwrap();
        change(&mut bytes);
        fs::write(path, bytes).unwrap();
    }

    /// The same, on the bytes without their mask.
    fn write_unmasked(&self, change: impl FnOnce(&mut Vec<u8>)) {
        let folder = self.0.join("damaged");
        let key = BlockDirectory::open(&folder, NetworkMagic::REGTEST).unwrap().key();
        self.damage(|bytes| {
            key.apply(bytes, 0);
            change(bytes);
            key.apply(bytes, 0);
        });
    }

    /// The count, and what was said of the damage.
    fn rescue(&self) -> (Rescue, Vec<String>) {
        let mut said = Vec::new();
        let directory =
            BlockDirectory::open(&self.0.join("damaged"), NetworkMagic::REGTEST).unwrap();
        let say = |line| said.push(line);
        let rescue = rescue(&directory, Network::Regtest, &self.0.join("sound"), say).unwrap();
        (rescue, said)
    }

    fn saved(&self) -> NodeChain {
        NodeChain::open(&self.0.join("sound"), NetworkMagic::REGTEST).unwrap()
    }
}

/// The sample has 123 blocks on its chain, and one that lost.
const SOUND: Rescue = Rescue { saved: 124, damaged: 0, holes: 0, mended: 0 };

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample() -> NodeChain {
    NodeChain::open(Path::new(SAMPLE), NetworkMagic::REGTEST).unwrap()
}

/// Where the record of a block starts in the file.
fn place_of(height: u32) -> usize {
    let location = sample().block_at(height).unwrap().location;
    usize::try_from(location.record_offset_bytes).unwrap()
}

/// Where a signature of the payment stands in the bytes of its block.
fn signature_in_block_113() -> usize {
    let sample = sample();
    let mut reader = sample.reader();
    let stored = reader.read_block(sample.block_at(113).unwrap()).unwrap();
    let block = stored.decode().unwrap();
    let signature = block.transactions[1].inputs()[0].witness().items().next().unwrap();
    stored.bytes.windows(signature.len()).position(|bytes| bytes == signature).unwrap() + 20
}

fn hash_of(height: u32) -> String {
    sample().block_at(height).unwrap().block_hash.to_string()
}

fn hole_at(height: u32) -> String {
    format!(
        "a hole in the chain: {} is missing, just before {}",
        hash_of(height),
        hash_of(height + 1)
    )
}

fn damage(start: usize, end: usize, reason: &str) -> String {
    format!("blk00000.dat, from byte {start} to byte {end}: {reason}")
}

#[test]
fn passing_a_hole_in_the_file_costs_the_blocks_that_it_touches() {
    let folder = TestFolder::new("passing");
    // Zeros over the middle of a block.
    let hole = place_of(60) + 100..place_of(60) + 140;
    folder.damage(|bytes| bytes[hole].fill(0));
    let (rescue, said) = folder.rescue();
    assert_eq!(rescue, Rescue { saved: 123, damaged: 1, holes: 1, mended: 0 });
    let start = format!("blk00000.dat, from byte {} to byte {}: ", place_of(60), place_of(61));
    assert!(said[0].starts_with(&start), "{said:?}");
    assert_eq!(said[1..], [hole_at(60)]);
}

/// The block is saved, and the disk is no longer called sound.
fn announced_wrongly(height: u32) -> String {
    let (start, hash) = (place_of(height), hash_of(height));
    let reason = format!("what announces block {hash} is damaged, and the block is saved");
    damage(start, start + 8, &reason)
}

/// What announces a block, or the size that it gives: the block itself is whole, and so is the one after it.
#[test]
fn passing_a_block_whose_eight_first_bytes_are_damaged_is_saved_with_the_next_ones() {
    let all_saved = (Rescue { damaged: 1, mended: 1, ..SOUND }, vec![announced_wrongly(50)]);
    let sizes: [u32; 5] = [0, 100, 251, 30_000, 3_900_000];
    for (number, size) in sizes.into_iter().enumerate() {
        let folder = TestFolder::new(&format!("size-{number}"));
        folder.write_unmasked(|bytes| {
            let place = place_of(50) + 4;
            bytes[place..place + 4].copy_from_slice(&size.to_le_bytes());
        });
        assert_eq!(folder.rescue(), all_saved, "{size}");
    }
    let folder = TestFolder::new("magic");
    folder.damage(|bytes| bytes[place_of(50)] ^= 1);
    assert_eq!(folder.rescue(), all_saved);
}

/// A size that covers the three blocks after a damaged one: they are saved.
#[test]
fn passing_a_damaged_block_does_not_take_those_after_it_along() {
    let folder = TestFolder::new("over");
    folder.write_unmasked(|bytes| {
        let place = place_of(50);
        let size = u32::try_from(place_of(54) - place - 8).unwrap();
        bytes[place + 4..place + 8].copy_from_slice(&size.to_le_bytes());
        bytes[place + 8 + 150] ^= 1;
    });
    let (rescue, said) = folder.rescue();
    assert_eq!(rescue, Rescue { saved: 123, damaged: 1, holes: 1, mended: 0 });
    let reason = format!("block {}: its transactions are damaged", hash_of(50));
    assert_eq!(said, [damage(place_of(50), place_of(51), &reason), hole_at(50)]);
}

/// Block 50 is damaged, so where it ends is not known, and the four bytes that announce block 51 are damaged too: 51 is whole all the same.
#[test]
fn passing_a_block_that_nothing_announces_is_found_after_a_damaged_one() {
    let folder = TestFolder::new("two");
    folder.damage(|bytes| {
        bytes[place_of(50) + 8 + 150] ^= 1;
        bytes[place_of(51)] ^= 1;
        bytes[place_of(51) + 6] ^= 1;
    });
    let (rescue, said) = folder.rescue();
    assert_eq!(rescue, Rescue { saved: 123, damaged: 2, holes: 1, mended: 1 });
    let reason = format!("block {}: its transactions are damaged", hash_of(50));
    let lost = damage(place_of(50), place_of(51), &reason);
    assert_eq!(said, [lost, announced_wrongly(51), hole_at(50)]);
}

/// On this network, half of the headers that change pass for good ones: the false one was copied, and the disk called sound. The block after it names the
/// true one.
#[test]
fn passing_a_header_with_one_changed_byte_is_put_back() {
    let sample = sample();
    let (mut put_back, mut lost) = (0, 0);
    for offset in 0..HEADER_BYTES {
        let folder = TestFolder::new(&format!("header-{offset}"));
        folder.damage(|bytes| bytes[place_of(60) + 8 + offset] ^= 4);
        let (rescue, said) = folder.rescue();
        if rescue.holes == 0 {
            put_back += 1;
            assert_eq!(rescue, Rescue { damaged: 1, mended: 1, ..SOUND });
            let start = place_of(60) + 8;
            let reason = format!(
                "one byte of the header of block {} has changed, and it is put back",
                hash_of(60)
            );
            assert_eq!(said, [damage(start, start + HEADER_BYTES, &reason)]);
            assert!(folder.saved().blocks().eq(sample.blocks()));
        } else {
            lost += 1;
            assert_eq!(rescue, Rescue { saved: 123, damaged: 1, holes: 1, mended: 0 }, "{offset}");
        }
    }
    assert!(put_back > 20 && lost > 20, "{put_back} and {lost}");
}

#[test]
fn breaking_one_changed_bit_is_seen_wherever_it_is() {
    let folder = TestFolder::new("breaking");
    let transactions = format!("block {}: its transactions are damaged", hash_of(30));
    let signatures = format!("block {}: its signatures are damaged", hash_of(113));
    let places = [
        (30, 8 + 150, transactions.as_str()),
        // The time, in the header.
        (80, 8 + 69, "a block whose header is damaged"),
        (113, 8 + signature_in_block_113(), &signatures),
    ];
    folder.damage(|bytes| {
        for (height, offset, _) in &places {
            bytes[place_of(*height) + offset] ^= 1;
        }
    });
    let (rescue, said) = folder.rescue();
    assert_eq!(rescue, Rescue { saved: 121, damaged: 3, holes: 3, mended: 0 });
    for (height, _, reason) in places {
        let start = format!("blk00000.dat, from byte {} to byte ", place_of(height));
        let is_said = |line: &String| line.starts_with(&start) && line.ends_with(reason);
        assert!(said.iter().any(is_said), "{said:?}");
        assert!(said.contains(&hole_at(height)), "{said:?}");
    }
}

/// All that follows block 60 is gone, up to the end of the file: it is said, and not taken for a sound end.
#[test]
fn breaking_a_file_unreadable_up_to_its_end_is_not_called_sound() {
    for (name, noise) in [("ff", [0xff, 0xff, 0xff]), ("noise", [0x17, 0xc4, 0x5a])] {
        let folder = TestFolder::new(name);
        let start = place_of(61);
        folder.damage(|bytes| {
            let end = bytes.len();
            (start..end).for_each(|place| bytes[place] = noise[place % 3]);
        });
        let end = fs::metadata(folder.0.join("damaged/blk00000.dat")).unwrap().len();
        let (rescue, said) = folder.rescue();
        assert_eq!(rescue, Rescue { saved: 61, damaged: 1, holes: 0, mended: 0 });
        let end = usize::try_from(end).unwrap();
        assert_eq!(said, [damage(start, end, "nothing that can be read")]);
    }
}

#[test]
fn breaking_files_without_a_block_and_a_folder_already_there_are_refused() {
    let folder = TestFolder::new("empty");
    let sound = folder.0.join("sound");
    fs::create_dir(&sound).unwrap();
    let directory = BlockDirectory::open(&folder.0.join("damaged"), NetworkMagic::REGTEST).unwrap();
    let refusal = || rescue(&directory, Network::Regtest, &sound, |_| ()).unwrap_err().to_string();
    assert_eq!(refusal(), format!("{}: it is there already", sound.display()));
    fs::remove_dir(&sound).unwrap();
    folder.damage(|bytes| bytes.fill(0x42));
    assert_eq!(refusal(), "no block can be read");
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1); // nothing was left behind
}

/// A disk that cannot read some places: the pieces around them are read one by one.
#[test]
fn breaking_a_place_that_the_disk_cannot_read_costs_no_more_than_itself() {
    struct FailingDisk {
        file: Cursor<Vec<u8>>,
        unreadable: std::ops::Range<u64>,
    }
    impl Read for FailingDisk {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let start = self.file.position();
            let end = start + buffer.len() as u64;
            if start < self.unreadable.end && self.unreadable.start < end {
                return Err(io::Error::other("a bad sector"));
            }
            self.file.read(buffer)
        }
    }
    impl Seek for FailingDisk {
        fn seek(&mut self, place: SeekFrom) -> io::Result<u64> {
            self.file.seek(place)
        }
    }
    let content: Vec<u8> = (1..=250).cycle().take(100_000).collect();
    let mut disk = FailingDisk { file: Cursor::new(content.clone()), unreadable: 50_000..55_000 };
    let mut said = Vec::new();
    let read = read_around_faults(&mut disk, content.len(), |start, error| {
        said.push(format!("{start}: {error}"));
    });
    // Pieces of 4,096 bytes: the 13th and the 14th.
    let mut expected = content;
    expected[49_152..57_344].fill(0);
    assert!(read == expected);
    assert_eq!(said, ["49152: a bad sector"]);
}

/// A block that kept its commitment and has no signature apart, as some of 2017: it is saved as it is, and named.
#[test]
fn neutral_a_block_that_came_without_its_signatures_is_saved() {
    let folder = TestFolder::new("stripped");
    let sample = sample();
    let mut reader = sample.reader();
    let (mut file, mut stripped) = (Vec::new(), Vec::new());
    for (height, indexed) in sample.blocks() {
        let mut block = reader.read_block(indexed).unwrap().decode().unwrap().to_owned_block();
        if height == 113 {
            let inputs = block.transactions.iter_mut().flat_map(|each| &mut each.inputs);
            inputs.for_each(|input| input.witness = Witness::default());
            stripped = block.encode(TransactionEncoding::WithWitness);
        }
        file.extend(
            encode_record(NetworkMagic::REGTEST, &block.encode(TransactionEncoding::WithWitness))
                .unwrap(),
        );
    }
    fs::remove_file(folder.0.join("damaged/xor.dat")).unwrap();
    folder.damage(|bytes| *bytes = file);

    let (rescue, said) = folder.rescue();
    assert_eq!(rescue, Rescue { saved: 123, damaged: 0, holes: 0, mended: 0 });
    let hash = sample.block_at(113).unwrap().block_hash;
    assert_eq!(said, [format!("block {hash}: saved, it came without its signatures")]);
    let saved = folder.saved();
    let mut reader = saved.reader();
    assert_eq!(reader.read_block(saved.block_at(113).unwrap()).unwrap().bytes, stripped);
}

#[test]
fn neutral_sound_files_come_back_whole_the_block_that_lost_too() {
    let folder = TestFolder::new("neutral");
    assert_eq!(folder.rescue(), (SOUND, Vec::new()));
    let (before, after) = (sample(), folder.saved());
    let hashes = |chain: &NodeChain| -> Vec<_> {
        chain.blocks().map(|(_, block)| block.block_hash).collect()
    };
    assert_eq!(hashes(&after), hashes(&before));
    assert_eq!(after.stale_blocks()[0].block_hash, before.stale_blocks()[0].block_hash);
}

/// A node that was killed wrote its last blocks again, a little before the first time: the end of the last one is there twice.
#[test]
fn neutral_what_an_older_writing_left_is_no_damage() {
    let folder = TestFolder::new("leftover");
    folder.write_unmasked(|bytes| {
        let records = sample().blocks().map(|(_, block)| block.location).max().unwrap();
        let end = records.block_offset_bytes() + u64::from(records.block_size_bytes);
        let end = usize::try_from(end).unwrap();
        bytes.truncate(end);
        bytes.extend_from_within(end - 150..);
    });
    assert_eq!(folder.rescue(), (SOUND, Vec::new()));
}

/// The node was killed at the block 122, forgot all of them but the first forty, and made another one: this one is written over the
/// blocks 41 to 43, and the old ones after it wait for nobody.
#[test]
fn neutral_the_old_blocks_after_those_of_a_killed_node_are_no_hole() {
    let folder = TestFolder::new("forgotten");
    fs::copy(Path::new(SAMPLE).join("rev00000.dat"), folder.0.join("damaged/rev00000.dat"))
        .unwrap();
    let sample = sample();
    let mut reader = sample.reader();
    let old = reader.read_block(sample.block_at(41).unwrap()).unwrap().bytes.to_vec();
    let mut other = Block::decode_exact(&old).unwrap();
    other.transactions[0].inputs[0].script_sig.extend([7; 60]);
    let txids: Vec<_> = other.transactions.iter().map(Transaction::txid).collect();
    other.header.merkle_root = compute_merkle_root(&txids).root();
    let rules = NetworkParameters::for_network(Network::Regtest);
    while check_proof_of_work(&other.header, rules).is_err() {
        other.header.nonce += 1;
    }
    let other =
        encode_record(NetworkMagic::REGTEST, &other.encode(TransactionEncoding::WithWitness));
    let other = other.unwrap();
    folder.write_unmasked(|bytes| bytes[place_of(41)..][..other.len()].copy_from_slice(&other));
    let before =
        sample.blocks().filter(|(height, _)| place_of(*height) >= place_of(41) + other.len());
    let (rescue, said) = folder.rescue();
    assert_eq!((rescue.damaged, rescue.holes, said), (0, 0, Vec::new()));
    // The node of the sample had two blocks at one height, and keeps both.
    assert_eq!(rescue.saved, 41 + 1 + before.count() + 1);
}

#[test]
fn inverse_the_files_written_are_read_as_those_of_a_node() {
    let folder = TestFolder::new("inverse");
    // The file is cut in the middle of the last block.
    folder.damage(|bytes| bytes.truncate(place_of(122) + 100));
    let (rescue, _) = folder.rescue();
    assert_eq!(rescue.saved, 123);
    let (before, after) = (sample(), folder.saved());
    let (mut old_reader, mut new_reader) = (before.reader(), after.reader());
    for (height, block) in after.blocks() {
        let old = old_reader.read_block(before.block_at(height).unwrap()).unwrap().bytes;
        assert_eq!(new_reader.read_block(block).unwrap().bytes, old);
    }
}

/// Bytes changed one at a time, all along the file: whatever is saved is a block of the sample.
#[test]
fn derived_nothing_false_is_ever_saved() {
    let sample = sample();
    let stale = sample.stale_blocks().iter().copied();
    let known: Vec<IndexedBlock> = sample.blocks().map(|(_, block)| *block).chain(stale).collect();
    let transactions_of = |block: &IndexedBlock| {
        let start = usize::try_from(block.location.block_offset_bytes()).unwrap();
        start + HEADER_BYTES..start + usize::try_from(block.location.block_size_bytes).unwrap()
    };
    // Not the headers: on this test network one hash in two is below the target, whatever the header says.
    let positions = known.iter().flat_map(transactions_of).step_by(499);
    for position in positions {
        let folder = TestFolder::new(&format!("derived-{position}"));
        folder.damage(|bytes| bytes[position] ^= 0x80);
        assert_eq!(folder.rescue().0.damaged, 1, "byte {position}");
        let sound = BlockDirectory::open(&folder.0.join("sound"), NetworkMagic::REGTEST).unwrap();
        let saved_blocks = sound.scan_one_file(BlockFileNumber(0)).blocks;
        assert_eq!(saved_blocks.len(), known.len() - 1, "byte {position}");
        for saved in saved_blocks {
            assert!(known.iter().any(|block| block.block_hash == saved.block_hash));
        }
    }
}
