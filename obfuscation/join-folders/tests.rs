use std::fs;
use std::path::PathBuf;

use bitcoin2050_obfuscation::{read_key_file, read_or_create_key_file};
use bitcoin2050_primitives::{Sha256, hex};

use super::*;
use join::{Joined, Originals, remove_once_same};
use test_folder::{TestFolder, refusal};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

const KEY_FILE: &str = "xor.dat";
const COPY_FILE: &str = "xor.dat.copy";
const NOT_ITS_NAME: &str = "it is not what its name says: the disk has changed it, or the key. To copy it as it is, start again with --masked";

/// Two folders, each with its key.
struct TestFolders(TestFolder);

impl TestFolders {
    fn new(name: &str) -> Self {
        let folders = Self(TestFolder::new(name));
        // Under one key out of some thousands, a short note would read with its mask too, and be left out.
        folders.set_key("one", &[0x91, 0xa2, 0xb3, 0xc4, 0xd5, 0xe6, 0xf7, 0x88]);
        folders.set_key("two", &[0xf1, 0xe2, 0xd3, 0xc4, 0xb5, 0xa6, 0x97, 0x8f]);
        folders.write("one", "photo.jpg", &long_file());
        folders.write("one", "2025/note.txt", b"the same note");
        folders.write("two", "2025/note.txt", b"the same note");
        folders
    }

    /// And its copy, as each program of the page keeps it.
    fn set_key(&self, folder: &str, key: &[u8]) {
        for name in [KEY_FILE, COPY_FILE] {
            self.0.write(&format!("{folder}/{name}"), key);
        }
    }

    fn at(&self, folder: &str) -> PathBuf {
        self.0.join(folder)
    }

    fn write(&self, folder: &str, name: &str, content: &[u8]) {
        fs::create_dir_all(self.at(folder)).unwrap();
        let key = read_or_create_key_file(&self.at(folder).join(KEY_FILE)).unwrap();
        self.0.write(&format!("{folder}/{name}"), &key.applied_to_file(content.to_vec()));
    }

    fn read(&self, folder: &str, name: &str) -> Vec<u8> {
        let key = read_key_file(&self.at(folder).join(KEY_FILE)).unwrap().unwrap();
        key.applied_to_file(fs::read(self.at(folder).join(name)).unwrap())
    }

    fn join(&self, from: &str, into: &str) -> Result<Joined, Box<dyn std::error::Error>> {
        join(&self.at(from), &self.at(into), Originals::Keep)
    }
}

/// Each file with a sum of what is in it.
fn contents_of(folders: &TestFolders, folder: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for entry in fs::read_dir(folders.at(folder)).unwrap() {
        let path = entry.unwrap().path();
        let sum = path.is_file().then(|| hex::encode(&Sha256::digest(&fs::read(&path).unwrap())));
        lines.push(format!("{} {sum:?}", path.display()));
    }
    lines.sort();
    lines
}

fn long_file() -> Vec<u8> {
    (0..40_000_u32).flat_map(u32::to_le_bytes).collect()
}

fn joined(copied: usize, already_there: usize) -> Joined {
    Joined { copied, already_there, left_out: Vec::new() }
}

#[test]
fn passing_the_files_of_one_are_read_with_the_key_of_the_other() {
    let folders = TestFolders::new("join-passing");
    folders.write("one", "2026/may/list.txt", b"in a folder of a folder");
    let key = fs::read(folders.at("two").join(KEY_FILE)).unwrap();
    assert_eq!(folders.join("one", "two").unwrap(), joined(2, 1));
    assert!(folders.read("two", "photo.jpg") == long_file());
    assert_eq!(folders.read("two", "2026/may/list.txt"), b"in a folder of a folder");
    assert_eq!(fs::read(folders.at("two").join(KEY_FILE)).unwrap(), key);
}

#[test]
fn breaking_a_missing_key_is_named_and_none_is_drawn() {
    for (gone, words) in [("one", "no such key"), ("two", "xor.dat.copy in its place")] {
        let folders = TestFolders::new(&format!("join-breaking-{gone}"));
        let key = folders.at(gone).join(KEY_FILE);
        fs::remove_file(&key).unwrap();
        let error = refusal(folders.join("one", "two"));
        assert!(error.starts_with(&key.display().to_string()) && error.ends_with(words), "{error}");
        assert!(!key.exists());
    }
}

