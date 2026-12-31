//! A day of rushes goes in a shuttle and comes out the same; what was changed on the way is named; the two studios read the same sum, or not.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_swiftsync::SharedSecret;
use bitcoin2050_zstd::CompressionLevel;

use crate::shuttle::{
    Day, LIST, PACK, drawers, make, new_secret, read_again, read_list, read_secret, sum, take,
    to_send_again,
};

const DAY: &str = "2026-12-28-A";

/// A folder for one test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("rushes-shuttle-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).expect("a folder for the test");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Two reels: frames that shrink, a clip that does not, a list of shots, an empty file, a name with a space.
    fn with_rushes(&self) -> PathBuf {
        let rushes = self.join("rushes");
        fs::create_dir_all(rushes.join("A001/frames")).expect("a reel");
        fs::create_dir_all(rushes.join("A002")).expect("a reel");
        for frame in 0..40u32 {
            let picture: Vec<u8> =
                (0..60_000u32).map(|pixel| ((pixel / 600 + frame) % 251) as u8).collect();
            fs::write(rushes.join(format!("A001/frames/A001_C001.{frame:07}.dpx")), picture)
                .expect("a frame");
        }
        let noise: Vec<u8> = (0..3_000_000u64)
            .map(|byte| (byte.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56) as u8)
            .collect();
        fs::write(rushes.join("A002/A002_C002.mov"), noise).expect("a clip");
        fs::write(rushes.join("A002/take 3 notes.txt"), "the third take is the good one\n")
            .expect("notes");
        fs::write(rushes.join("A002/empty.ale"), "").expect("an empty file");
        rushes
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn secret() -> SharedSecret {
    SharedSecret::from_bytes([7; 64])
}

fn made(folder: &Folder, name: &str, day: &str) -> (PathBuf, Day) {
    let shuttle = folder.join(name);
    let list =
        make(&folder.with_rushes(), &shuttle, day, CompressionLevel::DEFAULT).expect("a shuttle");
    (shuttle, list)
}

fn sha256_of(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(&hasher.finalize())
}

fn middle_of(file: &Path) -> usize {
    let bytes = fs::metadata(file).expect("the file").len();
    usize::try_from(bytes / 2).expect("a small file")
}

fn change_one_byte(file: &Path, place: usize) {
    let mut bytes = fs::read(file).expect("the file");
    bytes[place] ^= 0x10;
    fs::write(file, bytes).expect("the file, changed");
}

#[test]
fn passing_every_clip_comes_out_as_it_went_in() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    assert_eq!(day.clips.len(), 43);
    for clip in &day.clips {
        let mut out = Vec::new();
        take(&shuttle, &clip.path, &mut out).expect("the clip");
        let original = fs::read(folder.join("rushes").join(&clip.path)).expect("the original");
        assert_eq!(out, original, "{}", clip.path);
        assert_eq!(clip.sha256, sha256_of(&original));
    }
}

#[test]
fn passing_two_studios_with_the_same_shuttle_read_the_same_sum() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    let (read, damaged) = read_again(&shuttle).expect("the pack, read again");
    assert!(damaged.is_empty());
    assert_eq!(sum(&read, &secret()), sum(&day, &secret()));
    assert!(
        to_send_again(&day, &secret(), &drawers(&read, &secret())).expect("256 drawers").is_empty()
    );
}

#[test]
fn breaking_one_byte_changed_in_the_pack_names_its_clip_and_no_other() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    // In the middle of the pack: the clip that does not shrink is there.
    let pack = shuttle.join(PACK);
    change_one_byte(&pack, middle_of(&pack));
    let (read, damaged) = read_again(&shuttle).expect("the pack, read again");
    let names: Vec<&str> = damaged.iter().map(|clip| clip.path.as_str()).collect();
    assert_eq!(names, ["A002/A002_C002.mov"]);
    assert_ne!(sum(&read, &secret()), sum(&day, &secret()));
    let error = take(&shuttle, "A002/A002_C002.mov", Vec::new()).expect_err("a damaged clip");
    assert!(
        error.to_string().ends_with("`A002/A002_C002.mov` was damaged: ask for this clip again"),
        "{error}"
    );
    take(&shuttle, "A002/take 3 notes.txt", Vec::new()).expect("the clip beside it");
}

