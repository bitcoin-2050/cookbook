use std::fs;
use std::path::PathBuf;

use bitcoin2050_primitives::{Block, BlockHash, BlockView, hex};

use super::*;
use archive::HEADING_BYTES;
use test_folder::{TestFolder, refusal};
use whole_block::hash_of_whole;

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

const ARCHIVE_MARK_BYTES: usize = 8;

fn archive_in(folder: &TestFolder) -> PathBuf {
    folder.join("blocks.archive")
}

fn add(folder: &TestFolder, blocks: &[Vec<u8>]) {
    let mut archive = Archive::open_to_add(&archive_in(folder)).unwrap();
    for block in blocks {
        archive.add(block).unwrap();
    }
    archive.save().unwrap();
}

fn read(folder: &TestFolder) -> Archive {
    Archive::open(&archive_in(folder)).unwrap()
}

fn blocks() -> Vec<Vec<u8>> {
    let lines = include_str!("../../sample/blocks.hex").lines();
    lines.map(|line| hex::decode(line).unwrap()).collect()
}

fn hash_of(block: &[u8]) -> BlockHash {
    hash_of_whole(block).unwrap()
}

/// A block with payments, whose signatures are in witnesses.
fn block_with_signatures() -> Vec<u8> {
    blocks().swap_remove(113)
}

#[test]
fn passing_every_block_is_taken_back_by_its_hash() {
    let folder = TestFolder::new("one-passing");
    add(&folder, &blocks()[..60]);
    add(&folder, &blocks()[60..]);
    let mut archive = read(&folder);
    assert_eq!(archive.places.len(), blocks().len());
    for block in blocks() {
        assert!(archive.take(&hash_of(&block)).unwrap() == block);
    }
}

/// `one-file check .`: the system opens a folder, and refuses to read it. Nobody knew what "Is a directory" was about.
#[cfg(unix)]
#[test]
fn breaking_a_folder_in_the_place_of_the_archive_is_named() {
    let folder = TestFolder::new("one-folder");
    let reason = fs::read(&*folder).unwrap_err();
    assert_eq!(refusal(Archive::open(&folder)), format!("{}: {reason}", folder.display()));
}

#[test]
fn breaking_damaged_blocks_and_other_files_are_refused() {
    let folder = TestFolder::new("one-breaking");
    let mut archive = Archive::open_to_add(&archive_in(&folder)).unwrap();
    let whole = block_with_signatures();

    let block = Block::decode_exact(&whole).unwrap();
    let mut signatures = block.transactions[1..].iter().flat_map(|payment| &payment.inputs);
    let signature = signatures.find_map(|input| input.witness.items().next()).unwrap();
    let mut signature_changed = whole.clone();
    let place = whole.windows(signature.len()).position(|bytes| bytes == signature).unwrap();
    signature_changed[place + 20] ^= 1;
    let changed = BlockView::decode_exact(&signature_changed).unwrap();
    assert_eq!(changed.header.block_hash(), hash_of(&whole));
    assert_eq!(refusal(archive.add(&signature_changed)), "a signature of this block is damaged");

    let mut amount_changed = whole.clone();
    let place = whole.windows(8).position(|bytes| bytes == 125_000_000_i64.to_le_bytes()).unwrap();
    amount_changed[place] ^= 1;
    assert_eq!(refusal(archive.add(&amount_changed)), "a transaction of this block is damaged");
    assert!(refusal(archive.add(&whole[..whole.len() - 1])).contains("input ends early"));
    assert!(archive.places.is_empty());

    let notes = folder.write("notes.txt", b"my notes, not an archive");
    let expected = format!("{}: this is not an archive of blocks", notes.display());
    assert_eq!(refusal(Archive::open_to_add(&notes).map(|_| ())), expected);
    assert_eq!(fs::read(&notes).unwrap(), b"my notes, not an archive");
}

