use std::fs;

use bitcoin2050_block_codec::{BlockCompression, BlockLayout, encode_block, store_block};
use bitcoin2050_primitives::{
    Block, Hash256, OutPoint, SerializedAmount, Transaction, TransactionEncoding, TransactionInput,
    TransactionOutput, Txid, Witness, hex,
};
use bitcoin2050_zstd::{CompressionLevel, EncoderOptions, compress};

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

fn block(line: usize) -> Vec<u8> {
    let list = include_str!("../../sample/blocks.hex");
    hex::decode(list.lines().nth(line).unwrap()).unwrap()
}

/// The files of a folder, without the lock that stays there.
fn names(folder: &TestFolder) -> Vec<String> {
    folder.names().into_iter().filter(|name| name != ".lock").collect()
}

fn folder_with(name: &str, files: &[(&str, &[u8])]) -> TestFolder {
    let folder = TestFolder::new(name);
    for (file, bytes) in files {
        folder.write(file, bytes);
    }
    folder
}

#[test]
fn passing_a_block_takes_less_room() {
    let folder = folder_with("archive-passing", &[("a.raw", &block(113))]);
    pack_all(&folder).unwrap();
    assert!(fs::read(folder.join("a.packed")).unwrap().len() < block(113).len());
    assert_eq!(names(&folder), ["a.packed"]);
}

#[test]
fn breaking_a_damaged_block_is_refused_and_kept() {
    let folder = folder_with("archive-breaking", &[("a.raw", &block(113))]);
    pack_all(&folder).unwrap();
    let packed = folder.join("a.packed");
    let mut damaged = fs::read(&packed).unwrap();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 1;
    fs::write(&packed, &damaged).unwrap();
    let error =
        refusal(replace(&packed, "raw", unpack, |record, block| Ok(unpack(record)? == block)));
    let start = format!("{}: ", packed.display());
    assert!(error.starts_with(&start) && error.contains("checksum"), "{error}");
    assert_eq!(fs::read(&packed).unwrap(), damaged);
    assert_eq!(names(&folder), ["a.packed"]);
}

/// The original goes only for a copy that gives it back.
#[test]
fn breaking_a_copy_that_opens_to_something_else_is_not_kept() {
    let folder = folder_with("archive-other", &[("a.raw", &block(113))]);
    let path = folder.join("a.raw");
    let expected = format!("{}: it does not come back the same", path.display());
    assert_eq!(
        refusal(replace(
            &path,
            "packed",
            |_| pack(&block(112)),
            |block, record| Ok(unpack(record)? == block)
        )),
        expected
    );
    assert_eq!(names(&folder), ["a.raw"]);
}

/// The program stopped at the first bad file, and at the same one each time that it was started again.
#[test]
fn breaking_a_bad_file_does_not_stop_the_others() {
    let (good, cut) = (block(113), &block(112)[..200]);
    let files: [(&str, &[u8]); 3] = [("a.raw", &good), ("b.raw", cut), ("c.raw", &good)];
    let folder = folder_with("archive-others", &files);
    assert_eq!(refusal(pack_all(&folder)), "1 of 3 failed");
    assert_eq!(names(&folder), ["a.packed", "b.raw", "c.packed"]);
    assert_eq!(fs::read(folder.join("b.raw")).unwrap(), cut);
}

/// The disk changed one bit of a signature before the block came here. It was packed without a word, and the file of before went away.
#[test]
fn breaking_a_block_whose_signature_was_damaged_is_named_and_stays() {
    let (good, mut damaged) = (block(113), block(113));
    let signature = Block::decode_exact(&good).unwrap().transactions[1].inputs[0].witness.clone();
    let signature = signature.items().next().unwrap().to_vec();
    let place = good.windows(signature.len()).position(|bytes| bytes == signature).unwrap();
    damaged[place + 20] ^= 1;
    let folder = folder_with("archive-signature", &[("a.raw", &damaged), ("b.raw", &good)]);
    assert_eq!(refusal(pack_all(&folder)), "1 of 2 failed");
    assert_eq!(names(&folder), ["a.raw", "b.packed"]);
    assert_eq!(fs::read(folder.join("a.raw")).unwrap(), damaged);
    assert_eq!(refusal(pack(&damaged)), "a signature of this block is damaged");
}

/// In ten years, the compressor has another version, and the same block takes other bytes. The files come back all the same.
#[test]
fn neutral_an_archive_of_another_version_of_the_compressor_comes_back() {
    let options = EncoderOptions::new(CompressionLevel::DEFAULT);
    let of_another_version = compress(&encode_block(&block(113)).unwrap(), &options);
    assert_ne!(of_another_version, pack(&block(113)).unwrap());
    let folder = folder_with("archive-version", &[("a.packed", &of_another_version)]);
    unpack_all(&folder).unwrap();
    assert_eq!(fs::read(folder.join("a.raw")).unwrap(), block(113));
}

#[test]
fn breaking_a_folder_without_blocks_is_said() {
    let folder = folder_with("archive-empty", &[("notes.txt", b"mine")]);
    let expected = format!("{}: no file ends in .raw", folder.display());
    assert_eq!(refusal(pack_all(&folder)), expected);
}

