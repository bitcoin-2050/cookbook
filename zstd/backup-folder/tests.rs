use std::io::Read;
use std::path::PathBuf;
use std::thread;

use super::*;
use backup::{Tar, save_files_from};
use sealed::{Archive, BRANCH_SALT_BYTES, Refusal, Saved};
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

/// A folder to save, the two keys, and the disk of somebody else.
struct Home(TestFolder);

impl Home {
    fn new(name: &str) -> Self {
        let folder = TestFolder::new(name);
        folder.write("photos/list.txt", b"three pictures\n");
        folder.write("photos/summer/beach.raw", &picture());
        folder.write("photos/summer/beach copy.raw", &picture());
        new_keys(&folder.join("home.key"), &folder.join("server.key")).unwrap();
        Self(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn save(&self, name: &str) -> PathBuf {
        let mut tar = Command::new("tar");
        tar.args(["-cf", "-", "-C"]).arg(self.at("photos")).arg(".");
        let backup = self.at(name);
        save_output_of(&mut tar, "photos", &self.at("server.key"), &backup).unwrap();
        backup
    }

    /// What `backup-folder save` does.
    fn save_folder(&self, folder: &str, backups: &Path, count: &str) -> Outcome {
        save_folder(&self.at(folder), None, &self.at("server.key"), backups, &count.into())
    }

    /// What the server prints that night.
    fn dump(&self, content: &[u8], name: &str) -> Vec<u8> {
        let (printed, backup) = (self.0.write("printed", content), self.at(name));
        let mut cat = Command::new("cat");
        save_output_of(cat.arg(printed), "shop", &self.at("server.key"), &backup).unwrap();
        fs::read(backup).unwrap()
    }

    fn restore(&self, backup: &Path) -> Outcome {
        restore(&self.at("home.key"), backup, &self.at("back"))
    }

    fn read(&self, backup: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut content = Vec::new();
        open(backup, &self.at("home.key"))?.content.read_to_end(&mut content)?;
        Ok(content)
    }
}

/// Four megabytes that nothing shortens, but a copy of itself.
fn picture() -> Vec<u8> {
    let numbers = (1..500_000_u64).map(|pixel| pixel.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    numbers
        .flat_map(|number| (number ^ (number >> 29)).wrapping_mul(number).to_le_bytes())
        .collect()
}

/// The mark, the number of the key, and what was drawn at random.
const START_BYTES: usize = 8 + 4 + BRANCH_SALT_BYTES;

/// The sealed pieces of a backup, each with its length in front.
fn pieces_of(backup: &[u8]) -> Vec<&[u8]> {
    let (mut pieces, mut rest) = (Vec::new(), &backup[START_BYTES..]);
    while let Some(length) = rest.first_chunk::<4>() {
        let (piece, after) = rest.split_at(4 + u32::from_be_bytes(*length) as usize);
        pieces.push(piece);
        rest = after;
    }
    pieces
}

/// A backup that starts as this one, with other pieces.
fn joined(backup: &[u8], pieces: &[&[u8]]) -> Vec<u8> {
    [&backup[..START_BYTES], pieces.concat().as_slice()].concat()
}

#[test]
fn passing_a_folder_comes_back_with_its_files() {
    let home = Home::new("backup-passing");
    let backup = home.save("disk");
    home.restore(&backup).unwrap();
    assert_eq!(fs::read(home.at("back/list.txt")).unwrap(), b"three pictures\n");
    assert!(fs::read(home.at("back/summer/beach.raw")).unwrap() == picture());
    assert!(!home.0.names().iter().any(|name| name.ends_with("unfinished")));
}

/// All that the one who holds the disk can do.
#[test]
fn breaking_a_backup_that_somebody_changed_is_refused() {
    let home = Home::new("backup-breaking");
    let (first, second) = (home.save("first"), home.save("second"));
    let (first, second) = (fs::read(first).unwrap(), fs::read(second).unwrap());
    let (pieces, others) = (pieces_of(&first), pieces_of(&second));
    let count = pieces.len();
    assert!(count > 4);

    let changed_at = |place: usize| {
        let mut changed = first.clone();
        changed[place] ^= 1;
        changed
    };
    let mut swapped = pieces.clone();
    swapped.swap(2, 3);
    let mut mixed = pieces.clone();
    mixed[2] = others[2];
    let (wrong, cut) =
        ("it was changed, or this is not its key", "the end of this backup is missing");
    for (bytes, reason) in [
        (changed_at(first.len() / 2), wrong),
        // The number of the key, then what was drawn at random.
        (changed_at(8), wrong),
        (changed_at(11), wrong),
        (changed_at(12), wrong),
        (changed_at(START_BYTES - 1), wrong),
        (joined(&first, &swapped), "a piece of this backup is not in its place"),
        (joined(&first, &mixed), wrong),
        (joined(&second, &pieces), wrong),
        (joined(&first, &pieces[..count - 1]), cut),
        (first[..first.len() - 1].to_vec(), cut),
        (first[..START_BYTES - 1].to_vec(), cut),
        // Noise behind the last piece, or a whole other night.
        ([&first[..], b"noise"].concat(), "this backup was changed"),
        ([&first[..], &second].concat(), "this backup was changed"),
        (joined(&first, &pieces[1..]), "its beginning is missing"),
        (b"PK a zip".to_vec(), "this is not a backup"),
    ] {
        let backup = home.0.write("bad", &bytes);
        let expected = format!("{}: {reason}", backup.display());
        assert_eq!(refusal(home.restore(&backup)), expected);
        assert!(!home.0.names().iter().any(|name| name.starts_with("back")));
    }
}

/// Whoever breaks into the server has its key, and the disk with all the backups.
#[test]
fn breaking_a_stolen_server_does_not_open_the_backups_of_before() {
    let home = Home::new("backup-stolen");
    let backup = fs::read(home.save("disk")).unwrap();
    let written = fs::read(home.at("server.key")).unwrap();
    let stolen = Saved::from_bytes(&key_files::without_its_check(&written).unwrap()[32..]).unwrap();
    let salt = backup[12..START_BYTES].try_into().unwrap();
    let mut thieves = [
        Archive::new(stolen.clone()),
        Archive::new(stolen.branch(salt, 1).unwrap()),
        Archive::new(stolen.branch(salt, 1_024).unwrap()),
    ];
    for piece in pieces_of(&backup) {
        for thief in &mut thieves {
            assert_eq!(thief.open(&piece[4..]), Err(Refusal::WrongSeal));
        }
    }
    assert!(!backup.windows(8).any(|text| text == b"pictures"));
}

/// The server was put back as it was yesterday, with its key: two nights had the same keys and the same numbers. Whoever holds the disk had the
/// difference of the two contents, read one with the other, and could put a piece of one night in the other.
#[test]
fn breaking_a_server_put_back_as_it_was_opens_nothing() {
    let home = Home::new("backup-put-back");
    let key = home.at("server.key");
    let as_it_was = fs::read(&key).unwrap();
    // Nothing shortens them: they go in the backup as they are.
    let (monday, tuesday) = (&picture()[..3_000], &picture()[500_000..503_000]);
    let first = home.dump(monday, "monday");
    fs::write(&key, as_it_was).unwrap();
    let second = home.dump(tuesday, "tuesday");
    assert_eq!(first[8..12], second[8..12], "the same key of the server");

    let difference = |one: &[u8], other: &[u8]| -> Vec<u8> {
        one.iter().zip(other).map(|(one, other)| one ^ other).collect()
    };
    let of_the_contents = difference(monday, tuesday);
    let on_the_disk = difference(&first, &second);
    let looked_for = &of_the_contents[1_000..1_016];
    assert!(!on_the_disk.windows(16).any(|part| part == looked_for));

    let (pieces, others) = (pieces_of(&first), pieces_of(&second));
    let mixed = home.0.write("mixed", &joined(&first, &[pieces[0], others[1]]));
    assert_eq!(refusal(home.read(&mixed)), "it was changed, or this is not its key");
    // Each night opens at home all the same.
    assert_eq!(home.read(&home.at("monday")).unwrap(), monday);
    assert_eq!(home.read(&home.at("tuesday")).unwrap(), tuesday);
}

/// The two keys are files that look alike.
#[test]
fn breaking_one_key_in_the_place_of_the_other_is_told() {
    let home = Home::new("backup-keys");
    let backup = home.save("disk");
    let (server, at_home) = (home.at("server.key"), home.at("home.key"));
    let to_open =
        "this is the key of the server, that only makes backups: take the one that stayed at home";
    let error = refusal(restore(&server, &backup, &home.at("back")));
    assert_eq!(error, format!("{}: {to_open}", server.display()));
    let to_save = "this is the key of home, that opens everything: a server needs the other one";
    let mut echo = Command::new("echo");
    let error = refusal(save_output_of(echo.arg("hi"), "hi", &at_home, &home.at("other")));
    assert_eq!(error, format!("{}: {to_save}", at_home.display()));
    let picture = home.at("photos/list.txt");
    let error = refusal(save_output_of(echo.arg("hi"), "hi", &picture, &home.at("other")));
    assert_eq!(error, format!("{}: this is no key of a server", picture.display()));
}

/// One bit turned on the disk of the server: every backup from then on was sealed under a key that nobody had at home, and nobody knew before the day of the fire.
#[test]
fn breaking_the_key_of_a_server_with_one_wrong_bit_makes_no_backup() {
    let home = Home::new("backup-wrong-bit");
    let server = home.at("server.key");
    let whole = fs::read(&server).unwrap();
    let mut echo = Command::new("echo");
    for place in (0..whole.len()).step_by(5) {
        let mut damaged = whole.clone();
        damaged[place] ^= 1;
        fs::write(&server, damaged).unwrap();
        let error = refusal(save_output_of(echo.arg("hi"), "hi", &server, &home.at("other")));
        assert_eq!(error, format!("{}: this is no key of a server", server.display()), "{place}");
        assert!(!home.at("other").exists());
    }
}

/// Beside a new key, what was left of an older one is wiped. A link of that name, put there by somebody, had the file of their choice wiped.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_a_key_leads_nowhere() {
    use key_files::KeptLine;
    use sealed::Direction;
    use std::os::unix::fs::symlink;
    let folder = TestFolder::new("backup-links");
    let (home, server) = (folder.join("home.key"), folder.join("server.key"));
    let theirs = folder.write("theirs", b"precious");
    let not_there = folder.join("not-there");
    symlink(&theirs, folder.join("home.key.from-device")).unwrap();
    symlink(&not_there, folder.join("home.key.to-device")).unwrap();
    new_keys(&home, &server).unwrap();
    assert_eq!(fs::read(&theirs).unwrap(), b"precious");

    // The next key of the server is written under a name that is known too, and then takes its place.
    for (target, name) in [(&not_there, "first"), (&theirs, "second")] {
        symlink(target, folder.join("server.key.unfinished")).unwrap();
        let mut echo = Command::new("echo");
        let backup = folder.join(name);
        save_output_of(echo.arg("hi"), "hi", &server, &backup).unwrap();
    }
    for target in [&not_there, &theirs] {
        let lock = folder.join("home.key.from-device.lock");
        fs::remove_file(&lock).ok();
        symlink(target, &lock).unwrap();
        let refused = refusal(KeptLine::beside(&home, Direction::FromDevice, 1));
        assert!(refused.ends_with("a link, or a folder, is in the place of its lock"), "{refused}");
    }
    assert_eq!(fs::read(theirs).unwrap(), b"precious");
    assert!(!not_there.exists());
}

/// The disk is not there one night: its place is an ordinary folder of the server, and the backups went on the disk that they are to outlive.
#[test]
fn breaking_a_disk_that_is_not_there_is_told() {
    let home = Home::new("backup-no-disk");
    fs::create_dir(home.at("rented")).unwrap();
    let backups = home.at("rented/backups");
    let advice = "no such folder: is the disk there? The first time, make it yourself";
    let expected = format!("{}: {advice}", backups.display());
    assert_eq!(refusal(home.save_folder("photos", &backups, "14")), expected);
    assert!(!backups.exists());
}

#[test]
fn breaking_a_command_that_fails_makes_no_backup() {
    let home = Home::new("backup-command");
    let backup = home.at("disk");
    let outcome = |program: &str, arguments: &[&str]| {
        let mut command = Command::new(program);
        command.args(arguments).stderr(Stdio::null());
        refusal(save_output_of(&mut command, "photos", &home.at("server.key"), &backup))
    };
    assert!(outcome("tar", &["-cf", "-", "/no such folder"]).starts_with("tar failed, and no"));
    assert_eq!(outcome("true", &[]), "true printed nothing, and no backup was made");
    assert!(outcome("no-such-program", &[]).starts_with("no-such-program: "));
    assert_eq!(home.0.names(), ["home.key", "photos", "server.key", "server.key.lock"]);
}

/// A log grows at three in the morning, and `tar` says it with a 1: there was no backup, that night and all the others.
#[test]
fn breaking_a_file_that_changes_costs_no_backup() {
    let home = Home::new("backup-changes");
    let nights = home.at("nights");
    fs::create_dir(&nights).unwrap();
    let night = |tar: Tar, code: u32, name: &str| {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("echo the others are whole; exit {code}")]);
        let (key, backup) = (home.at("server.key"), nights.join(name));
        let saved = save_files_from(tar, &mut command, "photos", &key, &backup);
        saved.map(|(_, files)| files).map_err(|error| error.to_string())
    };
    assert_eq!(night(Tar::Gnu, 0, "quiet"), Ok(Files::AsTheyWere));
    assert_eq!(night(Tar::Gnu, 1, "at-work"), Ok(Files::SomeChanged));
    // It could not read a file, or this is another `tar`, that says 1 for that too.
    for (tar, code) in [(Tar::Gnu, 2), (Tar::Another, 1)] {
        let refusal = night(tar, code, "missing").unwrap_err();
        assert!(refusal.starts_with("sh failed, and no backup was made: "), "{refusal}");
    }
    assert_eq!(files_in(&nights), ["at-work", "quiet"]);
    assert_eq!(home.read(&nights.join("at-work")).unwrap(), b"the others are whole\n");
}