/// One bit of the length of the fourth block. Taken for a power cut, it would put all the others away.
#[test]
fn breaking_a_damaged_heading_costs_that_block_alone() {
    let folder = TestFolder::new("one-heading");
    add(&folder, &blocks());
    let path = archive_in(&folder);
    let fourth = read(&folder).in_order()[3].1;
    for back in [6, 20, HEADING_BYTES as u64, 2] {
        let mut damaged = fs::read(&path).unwrap();
        let place = usize::try_from(fourth.offset - back).unwrap();
        damaged[place] ^= 1;
        fs::write(&path, &damaged).unwrap();

        let mut archive = read(&folder);
        assert_eq!((archive.places.len(), archive.damaged.len()), (blocks().len() - 1, 1));
        assert!(archive.take(&hash_of(&blocks()[122])).unwrap() == blocks()[122]);
        add(&folder, &[]);
        let names = ["blocks.archive", "blocks.archive.lock"];
        assert_eq!(folder.names(), names, "nothing was put away");
        damaged[place] ^= 1;
        fs::write(&path, &damaged).unwrap();
    }
    // The list, given again, brings the block back.
    let mut damaged = fs::read(&path).unwrap();
    damaged[usize::try_from(fourth.offset - 6).unwrap()] ^= 1;
    fs::write(&path, &damaged).unwrap();
    add(&folder, &blocks());
    assert_eq!(read(&folder).places.len(), blocks().len());
    assert!(refusal(check(&path)).starts_with("the disk has damaged this archive"));
}

/// The first bytes of the archive, one bit of a heading, a place written over, bytes that are missing, others that came from nowhere, the
/// end that is gone: after a repair, everything is there, and `check` is content.
#[test]
fn breaking_whatever_the_disk_did_a_repair_ends_it() {
    let folder = TestFolder::new("one-every");
    add(&folder, &blocks());
    let path = archive_in(&folder);
    let list = folder.write("blocks.hex", include_bytes!("../../sample/blocks.hex"));
    let whole = fs::read(&path).unwrap();
    let start_of = |number: usize| {
        usize::try_from(read(&folder).in_order()[number].1.offset).unwrap() - HEADING_BYTES
    };
    let (fourth, fifth) = (start_of(3), start_of(4));
    let one_bit = |place: usize| {
        let mut damaged = whole.clone();
        damaged[place] ^= 1;
        damaged
    };
    let mut written_over = whole.clone();
    written_over[fourth - 10..fifth + 60].fill(0);
    let without = |from: usize, to: usize| [&whole[..from], &whole[to..]].concat();
    let with_more = |place: usize| [&whole[..place], b"0123456789", &whole[place..]].concat();
    for (what, most_lost, damaged) in [
        ("the mark of the archive", 0, one_bit(3)),
        ("a heading", 1, one_bit(fourth + 9)),
        ("a block", 1, one_bit(fourth + HEADING_BYTES + 30)),
        ("three blocks written over", 3, written_over),
        ("three bytes less in a block", 1, without(fifth - 40, fifth - 37)),
        ("a heading less", 3, without(fourth - 5, fifth + 5)),
        ("ten bytes more in a block", 1, with_more(fifth - 40)),
        ("ten bytes more between two", 1, with_more(fifth)),
        ("the end", 6, whole[..whole.len() - 1_000].to_vec()),
    ] {
        fs::write(&path, &damaged).unwrap();
        let told = refusal(check(&path));
        assert!(
            told.contains("one-file repair") || told.contains("one-file add"),
            "{what}: {told}"
        );
        let mut archive = read(&folder);
        let lost = blocks().into_iter().filter(|block| {
            let taken = archive.take(&hash_of(block)).ok();
            assert!(taken.as_ref().is_none_or(|taken| taken == block), "{what}");
            taken.is_none()
        });
        let lost = lost.count();
        assert!(lost <= most_lost, "{what}: {lost} blocks");
        drop(archive);
        repair(&path, Some(&list)).unwrap();
        check(&path).unwrap();
        let mut archive = read(&folder);
        for block in blocks() {
            assert!(archive.take(&hash_of(&block)).unwrap() == block, "{what}");
        }
    }
}

/// Nobody has another copy. The block is whole behind its heading: it comes back by itself.
#[test]
fn breaking_a_heading_alone_is_repaired_without_a_list() {
    let folder = TestFolder::new("one-alone");
    add(&folder, &blocks());
    let path = archive_in(&folder);
    let place = read(&folder).places[&hash_of(&blocks()[113])];
    let mut damaged = fs::read(&path).unwrap();
    damaged[usize::try_from(place.offset).unwrap() - 6] ^= 1;
    fs::write(&path, &damaged).unwrap();
    let hash = hash_of(&blocks()[113]);
    assert_eq!(refusal(read(&folder).take(&hash)), format!("{hash}: no such block"));
    repair(&path, None).unwrap();
    check(&path).unwrap();
    assert!(read(&folder).take(&hash).unwrap() == blocks()[113]);
}