/// A disk that lost the key gives zeros: all the files would be copied as noise.
#[test]
fn breaking_a_key_of_zeros_is_refused() {
    for lost in ["one", "two"] {
        let folders = TestFolders::new(&format!("join-zeros-{lost}"));
        let key = folders.at(lost).join(KEY_FILE);
        fs::write(&key, [0; 8]).unwrap();
        let expected = format!(
            "{0} holds zeros, which mask nothing: copy {0}.copy in its place",
            key.display()
        );
        assert_eq!(refusal(folders.join("one", "two")), expected);
    }
}

#[test]
fn breaking_a_folder_does_not_go_in_itself() {
    let folders = TestFolders::new("join-itself");
    let (one, inside) = (folders.at("one"), folders.at("one").join("all"));
    let expected = format!("{} is inside {}", inside.display(), one.display());
    assert_eq!(refusal(join(&one, &inside, Originals::Keep)), expected);
    assert!(!inside.exists());
}

/// The mask of a file that has none would be put on in place of being taken off, and the copy would be noise.
#[test]
fn breaking_a_file_that_was_never_masked_is_told_and_not_copied() {
    let folders = TestFolders::new("join-plain");
    let image = [&b"\x89PNG\r\n\x1a\n"[..], &long_file()].concat();
    let plain: [(&str, &[u8]); 3] = [
        ("2025/a note.txt", "to do: write to the customer of the café".as_bytes()),
        (".DS_Store", b"\x00\x00\x00\x01Bud1\x00\x00\x10\x00\x00\x00\x08\x00"),
        ("logo.png", &image),
    ];
    for (name, content) in plain {
        folders.0.write(&format!("one/{name}"), content);
    }
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!((result.copied, result.already_there), (1, 1));
    let mut names = Vec::new();
    for told in &result.left_out {
        names.push(told.strip_suffix(": not masked, copy it yourself").unwrap());
    }
    names.sort_unstable();
    let by_system = |name: &str| name.replace('/', std::path::MAIN_SEPARATOR_STR);
    let mut expected =
        plain.map(|(name, _)| folders.at("one").join(by_system(name)).display().to_string());
    expected.sort_unstable();
    assert_eq!(names, expected);
    for (name, content) in plain {
        assert!(fs::read(folders.at("one").join(name)).unwrap() == content);
        assert!(!folders.at("two").join(name).exists());
    }
}

/// The disk is nearly full: each file leaves the first folder once it is whole in the second.
#[test]
fn passing_files_that_move_need_the_room_of_one() {
    let folders = TestFolders::new("join-move");
    folders.write("one", "2025/other.txt", b"mine");
    folders.write("two", "2025/other.txt", b"theirs");
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!((result.copied, result.already_there, result.left_out.len()), (1, 1, 1));
    assert!(folders.read("two", "photo.jpg") == long_file());
    // What is in both goes from the first, and what differs stays.
    assert!(!folders.at("one").join("photo.jpg").exists());
    assert!(!folders.at("one").join("2025/note.txt").exists());
    assert_eq!(folders.read("one", "2025/other.txt"), b"mine");
}

/// Left out in silence, it would go with the first folder.
#[cfg(unix)]
#[test]
fn breaking_a_link_is_told() {
    let folders = TestFolders::new("join-link");
    let link = folders.at("one").join("best.jpg");
    std::os::unix::fs::symlink("photo.jpg", &link).unwrap();
    let result = folders.join("one", "two").unwrap();
    assert_eq!(result.left_out, [format!("{}: not a file, copy it yourself", link.display())]);
    // It said "2 of 2 failed", as if nothing had come.
    assert_eq!(result.to_string(), "copied: 1, there already: 1, left out: 1");
}

#[test]
fn neutral_another_file_under_the_same_name_stays_as_it_is() {
    let folders = TestFolders::new("join-neutral");
    folders.write("one", "2025/note.txt", b"another note!");
    let result = folders.join("one", "two").unwrap();
    let place = folders.at("two").join("2025").join("note.txt");
    assert_eq!(result.left_out, [format!("{}: another file has this name", place.display())]);
    assert_eq!(folders.read("one", "2025/note.txt"), b"another note!");
    assert_eq!(folders.read("two", "2025/note.txt"), b"the same note");
}