/// The backup is there with the others, the oldest ones leave, and the program ends with an error all the same: a file may be cut in it.
#[test]
fn derived_a_backup_with_a_file_that_changed_is_told_and_counts() {
    let home = Home::new("backup-told");
    let (key, nights) = (home.at("server.key"), home.at("nights"));
    fs::create_dir(&nights).unwrap();
    for files in [Files::AsTheyWere, Files::SomeChanged, Files::SomeChanged] {
        let make = |backup: &Path| {
            let mut echo = Command::new("echo");
            Ok((save_output_of(echo.arg("a plan"), "plans", &key, backup)?, files))
        };
        let outcome = save_made_by(make, "plans", "plans", &key, &nights, &"2".into());
        let is_told =
            outcome.is_err_and(|error| error.to_string().starts_with("the backup is made"));
        assert_eq!(is_told, files == Files::SomeChanged);
    }
    assert_eq!(files_in(&nights).len(), 2);
}

/// Two servers write in one folder of the rented disk, and none sees the locks of the other.
#[test]
fn neutral_what_another_server_is_writing_stays() {
    let home = Home::new("backup-shared");
    let nights = home.at("nights");
    fs::create_dir(&nights).unwrap();
    home.save_folder("photos", &nights, "3").unwrap();
    let ours = files_in(&nights).remove(0);
    let theirs = "photos-0badcafe-0001-2026-12-26-030000.backup";
    let begun = [ours.as_str(), theirs].map(|name| format!("{name}.0f3c5a7e9b1d2468.unfinished"));
    for name in &begun {
        fs::write(nights.join(name), "half").unwrap();
    }
    home.save_folder("photos", &nights, "3").unwrap();
    assert!(!nights.join(&begun[0]).exists(), "a cut of power had left it here");
    assert!(nights.join(&begun[1]).exists());
}

