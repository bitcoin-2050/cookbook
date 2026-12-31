#![allow(
    deprecated,
    reason = "what the latest `filetime` advises in its place asks for a later Rust than 1.89"
)]

use std::fs::{self, File};
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Barrier, OnceLock};
use std::thread;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_shrincs::{
    FxmssStructure, SecretKey, TreeShape, generate_keys, sign_stateless, verify,
};
use bitcoin2050_zstd::frame_info::{SkippableVariant, write_skippable_frame};
use bitcoin2050_zstd::stream::read::Decoder;
use filetime::{FileTime, set_file_mtime};
use tar::Archive;

use super::*;
use crate::backup::{
    DATE_BYTES, FRAME_HEAD_BYTES, LONGEST_LABEL_BYTES, MARK_BYTES, SHA256_BYTES, SIGNATURE_BYTES,
};
use crate::days::{seconds_now, timestamp_of};
use crate::files::named;
use crate::lock::{LockedReader, LockedWriter};

/// How `files.rs` names what it is writing.
const BEING_WRITTEN: &str = ".being-written";

const NOT_SIGNED: &str = "this signature is not that of this message, in this context, by this key";
const CHANGED: &str = "some of its bytes have changed: take another copy";
const LABEL: &str = "photos, first copy";

/// One key for all the tests: to make one takes a moment.
fn key() -> &'static SecretKey {
    static KEY: OnceLock<SecretKey> = OnceLock::new();
    KEY.get_or_init(|| {
        generate_keys(&[7; 48], FxmssStructure::new(TreeShape::Unbalanced, 1).unwrap())
    })
}

fn public_key() -> Vec<u8> {
    key().public_key().to_bytes().to_vec()
}

/// A folder of photos and a place for its backup, removed at the end.
struct Home(PathBuf);