#[test]
fn inverse_a_new_folder_gets_a_new_key_and_the_same_files() {
    let folders = TestFolders::new("join-inverse");
    // The third key is drawn: under the name of an upload, a note is never doubted.
    let name = hex::encode(&Sha256::digest(b"the same note"));
    let (note, upload) = (folders.at("one/2025/note.txt"), folders.at("one").join(name));
    fs::rename(note, upload).unwrap();
    assert_eq!(folders.join("one", "three").unwrap(), joined(2, 0));
    assert_eq!(folders.join("three", "one").unwrap(), joined(0, 2));
    let key = |folder: &str| fs::read(folders.at(folder).join(KEY_FILE)).unwrap();
    assert_ne!(key("one"), key("three"));
}

/// Each stop leaves the half of a film, in whatever folder it was: nobody would look for it there.
#[test]
fn derived_what_a_stop_left_goes_away_in_every_folder() {
    let folders = TestFolders::new("join-left");
    let left = "film.mp4.0123456789abcdef.unfinished";
    for place in ["two", "two/2025", "two/2026/may"] {
        folders.0.write(&format!("{place}/{left}"), b"half");
    }
    // Another program is writing this one.
    let coming = folders.0.write("two/2025/list.txt.0123456789abcdef.unfinished", b"half");
    let writer = fs::File::open(&coming).unwrap();
    writer.lock().unwrap();
    assert_eq!(folders.join("one", "two").unwrap(), joined(1, 1));
    for place in ["two", "two/2025", "two/2026/may"] {
        assert!(!folders.at(place).join(left).exists(), "{place}");
    }
    assert!(coming.exists());
}

/// "ok", with a mask taken off that it never had, is two letters too, once out of seven: the note would be lost, and nobody told.
#[test]
fn breaking_a_note_of_a_few_letters_is_never_spoiled() {
    let folders = TestFolders(TestFolder::new("join-short"));
    // Without this mask, the first four letters of a note are other letters, and what follows them is no text.
    folders.set_key("one", &[1, 2, 3, 4, 0x9c, 0x9c, 0x9c, 0x9c]);
    folders.write("one", "photo.jpg", &long_file());
    let notes: Vec<(String, String)> = (0..400_usize)
        .map(|number| {
            (format!("one/{number}.txt"), "ok, call Ada".chars().take(1 + number % 8).collect())
        })
        .collect();
    for (name, note) in &notes {
        folders.0.write(name, note.as_bytes());
    }
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!((result.copied, result.already_there, result.left_out.len()), (1, 0, 400));
    for (name, note) in &notes {
        assert_eq!(fs::read_to_string(folders.at(name)).unwrap(), *note);
    }
    let both_ways = "it reads with a mask and without one: look at it, and copy it yourself";
    let is_told = |told: &&String| told.ends_with(both_ways);
    assert_eq!(result.left_out.iter().filter(is_told).count(), 200);
}

/// The name of an upload says that `keep-uploads` masked it, however short it is. And there is nothing to mask in an empty file.
#[test]
fn neutral_short_files_that_are_masked_are_not_doubted() {
    let folders = TestFolders(TestFolder::new("join-uploads"));
    folders.set_key("one", &[1, 2, 3, 4, 5, 6, 7, 8]); // "ok" is "ni" with this mask
    let name = hex::encode(&Sha256::digest(b"ok"));
    for number in 0..200 {
        folders.write("one", &format!("{number}/{name}"), b"ok");
    }
    folders.write("one", "empty.txt", b"");
    assert_eq!(folders.join("one", "two").unwrap(), joined(201, 0));
    assert_eq!(folders.read("two", &format!("199/{name}")), b"ok");
}

/// Stopped in the middle of a file, then started again.
#[test]
fn derived_what_a_stop_left_is_done_again() {
    let folders = TestFolders::new("join-derived");
    folders.0.write("two/photo.jpg.0123456789abcdef.unfinished", b"half");
    assert_eq!(folders.join("one", "two").unwrap(), joined(1, 1));
    assert!(folders.read("two", "photo.jpg") == long_file());
    assert_eq!(folders.join("one", "two").unwrap(), joined(0, 2));
    let date = |folder: &str| {
        fs::metadata(folders.at(folder).join("photo.jpg")).unwrap().modified().unwrap()
    };
    assert_eq!(date("one"), date("two"));
}

/// Bytes without any order, as those of a file that is encrypted. The same ones at each run.
fn like_chance(length: usize) -> Vec<u8> {
    let digests = (0..=u32::MAX).flat_map(|number| Sha256::digest(&number.to_le_bytes()));
    digests.take(length).collect()
}