/// 100 KB the first night, 3 MB after six: each backup held those of before.
#[test]
fn breaking_the_backups_are_not_saved_with_the_folder() {
    let home = Home::new("backup-inside");
    let save_in = |backups: &Path| refusal(home.save_folder("photos", backups, "14"));
    let itself = "the backups would hold themselves: put them outside of the folder";
    let round = home.at("photos/summer/../backups");
    for inside in [home.at("photos"), home.at("photos/backups/of/the/year"), round] {
        assert_eq!(save_in(&inside), format!("{}: {itself}", inside.display()));
    }
    assert!(!home.at("photos/backups").exists());
    // `photos-backups` is beside `photos`, and not in it.
    fs::create_dir(home.at("photos-backups")).unwrap();
    assert_eq!(save_in(&home.at("photos-backups")), "accepted");
}

#[test]
fn neutral_what_is_already_there_is_not_touched() {
    let home = Home::new("backup-neutral");
    let backup = home.save("disk");
    let before = fs::read(&backup).unwrap();
    let mut echo = Command::new("echo");
    let again = refusal(save_output_of(echo.arg("hi"), "hi", &home.at("server.key"), &backup));
    assert_eq!(again, format!("{}: there is something of this name already", backup.display()));
    assert!(fs::read(&backup).unwrap() == before);

    let photos = home.at("photos");
    let expected = format!("{}: there is something of this name already", photos.display());
    assert_eq!(refusal(restore(&home.at("home.key"), &backup, &photos)), expected);
}