#[test]
fn neutral_other_files_are_left_alone() {
    let files: [(&str, &[u8]); 3] =
        [("a.raw", &block(113)), ("a.packed", b"another one"), ("notes.txt", b"mine")];
    let folder = folder_with("archive-neutral", &files);
    let expected =
        format!("{}: there is something of this name already", folder.join("a.packed").display());
    assert_eq!(
        refusal(replace(&folder.join("a.raw"), "packed", pack, |block, record| Ok(unpack(
            record
        )? == block))),
        expected
    );
    for (name, bytes) in files {
        assert_eq!(fs::read(folder.join(name)).unwrap(), bytes);
    }
}

#[test]
fn inverse_unpacking_gives_the_same_bytes() {
    let folder = folder_with("archive-inverse", &[("a.raw", &block(113))]);
    pack_all(&folder).unwrap();
    unpack_all(&folder).unwrap();
    assert_eq!(names(&folder), ["a.raw"]);
    assert_eq!(fs::read(folder.join("a.raw")).unwrap(), block(113));
}

/// Stopped after the other form of the block was there, and before the first one was removed: both are there. The next run removes the one
/// that it was about to, whichever way it goes.
#[test]
fn inverse_a_run_that_was_stopped_is_finished_by_the_next_one() {
    let (raw, packed) = (block(113), pack(&block(113)).unwrap());
    let folder = folder_with("archive-stopped", &[("a.raw", &raw), ("a.packed", &packed)]);
    pack_all(&folder).unwrap();
    assert_eq!(names(&folder), ["a.packed"]);
    folder.write("a.raw", &raw);
    unpack_all(&folder).unwrap();
    assert_eq!(names(&folder), ["a.raw"]);
    assert_eq!(fs::read(folder.join("a.raw")).unwrap(), raw);

    // The packed copy of another block is no reason to remove this one.
    let other = pack(&block(112)).unwrap();
    folder.write("a.packed", &other);
    assert_eq!(refusal(pack_all(&folder)), "1 of 1 failed");
    assert_eq!(fs::read(folder.join("a.raw")).unwrap(), raw);
    assert_eq!(fs::read(folder.join("a.packed")).unwrap(), other);
}

/// One packs and the other unpacks: each would remove what the other has just made.
#[test]
fn breaking_two_programs_in_one_folder_do_not_work_at_the_same_time() {
    let folder = folder_with("archive-two", &[("a.raw", &block(113))]);
    let first = new_file::hold(&folder.join(".lock")).unwrap();
    let expected = format!("{}: another program is at work here", folder.join(".lock").display());
    assert_eq!(refusal(pack_all(&folder)), expected);
    assert_eq!(names(&folder), ["a.raw"]);
    drop(first);
    pack_all(&folder).unwrap();
}

/// Bytes that nobody has seen before, as keys, hashes and signatures are.
struct Noise(u64);

impl Noise {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) % limit
    }

    fn bytes<const COUNT: usize>(&mut self) -> [u8; COUNT] {
        std::array::from_fn(|_| self.below(256) as u8)
    }

    /// One to three coins spent, one to three payments: no address and no key comes back.
    fn payment(&mut self) -> Transaction {
        let inputs = (0..=self.below(3)).map(|_| {
            let (mut signature, mut key) = (self.bytes::<71>(), self.bytes::<33>());
            // Two numbers of 32 bytes, as wallets write them (BIP 66), then what they sign.
            signature[..4].copy_from_slice(&[0x30, 68, 2, 32]);
            signature[4] &= 0x7f;
            signature[36..38].copy_from_slice(&[2, 32]);
            signature[38] &= 0x7f;
            signature[70] = 1;
            key[0] = 2 + key[0] % 2;
            let txid = Txid::from_hash(Hash256::from_bytes(self.bytes()));
            TransactionInput {
                previous_output: OutPoint { txid, output_index: self.below(3) as u32 },
                script_sig: Vec::new(),
                sequence: 0xffff_fffd,
                witness: Witness::from_items([&signature[..], &key]),
            }
        });
        let inputs = inputs.collect();
        let outputs = (0..=self.below(3)).map(|_| TransactionOutput {
            value: SerializedAmount(self.below(1_000_000_000).cast_signed()),
            script_pubkey: [&[0, 20][..], &self.bytes::<20>()].concat().into(),
        });
        let outputs = outputs.collect();
        Transaction { version: 2, inputs, outputs, lock_time: 0 }
    }
}

/// What the page says of a block of 1.5 MB where nothing comes back: only what stands around the hashes and the signatures goes away.
#[test]
fn derived_a_block_where_all_is_new_is_a_sixth_smaller() {
    let mut noise = Noise(1);
    let mut block = Block::decode_exact(&self::block(0)).unwrap();
    block.transactions.extend((0..4_250).map(|_| noise.payment()));
    let bytes = block.encode(TransactionEncoding::WithWitness);
    let smaller = |packed: usize| 100 - 100 * packed / bytes.len();
    let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
    let record = store_block(&bytes, BlockLayout::PackedWhenSmaller, compression).unwrap().record;
    let smallest = compress(
        &encode_block(&bytes).unwrap(),
        &EncoderOptions::new(CompressionLevel::new(19).unwrap()),
    );
    assert_eq!(
        (bytes.len() / 100_000, smaller(record.len()), smaller(smallest.len())),
        (15, 17, 17)
    );
}

#[test]
fn derived_every_block_of_the_sample_comes_back() {
    for line in 0..123 {
        assert!(unpack(&pack(&block(line)).unwrap()).unwrap() == block(line), "line {line}");
    }
}