/// What people put in a folder by hand: a photo of a telephone, a table for a spreadsheet, a database.
fn files_of_many_kinds() -> [(&'static str, Vec<u8>); 6] {
    let in_utf_16 = "\u{feff}time;celsius\r\n2026-07-14 04:00;-19,5\r\n".repeat(200);
    let chance = like_chance(40_000);
    [
        ("IMG_1234.jpg", [&b"\xff\xd8\xff\xe1\x5a\x12Exif\0\0MM\0*"[..], &chance].concat()),
        ("measures.csv.gz", [&b"\x1f\x8b\x08\x08\x12\x34\x56\x78\x00\x03"[..], &chance].concat()),
        ("pallet.webp", [&b"RIFF\x24\x9c\x01\x00WEBPVP8 "[..], &chance].concat()),
        ("excel.csv", in_utf_16.encode_utf16().flat_map(u16::to_le_bytes).collect()),
        ("measures.db", [&b"SQLite format 3\0\x10\0\x01\x01"[..], &chance].concat()),
        // No program of ours knows this one, and it has eight zeros in a row somewhere.
        ("probe.dat", [&chance[..30_000], &[0; 16], &chance[30_000..]].concat()),
    ]
}

/// They came out as noise in the second folder, and were gone from the first one: nobody had them any more.
#[test]
fn breaking_a_photo_or_a_table_in_plain_is_never_spoiled() {
    let folders = TestFolders::new("join-kinds");
    let plain = files_of_many_kinds();
    for (name, content) in &plain {
        folders.0.write(&format!("one/{name}"), content);
    }
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!((result.copied, result.already_there), (1, 1), "{result:?}");
    for (name, content) in &plain {
        let place = folders.at("one").join(name);
        let told = format!("{}: not masked, copy it yourself", place.display());
        assert!(result.left_out.contains(&told), "{name}: {:?}", result.left_out);
        assert!(fs::read(&place).unwrap() == *content, "{name}");
        assert!(!folders.at("two").join(name).exists(), "{name}");
    }
}

#[test]
fn passing_files_of_many_kinds_move_when_they_are_masked() {
    let folders = TestFolders::new("join-kinds-masked");
    let files = files_of_many_kinds();
    for (name, content) in &files {
        folders.write("one", name, content);
    }
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!(result.left_out, Vec::<String>::new());
    for (name, content) in &files {
        assert!(folders.read("two", name) == *content, "{name}");
        assert!(!folders.at("one").join(name).exists(), "{name}");
    }
}

/// A file that is encrypted looks like chance, with a mask and without one.
#[test]
fn breaking_a_file_of_which_nobody_can_tell_stays_and_is_named() {
    let folders = TestFolders::new("join-doubt");
    let place = folders.0.write("one/safe.bin", &like_chance(40_000));
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    let words =
        "nobody can tell whether it is masked: look at it, and start again with --masked if it is";
    assert_eq!(result.left_out, [format!("{}: {words}", place.display())]);
    assert!(fs::read(&place).unwrap() == like_chance(40_000));
    assert!(!folders.at("two").join("safe.bin").exists());
}

/// A log that the disk changed in its middle begins well. It was copied and removed without a word, and the good copy went with the other server.
#[test]
fn breaking_an_upload_that_the_disk_has_changed_is_told_however_well_it_begins() {
    let folders = TestFolders::new("join-damaged-log");
    let log = b"2026-07-14 10:05 GET /cart 200\n".repeat(100);
    let mut damaged = log.clone();
    damaged[2_000] ^= 1;
    let name = hex::encode(&Sha256::digest(&log));
    folders.write("one", &name, &damaged);
    let place = folders.at("one").join(&name);
    let told = NOT_ITS_NAME;
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!(result.left_out, [format!("{}: {told}", place.display())]);
    assert!(place.exists() && !folders.at("two").join(&name).exists());
}

/// Without a move too: "left out: 0" is what the page waits for before it has the first folder removed.
#[test]
fn breaking_a_name_that_is_not_the_print_of_its_file_is_never_silent() {
    let folders = TestFolders::new("join-wrong-print");
    let name = "0".repeat(64);
    folders.write("one", &name, b"a note that has another print");
    let result = folders.join("one", "two").unwrap();
    let told = NOT_ITS_NAME;
    let place = folders.at("one").join(&name);
    assert_eq!(result.left_out, [format!("{}: {told}", place.display())]);
}

/// Whoever reads "left out: 0" removes the first folder.
#[test]
fn breaking_a_file_that_was_copied_on_your_word_is_told_without_a_move_too() {
    let folders = TestFolders::new("join-on-your-word");
    folders.write("one", "archive", &like_chance(900));
    let result = join_as_masked(&folders.at("one"), &folders.at("two"), Originals::Keep).unwrap();
    let place = folders.at("one").join("archive");
    let told = "copied, and nothing proves that it was masked: open the copy, then remove this one yourself";
    assert_eq!(result.left_out, [format!("{}: {told}", place.display())]);
}

/// "not masked, copy it yourself" was said of short files that are masked: whoever did it had noise.
#[test]
fn breaking_a_short_file_is_never_said_to_be_plain() {
    let folders = TestFolders(TestFolder::new("join-short-masked"));
    folders.set_key("one", &[0x31, 0x52, 0x13, 0x74, 0x25, 0x46, 0x67, 0x08]);
    let bytes = like_chance(1_400);
    for (number, content) in bytes.chunks(7).enumerate() {
        folders.write("one", &number.to_string(), &content[..=number % 7]);
    }
    let result = folders.join("one", "two").unwrap();
    assert_eq!((result.copied, result.left_out.len()), (0, 200));
    let is_wrong = |told: &&String| told.ends_with(": not masked, copy it yourself");
    assert_eq!(result.left_out.iter().find(is_wrong), None);
}

/// You have looked, and you know. What reads in plain is left out all the same, and nothing is removed on your word alone.
#[test]
fn neutral_what_you_say_is_masked_is_copied_and_stays() {
    let folders = TestFolders::new("join-word");
    let place = folders.at("one").join("safe.bin");
    folders.write("one", "safe.bin", &like_chance(40_000));
    let logo = folders.0.write("one/logo.png", b"\x89PNG\r\n\x1a\n and what follows");
    let result = join_as_masked(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!((result.copied, result.already_there), (2, 1));
    let not_proved = "copied, and nothing proves that it was masked: open the copy, then remove this one yourself";
    let told = [
        format!("{}: not masked, copy it yourself", logo.display()),
        format!("{}: {not_proved}", place.display()),
    ];
    assert_eq!(result.left_out, told);
    assert!(folders.read("two", "safe.bin") == like_chance(40_000));
    assert!(folders.read("one", "safe.bin") == like_chance(40_000));
}

/// The disk took the copy, and gives back something else.
#[test]
fn breaking_the_original_stays_when_its_copy_does_not_read_the_same() {
    let folders = TestFolders::new("join-bad-disk");
    folders.join("one", "two").unwrap();
    let (source, target) = (folders.at("one/photo.jpg"), folders.at("two/photo.jpg"));
    let key = |folder: &str| read_key_file(&folders.at(folder).join(KEY_FILE)).unwrap().unwrap();
    let remove = || remove_once_same(&source, key("one"), &target, key("two"));
    let mut bytes = fs::read(&target).unwrap();
    bytes[100_000] ^= 1;
    fs::write(&target, &bytes).unwrap();
    let words = format!(
        "{}: this copy does not read as {}, which stays",
        target.display(),
        source.display()
    );
    assert_eq!(remove().unwrap_err().to_string(), words);
    assert!(folders.read("one", "photo.jpg") == long_file());
    bytes[100_000] ^= 1;
    fs::write(&target, &bytes).unwrap();
    remove().unwrap();
    assert!(!source.exists());
}

/// The name of an upload is the SHA-256 of what the customer sent: it says whether the mask is on, and whether the disk has changed something.
#[test]
fn derived_the_name_of_an_upload_says_whether_it_is_masked() {
    let folders = TestFolders(TestFolder::new("join-names"));
    folders.set_key("one", &[0x91, 0xa2, 0xb3, 0xc4, 0xd5, 0xe6, 0xf7, 0x88]);
    let name_of = |content: &[u8]| hex::encode(&Sha256::digest(content));
    let [masked, plain, damaged] = [like_chance(900), like_chance(901), like_chance(902)];
    folders.write("one", &name_of(&masked), &masked);
    let plain_place = folders.0.write(&format!("one/{}", name_of(&plain)), &plain);
    let damaged_place = folders.at("one").join(name_of(&damaged));
    folders.write("one", &name_of(&damaged), &[&damaged[..901], &[!damaged[901]]].concat());
    let result = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
    assert_eq!((result.copied, result.left_out.len()), (1, 2));
    assert_eq!(folders.read("two", &name_of(&masked)), masked);
    assert!(!folders.at("one").join(name_of(&masked)).exists());
    let told = |place: &std::path::Path, words: &str| {
        let line = format!("{}: {words}", place.display());
        assert!(result.left_out.contains(&line), "{line}: {:?}", result.left_out);
        assert!(place.exists());
    };
    told(&plain_place, "not masked, copy it yourself");
    told(&damaged_place, NOT_ITS_NAME);
}

/// An older program copied noise under the name of an upload, with a key that the disk had changed. The good file takes its place.
#[test]
fn inverse_an_upload_that_is_noise_there_is_mended() {
    let folders = TestFolders::new("join-noise");
    let name = hex::encode(&Sha256::digest(b"a contract"));
    folders.write("one", &name, b"a contract");
    folders.write("two", &name, b"what a bad key had made");
    assert_eq!(folders.join("one", "two").unwrap(), joined(2, 1));
    assert_eq!(folders.read("two", &name), b"a contract");
    assert_eq!(folders.join("one", "two").unwrap(), joined(0, 3));
}

/// A folder of before, without a copy of its key, and the disk has changed one bit of it. What is good on the two sides was written over with the bad key, then
/// removed from the first folder.
#[test]
fn breaking_a_key_that_nothing_proves_joins_nothing() {
    let image = [&b"\xff\xd8\xff\xe1\x5a\x12Exif"[..], &like_chance(900)].concat();
    let [in_both, alone] = [&b"a contract, in the two folders"[..], b"a drawing, in one of them"];
    for changed in ["one", "two"] {
        let folders = TestFolders::new(&format!("join-unproved-{changed}"));
        for folder in ["one", "two"] {
            folders.write(folder, &hex::encode(&Sha256::digest(in_both)), in_both);
        }
        folders.write(changed, &hex::encode(&Sha256::digest(alone)), alone);
        folders.write(changed, "IMG_1234.jpg", &image);
        let key_file = folders.at(changed).join(KEY_FILE);
        let good = fs::read(&key_file).unwrap();
        fs::remove_file(folders.at(changed).join(COPY_FILE)).unwrap();
        fs::write(&key_file, [&good[..7], &[good[7] ^ 1]].concat()).unwrap();
        let before =
            [folders.0.names(), contents_of(&folders, "one"), contents_of(&folders, "two")];

        let refused = refusal(join(&folders.at("one"), &folders.at("two"), Originals::Remove));
        let words =
            format!("nothing proves that {} is the key of what is beside it", key_file.display());
        assert!(refused.starts_with(&words), "{refused}");
        assert_eq!(
            [folders.0.names(), contents_of(&folders, "one"), contents_of(&folders, "two")],
            before
        );

        // The good key is back: an upload proves it, though it has no copy.
        fs::write(&key_file, &good).unwrap();
        let joined = join(&folders.at("one"), &folders.at("two"), Originals::Remove).unwrap();
        assert_eq!(joined.left_out, Vec::<String>::new());
        assert!(folders.read("two", "IMG_1234.jpg") == image);
    }
}

/// Two letters do not go through the whole key: they read well with one whose last byte is wrong.
#[test]
fn breaking_a_short_upload_does_not_prove_a_key() {
    let folders = TestFolders(TestFolder::new("join-short-proof"));
    let good = [0x91, 0xa2, 0xb3, 0xc4, 0xd5, 0xe6, 0xf7, 0x88];
    folders.0.write("one/xor.dat", &good);
    folders.write("one", &hex::encode(&Sha256::digest(b"ok")), b"ok");
    folders.0.write("one/xor.dat", &[&good[..7], &[!good[7]]].concat());
    assert!(refusal(folders.join("one", "two")).starts_with("nothing proves that "));
    folders.write("one", &hex::encode(&Sha256::digest(b"long enough")), b"long enough");
    assert_eq!(folders.join("one", "two").unwrap().copied, 2);
}

/// The copy beside the key says that the disk has changed one of the two, in the first folder and in the second.
#[test]
fn breaking_a_key_that_is_not_its_copy_joins_nothing() {
    for changed in ["one", "two"] {
        let folders = TestFolders::new("join-two-keys");
        let key = fs::read(folders.at(changed).join(KEY_FILE)).unwrap();
        let copy = folders.at(changed).join(COPY_FILE);
        folders.0.write(&format!("{changed}/xor.dat"), &[&key[..7], &[!key[7]]].concat());
        let refused = refusal(folders.join("one", "two"));
        assert!(
            refused.contains(&format!("{} are not the same any more", copy.display())),
            "{refused}"
        );
    }
}