/// Saves what these two slow commands print, the second one half a second after the first, as two lines of `crontab` do.
fn save_both(home: &Home, names: [&str; 2]) -> [String; 2] {
    let backups = home.at("disk");
    fs::create_dir_all(&backups).unwrap();
    thread::scope(|scope| {
        let programs = [0, 1].map(|place| {
            let backups = &backups;
            scope.spawn(move || {
                thread::sleep(std::time::Duration::from_millis(place as u64 * 500));
                let mut slow = Command::new("sh");
                slow.args(["-c", "sleep 2; echo hi"]);
                let (name, key) = (names[place], home.at("server.key"));
                refusal(save(&mut slow, name, name, &key, backups, &"14".into()))
            })
        });
        programs.map(|program| program.join().unwrap())
    })
}

/// A folder and a database, both at three in the morning, with one key: the second one was refused, and one of the two was missing each night.
#[test]
fn neutral_two_backups_at_the_same_hour_are_both_made() {
    let home = Home::new("backup-same-hour");
    assert_eq!(save_both(&home, ["plans", "shop"]), ["accepted", "accepted"]);
    let made = files_in(&home.at("disk"));
    assert_eq!(made.len(), 2, "{made:?}");
    for (name, backup) in ["plans", "shop"].into_iter().zip(&made) {
        assert!(backup.starts_with(name), "{backup}");
        let opened = open(&home.at("disk").join(backup), &home.at("home.key")).unwrap();
        assert_eq!(opened.what, name);
    }
    let numbers: Vec<Vec<u8>> = made
        .iter()
        .map(|name| fs::read(home.at("disk").join(name)).unwrap()[8..12].to_vec())
        .collect();
    assert_ne!(numbers[0], numbers[1], "each has a key of its own");
}