/// `add` leaves out what is there already. Without `repair`, a damaged block would stay so for ever.
#[test]
fn breaking_a_damaged_block_is_found_and_put_back() {
    let folder = TestFolder::new("one-repair");
    add(&folder, &blocks());
    let path = archive_in(&folder);
    let hash = hash_of(&blocks()[113]);
    let place = read(&folder).places[&hash];
    let mut damaged = fs::read(&path).unwrap();
    damaged[usize::try_from(place.offset).unwrap() + place.length / 2] ^= 1;
    fs::write(&path, &damaged).unwrap();

    let error = refusal(read(&folder).take(&hash));
    assert_eq!(error, format!("{hash}: damaged by the disk"));
    let advice = "put them back with: one-file repair <archive> <blocks.hex>";
    assert_eq!(refusal(check(&path)), advice);

    let mut archive = Archive::open_to_add(&path).unwrap();
    let repaired = blocks().iter().filter(|block| archive.repair(block).unwrap()).count();
    archive.save().unwrap();
    drop(archive);
    assert_eq!(repaired, 1);
    check(&path).unwrap();
    assert!(read(&folder).take(&hash).unwrap() == blocks()[113]);
}

/// Whoever adds keeps the archive open for hours. Its blocks can be taken out all the same.
#[test]
fn neutral_the_archive_is_read_while_another_program_adds() {
    let folder = TestFolder::new("one-reader");
    let mut writer = Archive::open_to_add(&archive_in(&folder)).unwrap();
    for (count, block) in (1..).zip(&blocks()[..3]) {
        writer.add(block).unwrap();
        let mut reader = read(&folder);
        assert_eq!(reader.places.len(), count);
        assert!(reader.take(&hash_of(block)).unwrap() == *block);
    }
}

/// The file is copied to a disk that is full, or a program is killed, right after a block: every block that is left is good, and those that
/// followed are gone. The end is missing, and it is said.
#[test]
fn breaking_an_archive_cut_between_two_blocks_is_no_whole_one() {
    let folder = TestFolder::new("one-between");
    let path = archive_in(&folder);
    let list = folder.write("blocks.hex", include_bytes!("../../sample/blocks.hex"));
    add(&folder, &blocks());
    let whole = fs::read(&path).unwrap();
    let places = read(&folder).in_order();
    let end_of = |number: usize| {
        let place = places[number].1;
        usize::try_from(place.offset).unwrap() + place.length
    };
    let expected = "the end of this archive is missing: a program was stopped while it added blocks, or the file was cut. Give your \
                    blocks again with: one-file add <archive> <blocks.hex>";
    for size in [ARCHIVE_MARK_BYTES, end_of(0), end_of(60), end_of(122), whole.len() - 1] {
        fs::write(&path, &whole[..size]).unwrap();
        assert_eq!(refusal(check(&path)), expected, "cut at {size}");
        for block in blocks() {
            Archive::open_to_add(&path).unwrap().add(&block).unwrap();
        }
        assert_eq!(refusal(check(&path)), expected, "not saved yet");
        add(&folder, &blocks());
        check(&path).unwrap();
        assert!(fs::read(&path).unwrap() == whole);
    }
    // On a disk where nothing can be written, not even the lock.
    fs::write(&path, &whole[..end_of(60)]).unwrap();
    fs::remove_file(folder.join("blocks.archive.lock")).unwrap();
    fs::create_dir(folder.join("blocks.archive.lock")).unwrap();
    assert_eq!(refusal(check(&path)), expected);
    fs::remove_dir(folder.join("blocks.archive.lock")).unwrap();
    // Without the end, a repair cannot say how many there were, and with it, it can.
    repair(&path, Some(&list)).unwrap();
    check(&path).unwrap();
}