#[test]
fn breaking_a_fingerprint_changed_in_the_list_names_its_clip() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    let notes =
        day.clips.iter().find(|clip| clip.path == "A002/take 3 notes.txt").expect("the notes");
    let list = fs::read_to_string(shuttle.join(LIST)).expect("the list");
    let other = sha256_of(b"the second take is the good one\n");
    fs::write(shuttle.join(LIST), list.replace(&notes.sha256, &other))
        .expect("the list, with another fingerprint");
    let (read, damaged) = read_again(&shuttle).expect("the pack, read again");
    assert_eq!(damaged.len(), 1);
    assert_eq!(
        (damaged[0].path.as_str(), damaged[0].why.as_str()),
        ("A002/take 3 notes.txt", "it is not the clip of the list")
    );
    // The sum is made of what was read: it is still the one of the studio that packed.
    assert_eq!(sum(&read, &secret()), sum(&day, &secret()));
    let error =
        take(&shuttle, "A002/take 3 notes.txt", Vec::new()).expect_err("not the clip of the list");
    assert!(
        error.to_string().ends_with("`A002/take 3 notes.txt` was damaged: ask for this clip again"),
        "{error}"
    );
}

#[test]
fn breaking_a_clip_replaced_and_its_list_written_again_gives_another_sum() {
    let folder = Folder::new();
    let (_, day) = made(&folder, "shuttle", DAY);
    // Whoever carries the disk makes a whole shuttle of their own, with one clip of theirs: its list is right, and nothing is damaged.
    fs::write(folder.join("rushes/A002/take 3 notes.txt"), "the second take is the good one\n")
        .expect("their notes");
    let forged = folder.join("forged");
    let rushes = folder.join("rushes");
    make(&rushes, &forged, DAY, CompressionLevel::DEFAULT).expect("their shuttle");
    let (read, damaged) = read_again(&forged).expect("their pack");
    assert!(damaged.is_empty());
    assert_ne!(sum(&read, &secret()), sum(&day, &secret()));
}

#[test]
fn breaking_the_shuttle_of_another_day_gives_another_sum() {
    let folder = Folder::new();
    let (_, today) = made(&folder, "today", DAY);
    let (_, yesterday) = made(&folder, "yesterday", "2026-12-27-A");
    assert_eq!(today.clips, yesterday.clips);
    assert_ne!(sum(&today, &secret()), sum(&yesterday, &secret()));
}

#[test]
fn breaking_another_secret_gives_another_sum() {
    let folder = Folder::new();
    let (_, day) = made(&folder, "shuttle", DAY);
    assert_ne!(sum(&day, &secret()), sum(&day, &SharedSecret::from_bytes([8; 64])));
}

#[test]
fn breaking_a_second_shuttle_in_the_same_folder_is_refused_before_any_work() {
    let folder = Folder::new();
    let (shuttle, _) = made(&folder, "shuttle", DAY);
    let before = fs::read(shuttle.join(PACK)).expect("the pack");
    let error = make(&folder.join("rushes"), &shuttle, DAY, CompressionLevel::DEFAULT)
        .expect_err("a second shuttle");
    assert!(
        error.to_string().ends_with("a shuttle is here already: give another folder"),
        "{error}"
    );
    assert_eq!(fs::read(shuttle.join(PACK)).expect("the pack"), before);
}

/// Cut between the pack and its list, `make` said "a shuttle is here already" of a pack that nobody could check.
#[test]
fn breaking_a_pack_without_its_list_is_no_shuttle() {
    let folder = Folder::new();
    let (shuttle, _) = made(&folder, "shuttle", DAY);
    let left = shuttle.join("rushes.list.0123456789abcdef.unfinished");
    fs::rename(shuttle.join(LIST), &left).expect("the list has no name yet");
    let again = || make(&folder.join("rushes"), &shuttle, DAY, CompressionLevel::DEFAULT);
    let error = again().expect_err("half of a shuttle").to_string();
    assert!(
        error.contains("this pack has no list: a shuttle was cut while it was made"),
        "{error}"
    );
    assert!(shuttle.join(PACK).exists() && !left.exists());
    fs::remove_file(shuttle.join(PACK)).expect("as it says");
    again().expect("the shuttle, made again");
    read_list(&shuttle).expect("its list");
}

#[test]
fn breaking_a_clip_that_is_not_in_the_list_is_refused() {
    let folder = Folder::new();
    let (shuttle, _) = made(&folder, "shuttle", DAY);
    for name in ["A009/nothing.mov", "../rushes/A002/empty.ale", ""] {
        let error = take(&shuttle, name, Vec::new()).expect_err("no such clip");
        assert!(error.to_string().ends_with(&format!("`{name}` is not in its list")), "{error}");
    }
}

#[test]
fn breaking_an_empty_folder_and_a_day_on_two_lines_are_refused() {
    let folder = Folder::new();
    fs::create_dir_all(folder.join("nothing")).expect("an empty folder");
    let error =
        make(&folder.join("nothing"), &folder.join("shuttle"), DAY, CompressionLevel::DEFAULT)
            .expect_err("nothing to carry");
    assert!(error.to_string().ends_with("no file here"), "{error}");
    let error = make(
        &folder.with_rushes(),
        &folder.join("shuttle"),
        "today\nday  tomorrow",
        CompressionLevel::DEFAULT,
    )
    .expect_err("two lines");
    assert_eq!(error.to_string(), "the day is a word on one line, 2026-12-28-A for instance");
    assert!(!folder.join("shuttle").join(PACK).exists());
}