/// Last night's is still on its way, on a slow line: each night would add one more.
#[test]
fn breaking_the_same_backup_is_not_made_twice_at_once() {
    let home = Home::new("backup-at-once");
    let [first, second] = save_both(&home, ["plans", "plans"]);
    assert_eq!(first, "accepted");
    assert!(second.ends_with("another program is at work here"), "{second}");
    assert_eq!(files_in(&home.at("disk")).len(), 1);
}

/// `/srv/shop/data` and `/srv/blog/data`, on the same disk: each night removed the backups of the other.
#[test]
fn neutral_two_folders_of_one_name_keep_their_own_backups() {
    let home = Home::new("backup-one-name");
    let backups = home.at("disk");
    fs::create_dir(&backups).unwrap();
    for shop in ["shop", "blog"] {
        home.0.write(&format!("{shop}/data/what.txt"), shop.as_bytes());
    }
    for _ in 0..3 {
        for folder in ["shop/data", "blog/data"] {
            home.save_folder(folder, &backups, "2").unwrap();
        }
    }
    let mut kept: Vec<String> = files_in(&backups)
        .iter()
        .map(|name| open(&backups.join(name), &home.at("home.key")).unwrap().what)
        .collect();
    kept.sort();
    let place = |folder: &str| home.at(folder).canonicalize().unwrap().display().to_string();
    let (shop, blog) = (place("shop/data"), place("blog/data"));
    assert_eq!(kept, [blog.as_str(), &blog, &shop, &shop]);
}

/// The same path on two servers, that have two pairs of keys and one disk.
#[test]
fn derived_two_servers_never_have_the_same_series() {
    let (one, other) = (Home::new("backup-one-server"), Home::new("backup-other-server"));
    let series = |home: &Home, what: &str| series_of("data", what, &home.at("server.key")).unwrap();
    let first = series(&one, "/srv/data");
    assert_ne!(first, series(&other, "/srv/data"));
    assert_ne!(first, series(&one, "/srv/shop/data"));
    // The key goes forward each night, and the series stays.
    one.save("disk");
    assert_eq!(first, series(&one, "/srv/data"));
    let digits = first.strip_prefix("data-").unwrap();
    assert!(digits.len() == 8 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()), "{first}");
}

#[test]
fn passing_a_backup_takes_the_name_that_you_give() {
    let home = Home::new("backup-name");
    let (backups, key) = (home.at("disk"), home.at("server.key"));
    fs::create_dir(&backups).unwrap();
    let save_as = |name: &'static str| {
        save_folder(&home.at("photos"), Some(name.into()), &key, &backups, &"14".into())
    };
    save_as("each month").unwrap();
    let made = files_in(&backups);
    assert!(made[0].starts_with("each month-"), "{made:?}");
    let error = refusal(save_as("a/b"));
    assert_eq!(error, "a/b: this is the name of files, and it has no / in it");
}