/// One whole block is gone from the middle, its heading too: what is left looks like an archive of 122 blocks.
#[test]
fn breaking_a_block_taken_out_with_its_heading_is_missed() {
    let folder = TestFolder::new("one-out");
    let list = folder.write("blocks.hex", include_bytes!("../../sample/blocks.hex"));
    add(&folder, &blocks());
    let path = archive_in(&folder);
    let place = read(&folder).places[&hash_of(&blocks()[60])];
    let mut bytes = fs::read(&path).unwrap();
    let start = usize::try_from(place.offset).unwrap();
    bytes.drain(start - HEADING_BYTES..start + place.length);
    fs::write(&path, &bytes).unwrap();
    let expected =
        "this archive has 122 blocks, and had 123: put the others back with one-file repair";
    assert_eq!(refusal(check(&path)), expected);
    repair(&path, Some(&list)).unwrap();
    check(&path).unwrap();
    assert!(read(&folder).take(&hash_of(&blocks()[60])).unwrap() == blocks()[60]);
}

/// A lock that is a link would make a file where somebody else wants one, `/etc/nologin` for example.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_file_is_not_followed() {
    let folder = TestFolder::new("one-link");
    let (path, elsewhere) = (archive_in(&folder), folder.join("elsewhere"));
    for ours in [with_ending(&path, ".lock"), path.clone()] {
        std::os::unix::fs::symlink(&elsewhere, &ours).unwrap();
        assert!(refusal(Archive::open_to_add(&path)).contains("a link"), "{}", ours.display());
        assert!(!elsewhere.exists());
        fs::remove_file(ours).unwrap();
    }
}

/// A link there is nobody who adds: an archive whose end is missing passed for one that somebody was writing.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_lock_hides_no_missing_end() {
    let folder = TestFolder::new("one-hidden");
    let path = archive_in(&folder);
    add(&folder, &blocks()[..2]);
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
    let lock = with_ending(&path, ".lock");
    fs::remove_file(&lock).unwrap();
    std::os::unix::fs::symlink(folder.write("elsewhere", b""), lock).unwrap();
    let refused = refusal(check(&path));
    assert!(refused.starts_with("the end of this archive is missing"), "{refused}");
}

/// Whoever adds now has not written the end yet: nothing is wrong.
#[test]
fn neutral_the_end_is_not_missing_while_another_program_adds() {
    let folder = TestFolder::new("one-adding");
    add(&folder, &blocks()[..2]);
    let mut writer = Archive::open_to_add(&archive_in(&folder)).unwrap();
    writer.add(&blocks()[2]).unwrap();
    check(&archive_in(&folder)).unwrap();
}

/// A block whose heading was damaged is lost, and nobody has it any more. The archive knows how many it had.
#[test]
fn breaking_a_repair_that_leaves_a_block_out_says_so() {
    let folder = TestFolder::new("one-short");
    add(&folder, &blocks());
    let path = archive_in(&folder);
    let place = read(&folder).places[&hash_of(&blocks()[113])];
    let start = usize::try_from(place.offset).unwrap();
    let mut damaged = fs::read(&path).unwrap();
    damaged[start - 6] ^= 1;
    damaged[start + place.length / 2] ^= 1;
    fs::write(&path, &damaged).unwrap();
    let expected = "the archive has 122 blocks now, and had 123: give a list that has the others";
    assert_eq!(refusal(repair(&path, None)), expected);
    // What cannot be brought back is said once, and does not make each check fail for ever.
    check(&path).unwrap();
    assert_eq!(read(&folder).saved_count, Some(122));
}

/// Blocks are added while one is lost, and nobody has repaired anything yet: the archive cannot say any more how many it must have.
#[test]
fn derived_an_archive_with_a_damage_does_not_count_its_blocks() {
    let folder = TestFolder::new("one-uncounted");
    add(&folder, &blocks()[..100]);
    assert_eq!(read(&folder).saved_count, Some(100));
    let path = archive_in(&folder);
    let start = usize::try_from(read(&folder).in_order()[50].1.offset).unwrap();
    let mut damaged = fs::read(&path).unwrap();
    damaged[start - 6] ^= 1;
    fs::write(&path, &damaged).unwrap();
    add(&folder, &blocks()[100..]);
    assert_eq!((read(&folder).places.len(), read(&folder).saved_count), (122, Some(0)));
    repair(&path, None).unwrap();
    assert_eq!((read(&folder).places.len(), read(&folder).saved_count), (123, Some(123)));
}

