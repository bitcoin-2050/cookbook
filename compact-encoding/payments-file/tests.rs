use std::fs;
use std::path::PathBuf;

use super::payments::{PAYMENTS_PER_BLOCK, Reading};
use super::test_folder::TestFolder;
use super::*;

/// The marks at the start of the file, and before each block.
const FILE_MARK_BYTES: usize = 8;
const HEADER_BYTES: usize = 8;

/// A file in a folder of its own for each test.
struct TestFile(PathBuf, #[expect(dead_code, reason = "removes the folder at the end")] TestFolder);

impl TestFile {
    fn new(test: &str) -> Self {
        let folder = TestFolder::new(test);
        Self(folder.0.join("payments.dat"), folder)
    }

    fn read(&self) -> Reading {
        read_payments(&self.0).unwrap()
    }
}

/// Amounts drawn at random, and the kinds of scripts of recent blocks.
fn example_payment(number: u64) -> Payment {
    let hash: Vec<u8> = (0..4).flat_map(|word| scramble(number * 4 + word).to_le_bytes()).collect();
    let script = match number % 10 {
        0..=4 => [&[0x00, 0x14][..], &hash[..20]].concat(),
        5..=7 => [&[0x51, 0x20][..], &hash].concat(),
        8 => [&[0x76, 0xa9, 0x14][..], &hash[..20], &[0x88, 0xac]].concat(),
        _ => [&[0x6a, 0x08][..], b"memo", &hash[..4]].concat(),
    };
    Payment { amount_sats: scramble(number) % 50_000_000, script }
}

fn scramble(seed: u64) -> u64 {
    let mixed = seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed ^ (mixed >> 31)
}

fn example_payments(count: u64) -> Vec<Payment> {
    (0..count).map(example_payment).collect()
}

#[test]
fn passing_payments_come_back_from_the_file() {
    let file = TestFile::new("passing");
    let payments = example_payments(25_000);
    write_payments(&file.0, &payments).unwrap();
    let reading = file.read();
    assert!(reading.payments == payments);
    assert!(reading.damages.is_empty());
}

#[test]
fn breaking_a_changed_bit_costs_one_block_and_gives_no_wrong_payment() {
    let file = TestFile::new("breaking");
    let payments = example_payments(30_000);
    write_payments(&file.0, &payments).unwrap();
    let whole = fs::read(&file.0).unwrap();
    let length = whole[FILE_MARK_BYTES..].first_chunk().unwrap();
    let first_block_ends = FILE_MARK_BYTES + HEADER_BYTES + u32::from_le_bytes(*length) as usize;
    // Each byte of its length too: the two other blocks are found again.
    let in_the_header = FILE_MARK_BYTES..FILE_MARK_BYTES + HEADER_BYTES;
    let in_the_block = (in_the_header.end..first_block_ends).step_by(first_block_ends / 97);
    for position in in_the_header.chain(in_the_block) {
        let mut damaged = whole.clone();
        damaged[position] ^= 0x10;
        fs::write(&file.0, damaged).unwrap();
        let reading = file.read();
        assert!(reading.payments == payments[PAYMENTS_PER_BLOCK..], "position {position}");
        assert_eq!(reading.damages.len(), 1);
        let place = format!("bytes 8 to {first_block_ends}: ");
        assert!(reading.damages[0].starts_with(&place), "{}", reading.damages[0]);
    }
}

/// The first eight bytes say what the file is: a damage there hides no payment.
#[test]
fn breaking_a_damage_in_the_first_bytes_costs_no_payment_and_is_told() {
    let file = TestFile::new("first-bytes");
    let payments = example_payments(20_001);
    write_payments(&file.0, &payments).unwrap();
    let whole = fs::read(&file.0).unwrap();
    for position in 0..FILE_MARK_BYTES {
        let mut damaged = whole.clone();
        damaged[position] ^= 0x10;
        fs::write(&file.0, damaged).unwrap();
        let reading = file.read();
        assert!(reading.payments == payments, "position {position}");
        assert_eq!(reading.damages, ["bytes 0 to 8: cut or damaged"]);
    }
}

#[test]
fn neutral_scripts_of_no_template_are_kept_as_they_are() {
    let file = TestFile::new("neutral");
    let scripts = [vec![], vec![0x51], vec![0xff; 3], vec![0x6a; 10_000]];
    let payments: Vec<Payment> =
        scripts.map(|script| Payment { amount_sats: u64::MAX, script }).to_vec();
    write_payments(&file.0, &payments).unwrap();
    assert_eq!(file.read().payments, payments);
}

/// None, one, and one more than a block holds.
#[test]
fn inverse_what_goes_in_a_file_comes_out() {
    for count in [0, 1, PAYMENTS_PER_BLOCK as u64 + 1] {
        let file = TestFile::new(&format!("inverse-{count}"));
        let size = write_payments(&file.0, &example_payments(count)).unwrap();
        assert_eq!(size, fs::metadata(&file.0).unwrap().len());
        assert_eq!(file.read().payments, example_payments(count));
    }
}

#[test]
fn derived_a_cut_file_gives_its_whole_blocks_and_says_where_it_ends() {
    let file = TestFile::new("derived");
    let payments = example_payments(20_000);
    write_payments(&file.0, &payments).unwrap();
    let whole = fs::read(&file.0).unwrap();
    fs::write(&file.0, &whole[..whole.len() - 1]).unwrap();
    let reading = file.read();
    assert!(reading.payments == payments[..PAYMENTS_PER_BLOCK]);
    assert_eq!(reading.damages.len(), 1);
    let end = format!(" to {}: cut or damaged", whole.len() - 1);
    assert!(reading.damages[0].ends_with(&end), "{}", reading.damages[0]);
}

/// Between two blocks, and after the very first bytes, nothing looks cut: the file showed what was left, and said nothing.
#[test]
fn breaking_a_file_cut_between_two_blocks_is_told() {
    let file = TestFile::new("between");
    let payments = example_payments(30_000);
    write_payments(&file.0, &payments).unwrap();
    let whole = fs::read(&file.0).unwrap();
    let mut ends = vec![FILE_MARK_BYTES];
    while ends[ends.len() - 1] < whole.len() {
        let start = ends[ends.len() - 1];
        let length = u32::from_le_bytes(*whole[start..].first_chunk().unwrap());
        ends.push(start + HEADER_BYTES + length as usize);
    }
    assert_eq!(ends.len(), 4);
    let told = [
        Some("none of its payments can be read"),
        Some("10000 of its 30000 payments can be read"),
        Some("20000 of its 30000 payments can be read"),
        None,
    ];
    for (blocks, (end, told)) in ends.into_iter().zip(told).enumerate() {
        fs::write(&file.0, &whole[..end]).unwrap();
        let reading = file.read();
        assert!(reading.payments == payments[..blocks * PAYMENTS_PER_BLOCK]);
        assert!(reading.damages.is_empty());
        assert_eq!(reading.what_is_missing().as_deref(), told);
    }
}

/// One bit of an amount, in the list that the node gave: the header no longer agrees.
#[test]
fn breaking_an_amount_that_changed_before_it_came_here_is_refused() {
    let line = include_str!("../../sample/blocks.hex").lines().next().unwrap();
    let mut block = hex::decode(line).unwrap();
    let amount = 5_000_000_000_u64.to_le_bytes();
    let place = block.windows(8).position(|bytes| bytes == amount).unwrap();
    block[place + 4] ^= 1;
    let error = payments_of(hex::encode(&block).as_bytes()).unwrap_err().to_string();
    assert_eq!(error, "line 1: a transaction of this block is damaged");
}

/// The outputs of real blocks, against the file and against the coinbase that everybody knows the size of.
#[test]
fn passing_the_payments_of_blocks_are_listed() {
    let file = TestFile::new("blocks");
    let payments = payments_of(include_bytes!("../../sample/blocks.hex").as_slice()).unwrap();
    write_payments(&file.0, &payments).unwrap();
    assert_eq!(file.read().payments, payments);
    assert_eq!(
        line_of(&payments[1], &AddressPrefixes::REGTEST).unwrap(),
        "50.00000000 BTC to bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t"
    );
}

#[test]
fn breaking_a_line_that_is_no_block_is_named() {
    let blocks = include_str!("../../sample/blocks.hex");
    let first = blocks.lines().next().unwrap();
    let error = payments_of(format!("{first}\n{}\n", &first[2..]).as_bytes()).unwrap_err();
    assert!(error.to_string().starts_with("line 2: byte "), "{error}");
}

/// The node did not answer, or `getblock … >> blocks.hex` was played twice.
#[test]
fn breaking_a_text_without_a_block_is_refused_and_one_written_twice_pays_once() {
    for nothing in ["", "\r\n\n"] {
        let error = payments_of(nothing.as_bytes()).unwrap_err();
        assert_eq!(error.to_string(), "there is no block in it");
    }
    let blocks = include_str!("../../sample/blocks.hex");
    let once = payments_of(blocks.as_bytes()).unwrap();
    assert!(payments_of(format!("{blocks}\n{blocks}").as_bytes()).unwrap() == once);
}

#[test]
fn neutral_a_file_that_exists_is_not_replaced() {
    let file = TestFile::new("exists");
    fs::write(&file.0, b"the only copy").unwrap();
    let error = write_payments(&file.0, &example_payments(1)).unwrap_err();
    let expected = format!("{}: there is something of this name already", file.0.display());
    assert_eq!(error.to_string(), expected);
    let error = read_payments(&file.0).err().unwrap();
    assert_eq!(error.to_string(), "this is not a file of payments");
    assert_eq!(fs::read(&file.0).unwrap(), b"the only copy");
}

/// The figures of the page: an amount of eight bytes, a size and a script, against the file.
#[test]
fn derived_a_million_drawn_payments_take_the_room_that_the_page_says() {
    let file = TestFile::new("million");
    let payments = example_payments(1_000_000);
    write_payments(&file.0, &payments).unwrap();
    let plain_bytes: usize = payments.iter().map(|payment| 8 + 1 + payment.script.len()).sum();
    assert_eq!(plain_bytes, 33_700_000);
    assert_eq!(fs::metadata(&file.0).unwrap().len() / 100_000, 258);
}