#[test]
fn inverse_a_dump_comes_back_as_it_was_printed() {
    let home = Home::new("backup-inverse");
    let backup = home.at("disk");
    let mut dump = Command::new("printf");
    dump.arg("create table orders;");
    save_output_of(&mut dump, "shop", &home.at("server.key"), &backup).unwrap();
    assert_eq!(home.read(&backup).unwrap(), b"create table orders;");
    assert_eq!(open(&backup, &home.at("home.key")).unwrap().what, "shop");
}

#[test]
fn derived_the_oldest_backups_of_the_same_name_leave() {
    let folder = TestFolder::new("backup-derived");
    let old = "photos-0009-2026-12-24-030000.backup";
    let new = "photos-0011-2026-12-26-030000.backup";
    let others = [
        "photos-old-0001-2020-01-01-030000.backup",
        "photos-2026-12-24-030000.backup",
        "photos-0002-2019.backup",
        "photos-notes.backup",
        "photos.txt",
    ];
    for name in [old, "photos-0010-2026-12-25-030000.backup", new].iter().chain(&others) {
        folder.write(name, b"");
    }
    let newest = folder.join(new);
    assert_eq!(keep_the_last(2, "photos", &newest).unwrap(), [folder.join(old)]);
    assert_eq!(folder.names().len(), 7);
    // Whatever the number asked, the last one stays.
    keep_the_last(0, "photos", &newest).unwrap();
    let mut expected = others.to_vec();
    expected.push(new);
    expected.sort_unstable();
    assert_eq!(folder.names(), expected);
}

/// `… 0`, for "no limit" as elsewhere, removed the nights before.
#[test]
fn breaking_no_backup_to_keep_is_refused_before_one_is_made() {
    let home = Home::new("backup-zero");
    let backups = home.0.join("disk");
    fs::create_dir(&backups).unwrap();
    home.0.write("photos/a.jpg", b"a picture");
    home.save_folder("photos", &backups, "4").unwrap();
    for count in ["0", "-1", "all"] {
        let expected = format!("{count}: say how many backups to keep, 1 or more");
        assert_eq!(refusal(home.save_folder("photos", &backups, count)), expected);
    }
    assert_eq!(fs::read_dir(&backups).unwrap().count(), 1);
}

/// The clock was ahead for some nights, or its battery is dead and it starts again in 1970: each night, the backup just made was taken for
/// the oldest one, and removed.
#[test]
fn breaking_a_clock_that_was_wrong_costs_no_backup() {
    let home = Home::new("backup-clock");
    let backups = home.at("disk");
    fs::create_dir(&backups).unwrap();
    let save = || home.save_folder("photos", &backups, "3").unwrap();
    for wrong_date in ["2099-01-01", "1970-01-01"] {
        for _ in 0..3 {
            save();
        }
        let mut kept = files_in(&backups);
        for file in &mut kept {
            // `photos-3f9a21b0-0001-`, the date, `-030059.backup`
            let date = file.len() - 24..file.len() - 14;
            let mut renamed = file.clone();
            renamed.replace_range(date, wrong_date);
            fs::rename(backups.join(&*file), backups.join(&renamed)).unwrap();
            *file = renamed;
        }
        for night in 1..=3 {
            save();
            let now = files_in(&backups);
            assert_eq!(now.len(), 3);
            assert_eq!(now[..3 - night], kept[night..], "night {night} after {wrong_date}");
        }
    }
}

/// Whoever holds the disk gives a number that nothing comes after.
#[test]
fn breaking_no_name_on_the_disk_makes_the_new_backup_an_old_one() {
    let home = Home::new("backup-names");
    let folder = home.at("photos").canonicalize().unwrap();
    let series = series_of("photos", &folder.to_string_lossy(), &home.at("server.key")).unwrap();
    let last_of_all = format!("disk/{series}-{}-9999-12-31-235959.backup", u64::MAX);
    home.0.write(&last_of_all, b"theirs");
    let backups = home.at("disk");
    home.save_folder("photos", &backups, "1").unwrap();
    let kept = files_in(&backups);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(!home.read(&backups.join(&kept[0])).unwrap().is_empty());
}

/// In the order of the names.
fn files_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

#[test]
fn derived_a_copy_of_a_file_takes_nearly_nothing() {
    let home = Home::new("backup-size");
    let backup_bytes = fs::metadata(home.save("disk")).unwrap().len();
    let picture_bytes = picture().len() as u64;
    assert!(backup_bytes < picture_bytes + picture_bytes / 100, "{backup_bytes}");
}