/// Wherever the power went off, the blocks before are there, and the next ones go in.
#[test]
fn neutral_a_block_cut_at_the_end_costs_that_block_alone() {
    let folder = TestFolder::new("one-neutral");
    let path = archive_in(&folder);
    add(&folder, &blocks()[..2]);
    let two = usize::try_from(fs::metadata(&path).unwrap().len()).unwrap() - HEADING_BYTES;
    add(&folder, &blocks()[2..3]);
    let three = fs::read(&path).unwrap();
    let last_byte = three.len() - HEADING_BYTES - 1;
    for (count, size) in (1..).zip([two + 1, two + HEADING_BYTES, last_byte]) {
        fs::write(&path, &three[..size]).unwrap();
        assert_eq!(read(&folder).places.len(), 2, "cut at {size}");
        add(&folder, &blocks()[2..4]);
        let mut archive = read(&folder);
        assert_eq!(archive.places.len(), 4, "cut at {size}");
        assert!(archive.take(&hash_of(&blocks()[3])).unwrap() == blocks()[3]);
        // What was cut is kept, each time in a file of its own.
        assert_eq!(folder.names().len(), 2 + count);
    }
}

/// The disk was full: half a block went in, and `save` wrote the end over its first bytes. What was left behind the end passed for damage, for ever.
#[test]
fn breaking_half_a_block_of_a_full_disk_is_no_damage() {
    let folder = TestFolder::new("one-full-disk");
    let path = archive_in(&folder);
    let mut archive = Archive::open_to_add(&path).unwrap();
    archive.add(&blocks()[0]).unwrap();
    let mut other_hand = fs::OpenOptions::new().append(true).open(&path).unwrap();
    std::io::Write::write_all(&mut other_hand, &blocks()[1][..200]).unwrap();
    let size = archive.save().unwrap();
    drop(archive);

    assert_eq!(fs::metadata(&path).unwrap().len(), size);
    assert_eq!((read(&folder).places.len(), read(&folder).damaged.len()), (1, 0));
    add(&folder, &blocks()[1..3]);
    assert_eq!((read(&folder).places.len(), read(&folder).damaged.len()), (3, 0));
    assert!(!folder.names().iter().any(|name| name.contains(".cut")), "{:?}", folder.names());
}

#[test]
fn neutral_a_name_that_ends_in_cut_and_a_file_cut_at_its_start_are_no_trap() {
    let folder = TestFolder::new("one-names");
    let path = folder.join("blocks.cut");
    let mut archive = Archive::open_to_add(&path).unwrap();
    for block in &blocks()[..5] {
        archive.add(block).unwrap();
    }
    drop(archive);
    let whole = fs::read(&path).unwrap();
    fs::write(&path, &whole[..whole.len() - 1]).unwrap();
    assert_eq!(Archive::open_to_add(&path).unwrap().places.len(), 4);
    assert_eq!(folder.names(), ["blocks.cut", "blocks.cut.cut", "blocks.cut.lock"]);

    for size in 0..ARCHIVE_MARK_BYTES {
        fs::write(&path, &whole[..size]).unwrap();
        assert_eq!(Archive::open_to_add(&path).unwrap().places.len(), 0, "cut at {size}");
    }
}

#[test]
fn inverse_a_block_added_again_takes_no_room() {
    let folder = TestFolder::new("one-inverse");
    add(&folder, &blocks()[..10]);
    let before = fs::read(archive_in(&folder)).unwrap();
    add(&folder, &blocks()[..10]);
    assert!(fs::read(archive_in(&folder)).unwrap() == before);
}

#[test]
fn derived_a_bit_changed_on_the_disk_never_gives_another_block() {
    let folder = TestFolder::new("one-derived");
    let (path, block) = (archive_in(&folder), block_with_signatures());
    add(&folder, std::slice::from_ref(&block));
    let whole = fs::read(&path).unwrap();
    for position in ARCHIVE_MARK_BYTES..whole.len() {
        let mut damaged = whole.clone();
        damaged[position] ^= 0x10;
        fs::write(&path, damaged).unwrap();
        let taken = read(&folder).take(&hash_of(&block)).ok();
        assert!(taken.as_ref().is_none_or(|taken| *taken == block), "byte {position}");
        // A few bits of a compressed frame say nothing: the block is still right.
        assert!(check(&path).is_err() || taken.is_some(), "byte {position}");
    }
}

/// "1 blocks were put back".
#[test]
fn derived_one_block_is_not_said_as_several() {
    assert_eq!([0, 1, 2].map(counted), ["0 blocks", "1 block", "2 blocks"]);
    assert_eq!(good_ones(1, 1), "1 block, 1 good");
    assert_eq!(good_ones(123, 122), "123 blocks, 122 good");
}
