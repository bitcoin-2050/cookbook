use std::fs;
use std::io;

use bitcoin2050_block_files::NetworkMagic;

use super::*;

#[path = "../../zstd/shared/one_name.rs"]
mod one_name;
#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

fn chain() -> NodeChain {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap()
}

/// The blocks as the node gave them, in hexadecimal, one a line.
fn block_at(height: usize) -> Vec<u8> {
    let line = include_str!("../../sample/blocks.hex").lines().nth(height).unwrap();
    let digits = line.as_bytes().chunks(2);
    digits.map(|two| u8::from_str_radix(str::from_utf8(two).unwrap(), 16).unwrap()).collect()
}

#[test]
fn passing_a_block_is_taken_out_by_its_height() {
    assert_eq!(take_out(&chain(), "113").unwrap(), (113, block_at(113)));
}

#[test]
fn inverse_its_hash_gives_the_same_block() {
    let chain = chain();
    let hash = chain.block_at(113).unwrap().block_hash.to_string();
    assert_eq!(take_out(&chain, &hash).unwrap(), take_out(&chain, "113").unwrap());
}

#[test]
fn breaking_what_is_not_on_the_chain_is_refused() {
    let refusal = |wanted: &str| take_out(&chain(), wanted).unwrap_err().to_string();
    assert_eq!(refusal("123"), "the chain ends at block 122");
    assert_eq!(refusal(&"00".repeat(32)), "this block is not on the chain");
    assert_eq!(refusal("not a hash"), "`not a hash` is no hash and no height");
    assert_eq!(refusal(""), "`` is no hash and no height");
}

#[test]
fn neutral_the_block_that_lost_is_not_given() {
    let chain = chain();
    let lost = chain.stale_blocks()[0].block_hash.to_string();
    assert_eq!(take_out(&chain, &lost).unwrap_err().to_string(), "this block is not on the chain");
}

#[test]
fn derived_a_block_starts_with_the_hash_of_the_one_before() {
    let chain = chain();
    let (_, bytes) = take_out(&chain, "50").unwrap();
    let before = chain.block_at(49).unwrap().block_hash;
    assert_eq!(bytes[4..36], before.as_hash().as_bytes()[..]);
}

/// Whoever may write in the folder leads what we write over a file of ours: the name that it has until it is whole is easy to guess.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_file_is_not_followed() {
    let folder = std::env::temp_dir().join(format!("save-block-link-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (path, thesis) = (folder.join("block.raw"), folder.join("thesis"));
    fs::write(&thesis, "years of work").unwrap();
    let unfinished = format!("{}.{}.unfinished", path.display(), std::process::id());
    std::os::unix::fs::symlink(&thesis, unfinished).unwrap();
    write_new(&path, b"a block").unwrap();
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(!path.is_symlink());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    fs::remove_dir_all(&folder).unwrap();
}

/// The file of somebody else stays as it was, and a name that cannot be written leaves nothing behind.
#[test]
fn neutral_a_file_already_there_is_left_alone() {
    let folder = std::env::temp_dir().join(format!("save-block-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("block.raw");
    write_new(&path, b"first").unwrap();
    let refusal = write_new(&path, b"second").unwrap_err();
    assert_eq!(refusal.to_string(), "it is there already, and is not replaced");
    assert_eq!(fs::read(&path).unwrap(), b"first");
    let refusal = write_new(&folder.join("no such folder/block.raw"), b"third").unwrap_err();
    assert_eq!(refusal.kind(), io::ErrorKind::NotFound);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(&folder).unwrap();
}

/// Somebody else took the name while the block was being written: theirs stays, and nothing of ours is left.
#[test]
fn breaking_a_file_that_came_meanwhile_is_not_written_over() {
    let folder = std::env::temp_dir().join(format!("save-block-meanwhile-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (ours, name) = (folder.join("ours.unfinished"), folder.join("block.raw"));
    fs::write(&ours, "ours").unwrap();
    fs::write(&name, "theirs").unwrap();
    let refusal = one_block::rename_to_free(&ours, &name).unwrap_err();
    assert_eq!(refusal.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&name).unwrap(), "theirs");
    fs::remove_file(&name).unwrap();
    one_block::rename_to_free(&ours, &name).unwrap();
    assert_eq!(fs::read_to_string(&name).unwrap(), "ours");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn breaking_where_a_file_has_one_name_one_program_alone_takes_it() {
    one_name::one_alone_takes_the_name(one_block::rename_alone);
}

/// One bit of a transaction changed on the disk: the block still has its size, its header and its place.
#[test]
fn breaking_a_block_damaged_on_the_disk_is_not_given() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    let folder = std::env::temp_dir().join(format!("save-block-damaged-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let location = chain().block_at(113).unwrap().location;
    let last_byte = location.block_offset_bytes() + u64::from(location.block_size_bytes) - 1;
    let mut bytes = fs::read(sample.join("blk00000.dat")).unwrap();
    bytes[usize::try_from(last_byte).unwrap()] ^= 1;
    fs::write(folder.join("blk00000.dat"), bytes).unwrap();
    fs::copy(sample.join("xor.dat"), folder.join("xor.dat")).unwrap();
    let chain = NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap();
    let refusal = take_out(&chain, "113").unwrap_err().to_string();
    assert_eq!(refusal, "block 113 is damaged in the files of the node");
    assert_eq!(take_out(&chain, "112").unwrap(), (112, block_at(112)));
    fs::remove_dir_all(&folder).unwrap();
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| {
        command_line::ended("till", Err("prices.csv: line 7 has no price".into()))
    });
    assert_eq!(first, "till: prices.csv: line 7 has no price\n");
}