#[cfg(unix)]
#[test]
fn breaking_a_link_among_the_rushes_is_refused_and_no_pack_is_left() {
    let folder = Folder::new();
    let rushes = folder.with_rushes();
    std::os::unix::fs::symlink("/etc/hosts", rushes.join("A002/link.mov")).expect("a link");
    let error =
        make(&rushes, &folder.join("shuttle"), DAY, CompressionLevel::DEFAULT).expect_err("a link");
    assert!(
        error.to_string().ends_with("a link, a pipe or a device: only files go in a shuttle"),
        "{error}"
    );
    assert!(!folder.join("shuttle").join(PACK).exists());
    assert!(!folder.join("shuttle").join(LIST).exists());
}

#[test]
fn breaking_a_secret_of_another_length_and_a_list_without_its_day_are_refused() {
    let folder = Folder::new();
    fs::write(folder.join("short.secret"), [1; 63]).expect("a short secret");
    let error = read_secret(&folder.join("short.secret")).map(|_| ()).expect_err("63 bytes");
    assert!(
        error.to_string().ends_with("a secret has 64 bytes: make one with `new-secret`"),
        "{error}"
    );
    let (shuttle, _) = made(&folder, "shuttle", DAY);
    let list = fs::read_to_string(shuttle.join(LIST)).expect("the list");
    fs::write(shuttle.join(LIST), list.replacen("day  ", "", 1))
        .expect("the list, without its day");
    let error = read_list(&shuttle).expect_err("no day");
    assert!(error.to_string().ends_with("line 1 does not say the day"), "{error}");
    fs::write(shuttle.join(LIST), list.replacen("  60000  ", "  sixty  ", 1))
        .expect("the list, with a word for a size");
    let error = read_list(&shuttle).expect_err("a word for a size");
    assert!(error.to_string().ends_with("line 2 is not `fingerprint  bytes  path`"), "{error}");
}

#[test]
fn neutral_the_level_changes_the_pack_and_not_the_sum() {
    let folder = Folder::new();
    let rushes = folder.with_rushes();
    let fast =
        make(&rushes, &folder.join("fast"), DAY, CompressionLevel::FASTEST).expect("level 1");
    let small =
        make(&rushes, &folder.join("small"), DAY, CompressionLevel::new(12).expect("a level"))
            .expect("level 12");
    assert_ne!(
        fs::read(folder.join("fast").join(PACK)).expect("a pack"),
        fs::read(folder.join("small").join(PACK)).expect("a pack")
    );
    assert_eq!(sum(&fast, &secret()), sum(&small, &secret()));
}

#[test]
fn neutral_the_rushes_are_left_as_they_were() {
    let folder = Folder::new();
    let rushes = folder.with_rushes();
    let before = fs::read(rushes.join("A002/A002_C002.mov")).expect("a clip");
    let names_before = fs::read_dir(rushes.join("A002")).expect("the reel").count();
    made(&folder, "shuttle", DAY);
    assert_eq!(fs::read(rushes.join("A002/A002_C002.mov")).expect("a clip"), before);
    assert_eq!(fs::read_dir(rushes.join("A002")).expect("the reel").count(), names_before);
}

#[test]
fn inverse_the_drawers_of_the_other_studio_name_what_to_send_again() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    let pack = shuttle.join(PACK);
    change_one_byte(&pack, middle_of(&pack));
    let (read, _) = read_again(&shuttle).expect("what the other studio has");
    let again = to_send_again(&day, &secret(), &drawers(&read, &secret())).expect("256 drawers");
    let names: Vec<&str> = again.iter().map(|clip| clip.path.as_str()).collect();
    assert_eq!(names, ["A002/A002_C002.mov"]);
    let error = to_send_again(&day, &secret(), &["00".to_owned()]).expect_err("one drawer");
    assert_eq!(error, "257 lines are expected, and 1 came");
}

/// A shuttle that arrived whole, read with the secret of the film before: every clip was named, 800 GB to carry again.
#[test]
fn breaking_the_drawers_of_another_secret_or_of_another_day_name_no_clip() {
    let folder = Folder::new();
    let (_, day) = made(&folder, "shuttle", DAY);
    let mut damaged = [7; 64];
    damaged[63] ^= 1;
    let damaged = SharedSecret::from_bytes(damaged);
    let yesterday = Day { name: "2026-12-27-A".to_owned(), clips: day.clips.clone() };
    for theirs in [drawers(&day, &damaged), drawers(&yesterday, &secret())] {
        let error = to_send_again(&day, &secret(), &theirs).expect_err("not to be compared");
        assert!(error.starts_with(&format!("theirs is `{}`, and yours is", theirs[0])), "{error}");
        assert!(error.contains("compare the file of the secret and the day"), "{error}");
    }
}

