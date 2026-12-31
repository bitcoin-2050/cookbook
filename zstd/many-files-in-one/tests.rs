use std::fs;
use std::io::Cursor;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_zstd::seekable::{Reader, Writer};
use bitcoin2050_zstd::stream::refusal_of;
use bitcoin2050_zstd::{CompressionLevel, DecodeError};

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

/// The tiles of a map, as every server of maps has them.
fn map(name: &str) -> TestFolder {
    let folder = TestFolder::new(name);
    for number in 0..60 {
        folder.write(&format!("map/10/{}/{number}.png", number % 3), &tile(number));
    }
    folder.write("map/index.html", b"<html>");
    folder.write("map/empty", b"");
    folder
}

fn packed(folder: &TestFolder) -> Vec<u8> {
    let mut pack = Vec::new();
    assert_eq!(make(&folder.join("map"), &mut pack).unwrap().entries.len(), 62);
    pack
}

/// Up to 1.5 MB, more than one part for the last ones.
fn tile(number: usize) -> Vec<u8> {
    (0..number * 6_400).flat_map(|place| (place * number % 251).to_le_bytes()).step_by(2).collect()
}

fn taken(pack: &[u8], name: &str) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    Pack::open(Cursor::new(pack))?.take(name, &mut content)?;
    Ok(content)
}

#[test]
fn passing_each_file_is_taken_out_alone() {
    let folder = map("many-passing");
    let pack = packed(&folder);
    for number in [59, 0, 31, 1] {
        let name = format!("10/{}/{number}.png", number % 3);
        assert!(taken(&pack, &name).unwrap() == tile(number));
    }
    assert_eq!(taken(&pack, "empty").unwrap(), b"");
    assert_eq!(taken(&pack, "index.html").unwrap(), b"<html>");
}

#[test]
fn breaking_a_missing_name_and_another_file_are_refused() {
    let folder = map("many-breaking");
    let error = refusal(taken(&packed(&folder), "10/0/60.png"));
    assert_eq!(error, "10/0/60.png: no such file in this pack");

    let mut writer = Writer::new(Vec::new(), CompressionLevel::DEFAULT);
    writer.write_all(b"the notes of a meeting\n\n").unwrap();
    let error = refusal(taken(&writer.finish().unwrap(), "empty"));
    assert_eq!(error, "this is not a pack of files, or it was damaged");
}

/// The page says that nothing is left out in silence.
#[test]
fn breaking_an_empty_folder_is_told() {
    let folder = map("many-empty-folder");
    for name in ["map/10/7", "map/11/0/of tomorrow"] {
        fs::create_dir_all(folder.join(name)).unwrap();
    }
    let made = make(&folder.join("map"), io::sink()).unwrap();
    assert_eq!(made.empty_folders, ["10/7", "11/0/of tomorrow"]);
    assert_eq!(made.entries.len(), 62);
}

/// At its end, a pack says where each part is, in a table. One bit there, and another part came out, whole.
#[test]
fn breaking_one_bit_of_the_table_never_gives_another_file() {
    let folder = TestFolder::new("many-table");
    for number in 0..6 {
        folder.write(&format!("map/{number}.png"), &tile(1).repeat(number % 3 + 1));
    }
    let mut pack = Vec::new();
    let entries = make(&folder.join("map"), &mut pack).unwrap().entries;
    for_each_bit_of_the_table(&pack, |bit, mut opened| {
        for entry in &entries {
            let mut content = Vec::new();
            if opened.take(&entry.name, &mut content).is_ok() {
                let original = fs::read(folder.join("map").join(&entry.name)).unwrap();
                assert!(content == original, "bit {bit}: {}", entry.name);
            }
        }
    });
}

/// Three megabytes of names, so that the list has several parts: without one of them, names would be missing in silence.
#[test]
fn breaking_one_bit_of_the_table_never_shortens_the_list() {
    // As `make` writes it, for empty files: they need not be on the disk.
    let list: String =
        (0..15_000).map(|name| format!("0 e3b0c44298fc1c14 {name:0>200}\n")).collect();
    let mut writer = Writer::new(Vec::new(), CompressionLevel::DEFAULT);
    writeln!(writer, "{list}{}", hex::encode(&Sha256::digest(list.as_bytes())[..8])).unwrap();
    let pack = writer.finish().unwrap();
    let entries = Pack::open(Cursor::new(&pack)).unwrap().entries;
    assert_eq!(entries.len(), 15_000);
    for_each_bit_of_the_table(&pack, |bit, opened| {
        assert!(opened.entries == entries, "bit {bit}");
    });
}