impl Home {
    fn new(test: &str) -> Self {
        let home = std::env::temp_dir().join(format!("safe-backup-{}-{test}", std::process::id()));
        fs::create_dir_all(home.join("photos/summer/empty")).unwrap();
        fs::write(home.join("photos/cat.jpg"), pattern(300_000)).unwrap();
        fs::write(home.join("photos/summer/sea.jpg"), pattern(9)).unwrap();
        Self(home)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn save(&self) -> PathBuf {
        let backup = self.at("photos.tar.zst");
        save(key(), &self.at("photos"), &backup, LABEL, None).unwrap();
        backup
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Bytes that zstd cannot make much smaller, the same at each run.
fn pattern(bytes: usize) -> Vec<u8> {
    let mut state = 1_u64;
    let mut next = || {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (state >> 56) as u8
    };
    (0..bytes).map(|_| next()).collect()
}

fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

/// What the program answers to these words.
fn answer(words: &[&dyn AsRef<OsStr>]) -> Result<String, String> {
    let words: Vec<OsString> = words.iter().map(|word| (*word).as_ref().to_owned()).collect();
    run(&words).map_err(|error| error.to_string())
}

#[test]
fn passing_a_folder_comes_back_as_it_was() {
    let home = Home::new("passing");
    let checked = check(&public_key(), &home.save()).unwrap();
    assert_eq!(checked.label, LABEL);
    restore(checked, &home.at("again"), None).unwrap();
    assert!(fs::read(home.at("again/cat.jpg")).unwrap() == pattern(300_000));
    assert_eq!(fs::read(home.at("again/summer/sea.jpg")).unwrap(), pattern(9));
    assert!(home.at("again/summer/empty").is_dir());
}

#[test]
fn breaking_one_bit_changed_anywhere_is_found_before_anything_is_opened() {
    let home = Home::new("bit");
    let backup = home.save();
    let good = fs::read(&backup).unwrap();
    let date = FRAME_HEAD_BYTES + MARK_BYTES + SHA256_BYTES;
    let sealed = date + DATE_BYTES + LABEL.len();
    let archive = sealed + SIGNATURE_BYTES;
    for (place, expected) in [
        (0, "this is not one of our backups"),
        (FRAME_HEAD_BYTES, "this is not one of our backups"),
        (FRAME_HEAD_BYTES + MARK_BYTES, NOT_SIGNED),
        (date + "202".len(), NOT_SIGNED),
        (sealed - 1, NOT_SIGNED),
        (sealed + 3_000, NOT_SIGNED),
        (archive, CHANGED),
        (good.len() / 2, CHANGED),
        (good.len() - 1, CHANGED),
    ] {
        let mut changed = good.clone();
        changed[place] ^= 1;
        fs::write(&backup, changed).unwrap();
        let expected = named(&backup, &expected);
        assert_eq!(refusal(check(&public_key(), &backup)), expected, "byte {place}");
    }
}

#[test]
fn breaking_a_backup_cut_anywhere_is_refused() {
    let home = Home::new("cut");
    let backup = home.save();
    let good = fs::read(&backup).unwrap();
    let archive = good.len() - 100_000;
    for (length, expected) in [
        (0, "this is not one of our backups"),
        (5, "this is not one of our backups"),
        (5_000, "this is not one of our backups"),
        (archive, CHANGED),
        (good.len() - 1, CHANGED),
    ] {
        fs::write(&backup, &good[..length]).unwrap();
        assert_eq!(refusal(check(&public_key(), &backup)), named(&backup, &expected), "{length}");
    }
}

#[test]
fn breaking_the_backup_of_somebody_else_is_refused() {
    let home = Home::new("else");
    let backup = home.save();
    let other = generate_keys(&[8; 48], FxmssStructure::new(TreeShape::Unbalanced, 1).unwrap());
    let error = refusal(check(&other.public_key().to_bytes(), &backup));
    assert_eq!(error, named(&backup, &NOT_SIGNED));
}

#[test]
fn breaking_a_backup_that_would_hold_itself_is_refused() {
    let home = Home::new("itself");
    let inside = home.at("photos/summer/photos.tar.zst");
    let error = refusal(save(key(), &home.at("photos"), &inside, LABEL, None));
    assert!(error.ends_with("put the backup outside of the folder"), "{error}");
    for label in ["", "two\nlines", &"a".repeat(LONGEST_LABEL_BYTES + 1)] {
        let error = refusal(save(key(), &home.at("photos"), &home.at("b"), label, None));
        assert_eq!(error, "a label is a line of 200 bytes at most");
    }
    assert_eq!(home.names(), ["photos"]);
}

/// Half a backup looks like a whole one the day you need it.
#[test]
fn breaking_a_save_that_fails_leaves_nothing_behind() {
    let home = Home::new("fails");
    let not_a_folder = home.at("photos/cat.jpg");
    let backup = home.at("photos.tar.zst");
    let error = refusal(save(key(), &not_a_folder, &backup, LABEL, None));
    assert!(error.starts_with(&named(&backup, &"")), "{error}");
    assert_eq!(home.names(), ["photos"]);
}

#[test]
fn neutral_what_is_there_already_is_kept() {
    let home = Home::new("neutral");
    let backup = home.save();
    let before = fs::read(&backup).unwrap();
    let there = "there is a file of this name already: take another name";
    let error = refusal(save(key(), &home.at("photos"), &backup, "another", None));
    assert_eq!(error, named(&backup, &there));
    assert!(fs::read(&backup).unwrap() == before);

    let checked = check(&public_key(), &backup).unwrap();
    let error = refusal(restore(checked, &home.at("photos"), None));
    assert_eq!(error, named(&home.at("photos"), &there));
    assert_eq!(home.names(), ["photos", "photos.tar.zst"]);
}

/// One bit in the two bytes that say the shape of the key asks for hours of work: none of it is done.
#[test]
fn breaking_a_damaged_key_is_refused_at_once() {
    let home = Home::new("damaged-key");
    let (secret, public) = (home.at("my.secret"), home.at("my.public"));
    make_key(&secret, &public).unwrap();
    let mut bytes = fs::read(&secret).unwrap();
    (bytes[64], bytes[65]) = (1, 30);
    fs::write(&secret, bytes).unwrap();
    let expected = format!("{}: this key is damaged", secret.display());
    assert_eq!(refusal(read_secret_key(&secret)), expected);
}

#[test]
fn inverse_a_key_is_read_back_and_never_written_over() {
    let home = Home::new("inverse");
    let (secret, public) = (home.at("my.secret"), home.at("my.public"));
    make_key(&secret, &public).unwrap();
    let made = read_secret_key(&secret).unwrap();
    assert_eq!(read(&public).unwrap(), made.public_key().to_bytes());
    fs::remove_file(&public).unwrap();
    assert!(refusal(make_key(&secret, &public)).starts_with(&named(&secret, &"")));
    assert!(!public.exists());

    let lock = home.at("my.lock");
    LockKey::new_file(&lock).unwrap();
    let before = fs::read(&lock).unwrap();
    assert!(LockKey::new_file(&lock).unwrap_err().starts_with(&named(&lock, &"")));
    assert_eq!(fs::read(&lock).unwrap(), before);
}

/// Everybody may read the public key: the advice was to close it to the others.
#[test]
fn breaking_the_public_key_in_the_place_of_the_secret_one_is_told_as_such() {
    let home = Home::new("public");
    let (secret, public) = (home.at("my.secret"), home.at("my.public"));
    make_key(&secret, &public).unwrap();
    let words = "this is a public key: only the secret one signs";
    assert_eq!(refusal(read_secret_key(&public)), named(&public, &words));
}

#[cfg(unix)]
#[test]
fn breaking_a_secret_key_that_others_can_read_is_not_used() {
    let home = Home::new("mode");
    let (secret, lock) = (home.at("my.secret"), home.at("my.lock"));
    make_key(&secret, &home.at("my.public")).unwrap();
    LockKey::new_file(&lock).unwrap();
    for path in [&secret, &lock] {
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
        fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
    }
    let advice = |path: &PathBuf| {
        named(path, &format!("others can read this key: chmod 600 {}", path.display()))
    };
    assert_eq!(refusal(read_secret_key(&secret)), advice(&secret));
    assert_eq!(refusal(LockKey::read(&lock)), advice(&lock));
}

fn new_lock(home: &Home, name: &str) -> LockKey {
    LockKey::new_file(&home.at(name)).unwrap();
    LockKey::read(&home.at(name)).unwrap()
}

/// The copy that goes to somebody else: they can check it, and read nothing of it.
#[test]
fn passing_a_locked_backup_opens_with_its_lock_alone() {
    let home = Home::new("locked");
    fs::write(home.at("photos/secret.txt"), "the code of the safe is 4711").unwrap();
    let (lock, other) = (new_lock(&home, "my.lock"), new_lock(&home, "other.lock"));
    let backup = home.at("photos.tar.zst");
    save(key(), &home.at("photos"), &backup, LABEL, Some(&lock)).unwrap();

    let checked = || check(&public_key(), &backup).unwrap();
    assert!(checked().is_locked);
    let again = home.at("again");
    assert_eq!(
        refusal(restore(checked(), &again, None)),
        "this backup is locked: give its lock at the end"
    );
    let refused = refusal(restore(checked(), &again, Some(&other)));
    assert_eq!(refused, named(&again, &"this lock does not open this backup"));
    assert!(!again.exists());

    restore(checked(), &again, Some(&lock)).unwrap();
    assert!(fs::read(again.join("cat.jpg")).unwrap() == pattern(300_000));
    assert_eq!(fs::read(again.join("secret.txt")).unwrap(), b"the code of the safe is 4711");
}

/// zstd starts each file with the same four bytes. In a locked one, they are nowhere, and two copies of one folder have nothing in common.
#[test]
fn derived_a_locked_backup_shows_nothing_of_what_it_holds() {
    let home = Home::new("shows");
    let lock = new_lock(&home, "my.lock");
    let contents = |name: &str, lock: Option<&LockKey>| {
        let backup = home.at(name);
        save(key(), &home.at("photos"), &backup, LABEL, lock).unwrap();
        fs::read(backup).unwrap()[FRAME_HEAD_BYTES
            + MARK_BYTES
            + SHA256_BYTES
            + DATE_BYTES
            + LABEL.len()
            + SIGNATURE_BYTES..]
            .to_vec()
    };
    let has_zstd = |bytes: &[u8]| bytes.windows(4).any(|four| four == [0x28, 0xB5, 0x2F, 0xFD]);
    let (open, first, second) =
        (contents("open", None), contents("first", Some(&lock)), contents("second", Some(&lock)));
    assert!(has_zstd(&open) && !has_zstd(&first) && !has_zstd(&second));
    let alike = first.iter().zip(&second).filter(|(one, two)| one == two).count();
    assert!(alike < first.len() / 100, "{alike} bytes of {} are the same", first.len());
}

/// The label says that the archive is locked, or not, and it is signed: nobody passes one off as the other.
#[test]
fn breaking_the_mark_of_a_locked_backup_is_signed_too() {
    let home = Home::new("mark");
    let backup = home.save();
    let mut changed = fs::read(&backup).unwrap();
    changed[FRAME_HEAD_BYTES..][..MARK_BYTES].copy_from_slice(b"SAFELOK2");
    fs::write(&backup, changed).unwrap();
    assert_eq!(refusal(check(&public_key(), &backup)), named(&backup, &NOT_SIGNED));
}

#[test]
fn inverse_every_size_comes_out_of_the_lock_as_it_went_in() {
    let home = Home::new("sizes");
    let lock = new_lock(&home, "my.lock");
    let piece = 64 * 1024;
    for size in [0, 1, piece - 1, piece, piece + 1, 3 * piece + 5] {
        let mut writer = LockedWriter::new(Vec::new(), &lock).unwrap();
        writer.write_all(&pattern(size)).unwrap();
        let mut locked = writer.finish().unwrap();
        let mut opened = Vec::new();
        LockedReader::new(locked.as_slice(), &lock).unwrap().read_to_end(&mut opened).unwrap();
        assert!(opened == pattern(size), "{size}");
        if size > 2 * piece {
            // Two pieces that change places: each is whole, and in the wrong order.
            let sealed = piece + sealed::ADDED_BYTES;
            let (first, second) = locked[32..32 + 2 * sealed].split_at_mut(sealed);
            first.swap_with_slice(second);
            let mut reader = LockedReader::new(locked.as_slice(), &lock).unwrap();
            let error = refusal(reader.read_to_end(&mut Vec::new()));
            assert_eq!(error, "the pieces of this backup are not in order");
        }
    }
}

/// Two backups of one name start together: one is made, and the other is told. The file is the one of the first.
#[test]
fn breaking_two_backups_of_one_name_do_not_mix() {
    let home = Home::new("together");
    let backup = home.at("photos.tar.zst");
    let outcomes: Vec<Result<Vec<PathBuf>, String>> = thread::scope(|scope| {
        let saving: Vec<_> = ["A", "B"]
            .map(|label| {
                let (photos, backup) = (home.at("photos"), &backup);
                scope.spawn(move || {
                    save(key(), &photos, backup, label, None).map_err(|error| error.to_string())
                })
            })
            .into();
        saving.into_iter().map(|saved| saved.join().unwrap()).collect()
    });
    let label = check(&public_key(), &backup).unwrap().label;
    let made: Vec<&str> = ["A", "B"]
        .into_iter()
        .zip(&outcomes)
        .filter_map(|(label, outcome)| outcome.is_ok().then_some(label))
        .collect();
    assert_eq!(made, [label], "{outcomes:?}");
    assert_eq!(home.names(), ["photos", "photos.tar.zst"]);
}

/// Whoever may write on the disk of the backup leads the next one over a file of yours, under each name that it may take.
#[cfg(unix)]
#[test]
fn breaking_a_link_on_the_disk_of_the_backup_is_not_followed() {
    use std::os::unix::fs::symlink;
    let home = Home::new("thesis");
    let thesis = home.at("thesis");
    fs::write(&thesis, "years of work").unwrap();
    for ending in [".unfinished", BEING_WRITTEN] {
        symlink(&thesis, home.at(&format!("photos.tar.zst{ending}"))).unwrap();
    }
    let backup = home.save();
    assert!(!backup.is_symlink());
    symlink(home.at("not there yet"), home.at("other")).unwrap();
    let error = refusal(save(key(), &home.at("photos"), &home.at("other"), LABEL, None));
    let there = "there is a file of this name already: take another name";
    assert_eq!(error, named(&home.at("other"), &there));
    assert!(!home.at("not there yet").exists());
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert_eq!(fs::metadata(&thesis).unwrap().permissions().mode() & 0o044, 0o044);
}

/// The power failed in the middle, twice: the next `save` starts again by itself, and the next `restore` says what to do.
/// A name in two lines passed for two files, and one that hides what follows hid the list.
#[cfg(unix)]
#[test]
fn breaking_a_name_that_draws_on_the_terminal_is_written_in_letters() {
    let home = Home::new("drawing-names");
    fs::write(home.at("photos").join("two\nlines \u{1b}[8m"), b"found").unwrap();
    let (backup, public) = (home.save(), home.at("home.public"));
    fs::write(&public, public_key()).unwrap();
    let list = answer(&[&"list", &public, &backup]).unwrap();
    let name = list.lines().find(|name| name.contains("two")).unwrap();
    assert!(name.ends_with("two\\nlines \\u{1b}[8m"), "{name}");
    answer(&[&"take", &public, &backup, &name, &home.at("one")]).unwrap();
    let taken = home
        .at("one")
        .join(name.trim_start_matches("./").replace("\\n", "\n").replace("\\u{1b}", "\u{1b}"));
    assert_eq!(fs::read(taken).unwrap(), b"found");
}

#[test]
fn neutral_what_a_stopped_program_left_is_no_trap() {
    let home = Home::new("stopped");
    let left = format!("photos.tar.zst.{}{BEING_WRITTEN}", "0f".repeat(8));
    fs::write(home.at(&left), pattern(400_000)).unwrap();
    let backup = home.save();
    assert_eq!(home.names(), ["photos", "photos.tar.zst"]);
    fs::create_dir(home.at("again.unfinished")).unwrap();
    let error = refusal(restore(check(&public_key(), &backup).unwrap(), &home.at("again"), None));
    let advice = "another restore is at work here, or one that was stopped left this. When none is at work, remove it, and start again";
    assert_eq!(error, named(&home.at("again.unfinished"), &advice));
}

/// The one that came second found nothing, then removed all that the first one had taken out.
#[test]
fn neutral_of_many_restores_at_once_one_takes_out_everything() {
    const AT_ONCE: usize = 8;
    let home = Home::new("at-once");
    let backup = home.save();
    for round in 0..10 {
        let (folder, start) = (home.at(&format!("again-{round}")), Barrier::new(AT_ONCE));
        let restores = thread::scope(|scope| {
            let restore_one = || {
                let checked = check(&public_key(), &backup).unwrap();
                start.wait();
                restore(checked, &folder, None)
            };
            let restores: Vec<_> = (0..AT_ONCE).map(|_| scope.spawn(restore_one)).collect();
            restores.into_iter().map(|one| one.join().unwrap()).collect::<Vec<_>>()
        });
        assert_eq!(restores.iter().filter(|one| one.is_ok()).count(), 1, "{restores:?}");
        assert!(fs::read(folder.join("cat.jpg")).unwrap() == pattern(300_000));
        assert_eq!(fs::read(folder.join("summer/sea.jpg")).unwrap(), pattern(9));
    }
}

/// Somebody has a link of this name there, that leads nowhere for now: it is not ours to remove.
#[cfg(unix)]
#[test]
fn neutral_what_another_program_has_beside_the_folder_stays() {
    let home = Home::new("beside");
    let backup = home.save();
    let theirs = home.at("again.unfinished");
    std::os::unix::fs::symlink(home.at("not there yet"), &theirs).unwrap();
    refusal(restore(check(&public_key(), &backup).unwrap(), &home.at("again"), None));
    assert!(theirs.is_symlink());
}

/// The module that seals is a copy of the one of the small devices: a correction there must come here.
#[test]
fn derived_the_seal_is_the_one_of_the_small_devices() {
    let ours = include_str!("../shared/sealed.rs");
    assert!(ours == include_str!("../../small-devices/shared/sealed.rs"));
    assert!(
        include_str!("../shared/session.rs")
            == include_str!("../../small-devices/shared/session.rs")
    );
}

/// It calls nobody. The crate of the calls would bring a compiler of C, and a curve that a quantum computer breaks, to print a line.
#[test]
fn derived_nothing_here_asks_for_the_crate_of_the_calls() {
    for source in [
        include_str!("main.rs"),
        include_str!("backup.rs"),
        include_str!("keys.rs"),
        include_str!("lock.rs"),
        include_str!("../shared/sealed.rs"),
        include_str!("../../shrincs/shared/command.rs"),
        include_str!("../../shrincs/shared/files.rs"),
        include_str!("../../zstd/shared/days.rs"),
    ] {
        assert!(!source.contains("bitcoin2050_p2p") && !source.contains("p2p/shared"));
    }
}

/// In thirty years, this program may be lost: any reader of `.tar.zst` finds the folder.
#[test]
fn derived_other_programs_open_the_backup_too() {
    let home = Home::new("derived");
    let backup = File::open(home.save()).unwrap();
    let mut archive = Archive::new(Decoder::new(backup));
    let entries = archive.entries().unwrap();
    let mut names: Vec<PathBuf> =
        entries.map(|entry| entry.unwrap().path().unwrap().into_owned()).collect();
    names.sort();
    // The first is the folder itself, with its rights and its date, as `tar -c .` does.
    let expected = [".", "cat.jpg", "summer", "summer/empty", "summer/sea.jpg"].map(PathBuf::from);
    assert_eq!(names, expected);
}

/// Of a hundred thousand photos, two cannot be read: their names are what helps.
#[cfg(unix)]
#[test]
fn breaking_what_cannot_be_read_is_named_and_nothing_is_written() {
    let home = Home::new("unreadable");
    let mode = |name: &str, mode| {
        fs::set_permissions(home.at(name), fs::Permissions::from_mode(mode)).unwrap();
    };
    fs::create_dir(home.at("photos/private")).unwrap();
    mode("photos/cat.jpg", 0o000);
    mode("photos/private", 0o000);
    let backup = home.at("photos.tar.zst");
    let error = refusal(save(key(), &home.at("photos"), &backup, LABEL, None));
    mode("photos/private", 0o755);
    let denied = "Permission denied (os error 13)";
    let expected = [
        named(&backup, &"nothing was saved, 2 cannot be read"),
        named(&home.at("photos/cat.jpg"), &denied),
        named(&home.at("photos/private"), &denied),
    ];
    assert_eq!(error, expected.join("\n"));
    assert_eq!(home.names(), ["photos"]);
}

/// Of thirty files, twenty are named. The others are not passed over in silence.
#[cfg(unix)]
#[test]
fn breaking_many_files_that_cannot_be_read_are_counted() {
    let home = Home::new("many");
    let folder = home.at("photos/closed");
    fs::create_dir(&folder).unwrap();
    for number in 10..40 {
        let path = folder.join(number.to_string());
        fs::write(&path, "x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    }
    let error = refusal(save(key(), &home.at("photos"), &home.at("b"), LABEL, None));
    let lines: Vec<&str> = error.lines().collect();
    assert_eq!(lines.len(), 22);
    assert!(lines[0].ends_with("nothing was saved, 30 cannot be read"), "{}", lines[0]);
    assert!(lines[20].contains("/29: "), "{}", lines[20]);
    assert_eq!(lines[21], "and others that are not named here: 10");
}

/// A tool that compares the dates, `rsync` for example, would copy the forty thousand photos again. The first day of 1970 is one too.
#[test]
fn neutral_a_date_comes_back_to_the_last_of_its_digits() {
    let home = Home::new("digits");
    // Windows counts by a hundred nanoseconds.
    let dates = [
        ("cat.jpg", 1_700_000_000, 123_456_700),
        ("summer", 1_700_000_001, 900),
        ("summer/sea.jpg", 0, 0),
    ];
    let set = |name: &str, date| set_file_mtime(home.at("photos").join(name), date).unwrap();
    for (name, seconds, nanoseconds) in dates {
        set(name, FileTime::from_unix_time(seconds, nanoseconds));
    }
    #[cfg(unix)]
    {
        let link = home.at("photos/summer/link");
        std::os::unix::fs::symlink("sea.jpg", &link).unwrap();
        let date = FileTime::from_unix_time(900_000_000, 5_000);
        filetime::set_symlink_file_times(link, date, date).unwrap();
        set("summer", FileTime::from_unix_time(1_700_000_001, 900));
    }
    restore(check(&public_key(), &home.save()).unwrap(), &home.at("again"), None).unwrap();
    let date_of =
        |path: PathBuf| FileTime::from_last_modification_time(&fs::symlink_metadata(path).unwrap());
    for entry in ["cat.jpg", "summer", "summer/sea.jpg", "summer/link", "summer/empty"] {
        if home.at("photos").join(entry).is_symlink() || home.at("photos").join(entry).exists() {
            let (before, after) = (home.at("photos").join(entry), home.at("again").join(entry));
            assert_eq!(date_of(after), date_of(before), "{entry}");
        }
    }
}

/// The files get theirs back from `tar`. A folder changes its date each time a file is written in it.
#[test]
fn neutral_the_date_of_each_folder_comes_back() {
    let home = Home::new("folders");
    let dates = [("summer/empty", 1_000_000_000), ("summer", 900_000_000), ("", 800_000_000)];
    for (name, date) in dates {
        let folder = home.at("photos").join(name);
        set_file_mtime(folder, FileTime::from_unix_time(date, 0)).unwrap();
    }
    restore(check(&public_key(), &home.save()).unwrap(), &home.at("again"), None).unwrap();
    for (name, date) in dates {
        let metadata = fs::metadata(home.at("again").join(name)).unwrap();
        let found = FileTime::from_last_modification_time(&metadata).unix_seconds();
        assert_eq!(found, date, "{name:?}");
    }
}

#[cfg(unix)]
#[test]
fn neutral_rights_and_dates_and_links_come_back_with_the_folder() {
    let home = Home::new("dates");
    let (then, before) =
        (FileTime::from_unix_time(1_000_000_000, 0), FileTime::from_unix_time(900_000_000, 0));
    std::os::unix::fs::symlink("nowhere", home.at("photos/link")).unwrap();
    for (name, mode, date) in [
        ("photos/cat.jpg", 0o640, before),
        ("photos/summer/empty", 0o700, before),
        ("photos/summer", 0o555, then),
        ("photos", 0o750, before),
    ] {
        fs::set_permissions(home.at(name), fs::Permissions::from_mode(mode)).unwrap();
        set_file_mtime(home.at(name), date).unwrap();
    }
    restore(check(&public_key(), &home.save()).unwrap(), &home.at("again"), None).unwrap();
    let state = |name: PathBuf| {
        let metadata = fs::metadata(home.at("").join(name)).unwrap();
        let date = FileTime::from_last_modification_time(&metadata);
        (metadata.permissions().mode() & 0o777, date.unix_seconds()) // `tar` counts in seconds
    };
    for name in ["", "cat.jpg", "summer", "summer/empty", "summer/sea.jpg"] {
        let (before, after) = (Path::new("photos").join(name), Path::new("again").join(name));
        assert_eq!(state(after), state(before), "{name:?}");
    }
    assert_eq!(fs::read_link(home.at("again/link")).unwrap(), PathBuf::from("nowhere"));
    for folder in ["photos/summer", "again/summer"] {
        fs::set_permissions(home.at(folder), fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// `photos` is a link to another disk: what is there is saved, and not the link.
#[cfg(unix)]
#[test]
fn derived_a_folder_that_is_reached_by_a_link_is_saved_too() {
    let home = Home::new("link");
    std::os::unix::fs::symlink(home.at("photos"), home.at("link")).unwrap();
    fs::set_permissions(home.at("photos"), fs::Permissions::from_mode(0o750)).unwrap();
    let backup = home.at("photos.tar.zst");
    save(key(), &home.at("link"), &backup, LABEL, None).unwrap();
    restore(check(&public_key(), &backup).unwrap(), &home.at("again"), None).unwrap();
    assert!(fs::read(home.at("again/cat.jpg")).unwrap() == pattern(300_000));
    assert_eq!(fs::metadata(home.at("again")).unwrap().permissions().mode() & 0o777, 0o750);
}

/// A program writes in its log while the backup reads it. The files that come after the log in the archive are still there.
#[test]
fn breaking_a_file_that_grows_while_it_is_read_spoils_nothing() {
    let home = Home::new("grows");
    let log = home.at("photos/a.log");
    fs::write(&log, pattern(1_000_000)).unwrap();
    let is_over = AtomicBool::new(false);
    let backup = thread::scope(|scope| {
        scope.spawn(|| {
            let mut log = File::options().append(true).open(&log).unwrap();
            // At most so much: read to its end, a file that never stops growing would fill the disk.
            for _ in 0..50_000 {
                if is_over.load(Ordering::Relaxed) {
                    return;
                }
                log.write_all(&[b'x'; 1_000]).unwrap();
            }
        });
        let backup = home.save();
        is_over.store(true, Ordering::Relaxed);
        backup
    });
    restore(check(&public_key(), &backup).unwrap(), &home.at("again"), None).unwrap();
    assert!(fs::read(home.at("again/a.log")).unwrap().starts_with(&pattern(1_000_000)));
    assert!(fs::read(home.at("again/cat.jpg")).unwrap() == pattern(300_000));
}

/// A program that runs has a socket or a pipe there. They come back with the program, and hold nothing.
#[cfg(unix)]
#[test]
fn neutral_sockets_and_pipes_stay_out() {
    let home = Home::new("pipe");
    let pipe = home.at("photos/pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    // A path to a socket takes 104 bytes at most.
    let short = PathBuf::from(format!("/tmp/backup-{}", std::process::id()));
    std::os::unix::fs::symlink(home.at("photos"), &short).unwrap();
    let listening = std::os::unix::net::UnixListener::bind(short.join("socket"));
    fs::remove_file(&short).unwrap();
    let _listening = listening.unwrap();
    let backup = home.at("photos.tar.zst");
    let left_out = save(key(), &home.at("photos"), &backup, LABEL, None).unwrap();
    assert_eq!(left_out, [pipe, home.at("photos/socket")]); // whoever saves hears of it
    restore(check(&public_key(), &backup).unwrap(), &home.at("again"), None).unwrap();
    let entries = fs::read_dir(home.at("again")).unwrap();
    let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["cat.jpg", "summer"]);
}

/// The program says it, since nobody looks for a name that they were not given.
#[cfg(unix)]
#[test]
fn breaking_what_stays_out_is_told_to_whoever_saves() {
    let home = Home::new("told");
    let (secret, photos, backup) = (home.at("my.secret"), home.at("photos"), home.at("b"));
    make_key(&secret, &home.at("my.public")).unwrap();
    let pipe = home.at("photos/pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let told = answer(&[&"save", &secret, &photos, &backup, &LABEL]).unwrap();
    let expected = [
        named(&backup, &"signed, and read back"),
        named(&pipe, &"not in it: a pipe, a socket or a device holds nothing"),
    ];
    assert_eq!(told, expected.join("\n"));
    fs::remove_file(pipe).unwrap();
    fs::remove_file(&backup).unwrap();
    let told = answer(&[&"save", &secret, &photos, &backup, &LABEL]).unwrap();
    assert_eq!(told, expected[0]);
}

/// In thirty years, one photo is wanted, and not the forty thousand others.
#[test]
fn passing_one_file_or_one_folder_comes_back_alone() {
    let home = Home::new("part");
    let lock = new_lock(&home, "my.lock");
    let backup = home.at("photos.tar.zst");
    save(key(), &home.at("photos"), &backup, LABEL, Some(&lock)).unwrap();
    let checked = || check(&public_key(), &backup).unwrap();
    let refused = names_in(checked(), None).unwrap_err().to_string();
    assert_eq!(refused, "this backup is locked: give its lock at the end");
    let names = names_in(checked(), Some(&lock)).unwrap();
    let expected = [".", "cat.jpg", "summer", "summer/empty", "summer/sea.jpg"].map(PathBuf::from);
    assert_eq!(names, expected);

    let take = |name: &str, folder: &str| {
        restore_part(checked(), Path::new(name), &home.at(folder), Some(&lock))
    };
    take("summer/sea.jpg", "sea").unwrap();
    assert_eq!(fs::read(home.at("sea/summer/sea.jpg")).unwrap(), pattern(9));
    assert!(!home.at("sea/cat.jpg").exists() && !home.at("sea/summer/empty").exists());
    take("./summer/", "summer").unwrap();
    assert!(home.at("summer/summer/empty").is_dir() && home.at("summer/summer/sea.jpg").exists());
    assert!(!home.at("summer/cat.jpg").exists());
    let refused = take("sum", "none").unwrap_err();
    let reason = "sum: the backup holds nothing of this name";
    assert_eq!(refused, named(&home.at("none"), &reason));
    assert!(!home.at("none").exists() && !home.at("none.unfinished").exists());
}

/// "one-file: utxo.json" was taken for the name of the file: it was that of a folder.
#[test]
fn derived_the_answer_says_where_the_file_is() {
    let home = Home::new("where");
    let (secret, public) = (home.at("my.secret"), home.at("my.public"));
    let (photos, backup, found) = (home.at("photos"), home.at("b"), home.at("found"));
    make_key(&secret, &public).unwrap();
    answer(&[&"save", &secret, &photos, &backup, &LABEL]).unwrap();
    let said = answer(&[&"take", &public, &backup, &"./summer/sea.jpg", &found]).unwrap();
    let file = found.join("summer/sea.jpg");
    assert!(file.is_file());
    let made_at = check(&read(&public).unwrap(), &backup).unwrap().made_at;
    assert_eq!(said, named(&file, &format!("from \"{LABEL}\", as it was on {made_at}")));
}

/// The record of a crack was put back as it was before the crack: the old backup is signed too, by the same key, with the same label.
#[test]
fn breaking_an_older_backup_does_not_pass_for_the_last_one() {
    let home = Home::new("older");
    let (secret, public, backup) = (home.at("my.secret"), home.at("my.public"), home.at("b"));
    make_key(&secret, &public).unwrap();
    let earliest = timestamp_of(seconds_now());
    answer(&[&"save", &secret, &home.at("photos"), &backup, &LABEL]).unwrap();
    let made_at = check(&read(&public).unwrap(), &backup).unwrap().made_at;
    assert!(earliest <= made_at && made_at <= timestamp_of(seconds_now()), "{made_at}");

    let whole = named(&backup, &format!("whole, signed as \"{LABEL}\", made {made_at}"));
    assert_eq!(answer(&[&"check", &public, &backup]).unwrap(), whole);
    for that_day_or_before in [&made_at[..10], &made_at, "2020-01-01"] {
        assert_eq!(answer(&[&"check", &public, &backup, &that_day_or_before]).unwrap(), whole);
    }
    for later in ["2999-01-01", "2999-12-31T23:59:59Z"] {
        let expected = format!("this is an older backup, made {made_at}, before {later}");
        let refused = answer(&[&"check", &public, &backup, &later]).unwrap_err();
        assert_eq!(refused, named(&backup, &expected));
    }
}

/// As text, `2026-1-5` comes after the whole of 2026, and `12-27` before all: one refuses good backups, and the other lets all of them pass.
#[test]
fn breaking_what_is_not_a_date_is_refused_before_the_backup_is_read() {
    for wrong in ["12-27", "2026-1-5", "2026-12", "2026-12-27T17", "2026-12-27 17:31:05Z", "é"] {
        let refused = answer(&[&"check", &"no-such.public", &"no-such.zst", &wrong]).unwrap_err();
        let models = "2026-12-27, or 2026-12-27T17:31:05Z";
        assert_eq!(refused, format!("{wrong}: write a date as {models}"));
    }
    let words: [&dyn AsRef<OsStr>; 5] = [&"check", &"k", &"b", &"2026-12-27", &"more"];
    assert_eq!(answer(&words).unwrap_err(), "more: this word is one too many");
}

/// Those that the first version made pass for new ones, whatever their age: nothing in them says when.
#[test]
fn breaking_a_backup_without_a_date_says_which_program_opens_it() {
    let home = Home::new("first-version");
    let backup = home.at("old.tar.zst");
    let archive = pattern(500);
    for (mark, label) in [("SAFEBACK", "a"), ("SAFELOCK", LABEL)] {
        let seal = [mark.as_bytes(), &Sha256::digest(&archive), label.as_bytes()].concat();
        let signature = sign_stateless(&seal, b"safe-backup v1", key(), None).unwrap();
        let contents = [&seal, signature.as_bytes()].concat();
        let part = write_skippable_frame(SkippableVariant::new(0).unwrap(), &contents).unwrap();
        fs::write(&backup, [part, archive.clone()].concat()).unwrap();
        let why = "the first version of this program made it, and did not sign its date: take it out with that version, and save it again";
        assert_eq!(refusal(check(&public_key(), &backup)), named(&backup, &why));
    }
}

/// In thirty years, this program may be lost. The page says what is where, and any library of SHRINCS and of SHA-256 is enough.
#[test]
fn derived_the_signature_is_where_the_page_says() {
    let home = Home::new("by-hand");
    let backup = fs::read(home.save()).unwrap();
    let archive_start = 8 + 8 + 32 + 20 + LABEL.len() + 5_777;
    let (seal, archive) = backup.split_at(archive_start);
    let (signed, signature) = seal[8..].split_at(8 + 32 + 20 + LABEL.len());
    verify(signed, signature, b"safe-backup v2", &public_key()).unwrap();
    assert_eq!(&signed[..8], b"SAFEBAK2");
    assert_eq!(signed[8..40], Sha256::digest(archive));
    assert!(signed[40..60].starts_with(b"20") && signed[40..60].ends_with(b"Z"));
    assert_eq!(&signed[60..], LABEL.as_bytes());
}

/// The accounts are for one person alone, and their open backup too. A locked one may be read by whoever keeps it, to check it.
#[cfg(unix)]
#[test]
fn derived_an_open_backup_is_for_its_owner_alone() {
    let home = Home::new("alone");
    let lock = new_lock(&home, "my.lock");
    let locked = home.at("locked");
    save(key(), &home.at("photos"), &locked, LABEL, Some(&lock)).unwrap();
    let others = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o044;
    assert_eq!(others(&home.save()), 0);
    assert_ne!(others(&locked), 0);
}