#[test]
fn inverse_a_secret_written_is_the_secret_read() {
    let folder = Folder::new();
    let file = folder.join("studios.secret");
    new_secret(&file).expect("a secret");
    assert_eq!(fs::read(&file).expect("the secret").len(), 64);
    let (_, day) = made(&folder, "shuttle", DAY);
    let (first, second) =
        (read_secret(&file).expect("the secret"), read_secret(&file).expect("the secret"));
    assert_eq!(sum(&day, &first), sum(&day, &second));
    assert!(new_secret(&file).is_err(), "a secret that is there is never drawn again");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&file).expect("the secret").permissions().mode() & 0o777, 0o600);
    }
}

/// What the page says to whoever writes the other side in another language: the SHA-256 of the secret then of the line, read with its
/// smallest byte first, added up, less 2²⁵⁶ as often as it can be.
#[test]
fn derived_the_sum_is_the_one_that_the_page_describes() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    let list = fs::read_to_string(shuttle.join(LIST)).expect("the list");
    let mut total = [0u8; 32];
    for line in list.lines() {
        let mut hasher = Sha256::new();
        hasher.update(&[7; 64]);
        hasher.update(line.as_bytes());
        let mut carry = 0u16;
        for (digit, byte) in total.iter_mut().zip(hasher.finalize()) {
            let both = u16::from(*digit) + u16::from(byte) + carry;
            *digit = (both & 0xff) as u8;
            carry = both >> 8;
        }
    }
    assert_eq!(sum(&day, &secret()), hex::encode(&total));
    let parts = drawers(&day, &secret());
    assert_eq!(parts.len(), 257);
    let print = sha256_of(&[b"rushes-shuttle, which secret".as_slice(), &[7; 64]].concat());
    assert_eq!(parts[0], format!("secret {}  day  {DAY}", &print[..16]));
    assert!(parts[1..].iter().filter(|part| part.bytes().any(|digit| digit != b'0')).count() <= 44);
}

#[test]
fn derived_the_pack_is_a_file_of_zstd_and_the_list_a_text_in_the_order_of_the_names() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    let pack = fs::read(shuttle.join(PACK)).expect("the pack");
    assert_eq!(pack[..4], [0x28, 0xb5, 0x2f, 0xfd]);
    let whole = bitcoin2050_zstd::stream::decode_all(pack.as_slice())
        .expect("the pack, opened as any file of zstd");
    assert_eq!(whole.len() as u64, day.clips.iter().map(|clip| clip.bytes).sum::<u64>());
    let list = fs::read_to_string(shuttle.join(LIST)).expect("the list");
    assert_eq!(list.lines().next(), Some("day  2026-12-28-A"));
    let paths: Vec<&str> = day.clips.iter().map(|clip| clip.path.as_str()).collect();
    assert!(paths.is_sorted());
    assert_eq!(read_list(&shuttle).expect("the list"), day);
}

#[test]
fn inverse_help_is_an_answer_and_a_wrong_line_an_error() {
    assert!(matches!(crate::run(&["--help"]), Ok(true)));
    let wrong = crate::run(&["mkae"]).expect_err("no such word");
    assert_eq!(wrong.to_string(), crate::USAGE);
}

/// The list comes from the courier. Sizes that no disk has would lead to the start of another clip once they pass 64 bits.
#[test]
fn breaking_a_list_whose_sizes_add_up_to_too_much_is_refused() {
    let folder = Folder::new();
    let (shuttle, day) = made(&folder, "shuttle", DAY);
    let list = shuttle.join(LIST);
    let mut lines: Vec<String> =
        fs::read_to_string(&list).expect("a list").lines().map(str::to_owned).collect();
    // The last clip, after one whose size brings the count back to the very start of the pack.
    let whole = |path: &str| format!("{}  {}  {path}", "0".repeat(64), 1_u64 << 63);
    lines.splice(1..1, [whole("one"), whole("other")]);
    fs::write(&list, lines.join("\n") + "\n").expect("the list of the courier");
    let refusal = format!("{}: its sizes add up to more than any disk holds", list.display());

    let first = &day.clips[0].path;
    let taken = take(&shuttle, first, Vec::new()).expect_err("sizes that no disk has");
    assert_eq!(taken.to_string(), refusal);
    let read = read_again(&shuttle).expect_err("sizes that no disk has");
    assert_eq!(read.to_string(), refusal);
}