/// Changes them one after the other, and gives each pack that still opens. The table has a checksum, that sees them all. Here nobody knows it
/// any more, as in the files of other programs: what the pack itself holds must be enough.
fn for_each_bit_of_the_table(pack: &[u8], check: impl Fn(usize, Pack<Cursor<Vec<u8>>>)) {
    const MARK: &[u8] = b"seek";
    let table = Reader::new(Cursor::new(pack)).unwrap().table().clone();
    let last = table.frame(table.frame_count() - 1).unwrap();
    let table_start = last.compressed_start as usize + last.compressed_bytes as usize;
    let mut pack = pack.to_vec();
    let mark = &mut pack[table_start + 8..][..MARK.len()];
    assert_eq!(mark, MARK);
    mark.reverse();
    for bit in 0..8 * (pack.len() - table_start) {
        let mut damaged = pack.clone();
        damaged[table_start + bit / 8] ^= 1 << (bit % 8);
        if let Ok(opened) = Pack::open(Cursor::new(damaged)) {
            check(bit, opened);
        }
    }
}

/// It had its own beginning in it, under a name that is worth nothing.
#[test]
fn breaking_a_pack_does_not_go_in_itself() {
    let folder = map("many-itself");
    for inside in ["map/map.pack", "map/10/../map.pack"].map(|name| folder.join(name)) {
        let itself = "the pack would hold itself: put it outside of the folder";
        let expected = format!("{}: {itself}", inside.display());
        assert_eq!(refusal(make_file(&folder.join("map"), &inside)), expected);
    }
    let made = make_file(&folder.join("map"), &folder.join("map.pack")).unwrap();
    assert_eq!(made.entries.len(), 62);
}

/// Left out in silence, they would be missed the day the pack is opened.
#[cfg(unix)]
#[test]
fn breaking_what_cannot_be_packed_is_named() {
    use std::os::unix::fs::symlink;
    let folder = map("many-links");
    symlink(folder.join("map/index.html"), folder.join("map/home.html")).unwrap();
    let mut pack = Vec::new();
    make(&folder.join("map"), &mut pack).unwrap();
    assert_eq!(taken(&pack, "home.html").unwrap(), b"<html>");

    let link = folder.join("map/10/again");
    symlink(folder.join("map"), &link).unwrap();
    let error = refusal(make(&folder.join("map"), Vec::new()));
    assert_eq!(error, format!("{}: this is neither a file nor a folder", link.display()));
}

/// A disk on which another program works: it writes in the folder once the list is made.
struct Meanwhile<'folder>(&'folder TestFolder);

impl Write for Meanwhile<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write("map/index.html", b"<HTML>");
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn breaking_a_file_that_changes_meanwhile_makes_no_pack() {
    let folder = map("many-changed");
    let error = refusal(make(&folder.join("map"), Meanwhile(&folder)));
    assert_eq!(error, "index.html: it changed while it was packed");
}

/// `10 511 340.png`: the list has spaces between its words, and the names may have some too.
#[test]
fn neutral_a_name_may_have_spaces() {
    let folder = TestFolder::new("many-spaces");
    for name in ["map/ a b.png", "map/12 34", "map/été/c d"] {
        folder.write(name, name.as_bytes());
    }
    let mut pack = Vec::new();
    make(&folder.join("map"), &mut pack).unwrap();
    for name in [" a b.png", "12 34", "été/c d"] {
        assert_eq!(taken(&pack, name).unwrap(), format!("map/{name}").as_bytes());
    }
}

#[test]
fn neutral_a_damaged_file_leaves_the_others_readable() {
    let folder = map("many-neutral");
    let mut pack = packed(&folder);
    let table = Reader::new(Cursor::new(&pack)).unwrap().table().clone();
    // The last ones in the order of the names are `10/2/8.png`, `empty` and `index.html`.
    let last = table.frame(table.frame_count() - 1).unwrap();
    let place = last.compressed_start + u64::from(last.compressed_bytes) - 1;
    pack[usize::try_from(place).unwrap()] ^= 1;

    let error = taken(&pack, "index.html").unwrap_err();
    assert!(matches!(refusal_of(&error), Some(DecodeError::ChecksumMismatch { .. })), "{error}");
    let said = blame(Path::new("map.zst"), error).to_string();
    assert!(said.starts_with("map.zst: this file is damaged, or zstd did not make it ("), "{said}");
    let full = blame(Path::new("map.zst"), ErrorKind::StorageFull.into()).to_string();
    assert!(!full.contains("map.zst"), "{full}");
    assert!(taken(&pack, "10/2/8.png").unwrap() == tile(8));
    assert!(taken(&pack, "10/2/59.png").unwrap() == tile(59));
}

#[test]
fn inverse_every_file_together_is_the_folder() {
    let folder = map("many-inverse");
    let pack = packed(&folder);
    let mut pack = Pack::open(Cursor::new(&pack)).unwrap();
    for entry in pack.entries.clone() {
        let mut content = Vec::new();
        pack.take(&entry.name, &mut content).unwrap();
        assert!(content == fs::read(folder.join("map").join(&entry.name)).unwrap(), "{entry:?}");
    }
}

#[test]
fn derived_the_same_folder_gives_the_same_pack() {
    let folder = map("many-derived");
    assert!(packed(&folder) == packed(&folder));
}
