use std::fs;
use std::io;
use std::path::PathBuf;

use fingerprints::{BEING_WRITTEN, Fingerprints, Found};

use super::*;

/// The size of the film: more than what is read at once, three times over.
const FILM_BYTES: usize = (3 << 20) + 1;

/// A folder of its own for each test, removed at the end.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("folder-fingerprints-{}-{name}", std::process::id()));
        fs::create_dir_all(folder.join("photos/2026")).unwrap();
        let folder = Self(folder);
        folder.write("empty", b"");
        folder.write("2026/sea.jpg", b"the sea");
        folder.write("2026/film.mp4", &vec![7; FILM_BYTES]);
        folder
    }

    fn photos(&self) -> PathBuf {
        self.0.join("photos")
    }

    fn list(&self) -> PathBuf {
        self.0.join("list")
    }

    fn write(&self, name: &str, content: &[u8]) {
        fs::write(self.photos().join(name), content).unwrap();
    }

    fn found(&self) -> Found {
        fingerprints_of(&self.photos(), &self.list()).unwrap()
    }

    fn saved(&self) -> Fingerprints {
        save(&self.found(), &self.list()).unwrap();
        read_list(&self.list()).unwrap()
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_each_change_is_named() {
    let folder = TestFolder::new("passing");
    let saved = folder.saved();
    let mut film = vec![7; FILM_BYTES];
    film[2 << 20] = 6;
    folder.write("2026/film.mp4", &film);
    folder.write("2026/hill.jpg", b"a hill");
    fs::remove_file(folder.photos().join("empty")).unwrap();
    assert_eq!(
        changes_between(&saved, &folder.found()),
        ["changed: 2026/film.mp4", "gone: empty", "new: 2026/hill.jpg"]
    );
}

/// Somebody put a page of their own in the site, by a link: no file was changed, and none came.
#[cfg(unix)]
#[test]
fn breaking_a_link_that_comes_or_leads_elsewhere_is_named() {
    use std::os::unix::fs::symlink;
    let folder = TestFolder::new("links");
    let at = |name: &str| folder.photos().join(name);
    symlink("2026", at("this-year")).unwrap();
    symlink("empty", at("odd\nname")).unwrap();
    let saved = folder.saved();
    assert_eq!(changes_between(&saved, &folder.found()), Vec::<String>::new());
    symlink("/tmp/evil.php", at("new.php")).unwrap();
    fs::remove_file(at("this-year")).unwrap();
    symlink("/tmp", at("this-year")).unwrap();
    fs::remove_file(at("odd\nname")).unwrap();
    let changes = changes_between(&saved, &folder.found());
    assert_eq!(changes, ["gone: odd\\nname", "changed: this-year", "new link: new.php"]);
}

/// The folder of a delivery is not where it was when the list was made.
#[test]
fn passing_the_folder_may_have_moved() {
    let folder = TestFolder::new("moved");
    let saved = folder.saved();
    let elsewhere = folder.0.join("on another disk");
    fs::rename(folder.photos(), &elsewhere).unwrap();
    let found = fingerprints_of(&elsewhere, &folder.list()).unwrap();
    assert_eq!(changes_between(&saved, &found), [""; 0]);
}

#[test]
fn breaking_a_line_that_is_no_fingerprint_is_refused_with_its_number() {
    let folder = TestFolder::new("breaking");
    let good = format!("{}  photos/sea.jpg\n", "0f".repeat(32));
    let short = format!("{} sea.jpg", "0f".repeat(32));
    let wrong = format!("{}  sea.jpg", "0g".repeat(32));
    for bad in ["sea.jpg", "0f0f  sea.jpg", &short, &wrong, "\n"] {
        fs::write(folder.list(), format!("{good}{bad}\n")).unwrap();
        let error = read_list(&folder.list()).unwrap_err().to_string();
        let expected = format!("{}, line 2: not a fingerprint and a name", folder.list().display());
        assert_eq!(error, expected, "{bad:?}");
    }
}

#[test]
fn breaking_a_folder_that_is_not_there_is_named() {
    let folder = TestFolder::new("nowhere");
    let nowhere = folder.0.join("nowhere");
    let error = fingerprints_of(&nowhere, &folder.list()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(error.to_string().starts_with(&format!("{}: ", nowhere.display())), "{error}");
}

#[test]
fn breaking_the_list_of_another_folder_is_told_in_one_line() {
    let folder = TestFolder::new("another");
    folder.saved();
    let inside = folder.photos().join("2026");
    let error = check(&inside, &folder.list()).unwrap_err().to_string();
    let expected =
        format!("{} has no file of this list: is it the right folder?", inside.display());
    assert_eq!(error, expected);
}

/// A dying disk: one file cannot be read, and the others are still compared.
#[test]
fn breaking_a_file_that_cannot_be_read_is_said_beside_the_others() {
    let folder = TestFolder::new("unreadable");
    let saved = folder.saved();
    folder.write("2026/sea.jpg", b"another sea");
    let mut found = folder.found();
    found.insert(b"2026/film.mp4".to_vec(), Err("the disk is tired".to_owned()));
    assert_eq!(
        changes_between(&saved, &found),
        ["cannot be read: 2026/film.mp4: the disk is tired", "changed: 2026/sea.jpg"]
    );
    let error = save(&found, &folder.0.join("another list")).unwrap_err();
    assert_eq!(error, "2026/film.mp4: the disk is tired");
}

/// A folder that cannot be opened hides nothing of the others. What it held is not said to be gone: nobody knows.
#[cfg(unix)]
#[test]
fn breaking_a_folder_that_is_closed_is_said_beside_the_others() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("closed");
    fs::create_dir_all(folder.photos().join("closed/inside")).unwrap();
    folder.write("closed/inside/a.txt", b"a");
    let saved = folder.saved();
    folder.write("2026/sea.jpg", b"another sea");
    let closed = folder.photos().join("closed");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let found = folder.found();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    let changes = changes_between(&saved, &found);
    assert_eq!(changes[0], "changed: 2026/sea.jpg");
    assert!(changes[1].starts_with("cannot be read: closed/: "), "{changes:?}");
    assert_eq!(changes.len(), 2, "{changes:?}");
    // A list without it would say nothing of it later: none is made.
    let error = save(&found, &folder.0.join("another-list")).unwrap_err();
    assert!(error.starts_with("closed/: "), "{error}");
}

#[test]
fn neutral_a_list_that_exists_is_not_replaced() {
    let folder = TestFolder::new("neutral");
    folder.saved();
    let before = fs::read(folder.list()).unwrap();
    folder.write("2026/sea.jpg", b"another sea");
    let error = save(&folder.found(), &folder.list()).unwrap_err();
    let expected = "there is a file of this name already: take another name";
    assert_eq!(error, format!("{}: {expected}", folder.list().display()));
    assert!(fs::read(folder.list()).unwrap() == before);
}

/// A folder where nothing should ever come.
#[test]
fn breaking_a_file_in_a_folder_that_was_empty_is_new() {
    let folder = TestFolder::new("empty");
    let uploads = folder.0.join("uploads");
    fs::create_dir(&uploads).unwrap();
    let found = || fingerprints_of(&uploads, &folder.list()).unwrap();
    save(&found(), &folder.list()).unwrap();
    assert_eq!(changes_between(&read_list(&folder.list()).unwrap(), &found()), [""; 0]);
    fs::write(uploads.join("evil.php"), "x").unwrap();
    assert_eq!(changes_between(&read_list(&folder.list()).unwrap(), &found()), ["new: evil.php"]);
}

/// A folder that comes empty today holds something tomorrow, and a pipe takes what a program writes in it.
#[cfg(unix)]
#[test]
fn breaking_an_empty_folder_or_a_pipe_that_comes_is_told() {
    let folder = TestFolder::new("pipe");
    let uploads = folder.photos();
    fs::create_dir(uploads.join("was here")).unwrap();
    let saved = folder.saved();
    assert_eq!(count_of_files(&saved), 3);
    assert_eq!(changes_between(&saved, &folder.found()), [""; 0]);

    fs::create_dir(uploads.join("evil")).unwrap();
    let made = std::process::Command::new("mkfifo").arg(uploads.join("pipe")).status().unwrap();
    assert!(made.success());
    fs::remove_dir(uploads.join("was here")).unwrap();
    let changes = changes_between(&saved, &folder.found());
    assert_eq!(changes, ["gone: was here/", "new empty folder: evil/", "new pipe or device: pipe"]);
}

/// One line for each thing that happens: the folder that a file leaves empty, or that it comes to fill, has none.
#[test]
fn neutral_a_folder_that_fills_or_empties_is_told_by_its_files_alone() {
    let folder = TestFolder::new("fills");
    fs::create_dir(folder.photos().join("2027")).unwrap();
    let saved = folder.saved();
    folder.write("2027/hill.jpg", b"a hill");
    fs::remove_file(folder.photos().join("2026/sea.jpg")).unwrap();
    fs::remove_file(folder.photos().join("2026/film.mp4")).unwrap();
    let expected = ["gone: 2026/film.mp4", "gone: 2026/sea.jpg", "new: 2027/hill.jpg"];
    assert_eq!(changes_between(&saved, &folder.found()), expected);
}

/// The computer went off while the list was written: what it left stops nobody, and is no file of the list.
#[test]
fn neutral_a_list_that_was_cut_is_written_again() {
    let folder = TestFolder::new("cut");
    let list = folder.photos().join("list");
    let left = folder.photos().join(format!("list.{}{BEING_WRITTEN}", "0f".repeat(8)));
    fs::write(&left, "0f".repeat(9_000)).unwrap();
    let found = || fingerprints_of(&folder.photos(), &list).unwrap();
    save(&found(), &list).unwrap();
    assert!(!left.exists());
    assert_eq!(changes_between(&read_list(&list).unwrap(), &found()), [""; 0]);
    // Somebody who hopes that nobody looks at a file of this name.
    fs::write(&left, "x").unwrap();
    let expected = format!("new: list.{}{BEING_WRITTEN}", "0f".repeat(8));
    assert_eq!(changes_between(&read_list(&list).unwrap(), &found()), [expected]);
}

/// The list is kept in the site, and who broke into it leads the next one over a file of yours.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_list_is_not_followed() {
    use std::os::unix::fs::symlink;
    let folder = TestFolder::new("thesis");
    let (thesis, list) = (folder.0.join("thesis"), folder.photos().join("list"));
    fs::write(&thesis, "years of work").unwrap();
    for ending in [".unfinished", BEING_WRITTEN] {
        symlink(&thesis, folder.photos().join(format!("list{ending}"))).unwrap();
    }
    save(&fingerprints_of(&folder.photos(), &list).unwrap(), &list).unwrap();
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(!list.is_symlink());
    // Nor is the list itself, when it is a link.
    fs::remove_file(&list).unwrap();
    symlink(folder.0.join("not there yet"), &list).unwrap();
    save(&folder.found(), &list).unwrap_err();
    assert!(!folder.0.join("not there yet").exists());
}

#[test]
fn neutral_a_list_kept_in_the_folder_is_not_one_of_its_files() {
    let folder = TestFolder::new("inside");
    let list = folder.photos().join("list");
    save(&fingerprints_of(&folder.photos(), &list).unwrap(), &list).unwrap();
    let found = fingerprints_of(&folder.photos(), &list).unwrap();
    assert_eq!(changes_between(&read_list(&list).unwrap(), &found), [""; 0]);
}

/// The disks of macOS wrote `é` as an `e` and its accent for years, and those of the others as one letter.
#[test]
fn neutral_an_accent_written_otherwise_by_another_disk_is_the_same_name() {
    let folder = TestFolder::new("accents");
    let content = |text: &str| Ok(hex_of(text));
    let saved = Fingerprints::from([
        ("\u{e9}t\u{e9}.txt".into(), hex_of("summer")),
        ("no\u{eb}l/".into(), "# empty folder".into()),
        ("sea.jpg".into(), hex_of("the sea")),
    ]);
    let other_disk = "e\u{301}te\u{301}.txt";
    let mut found = Found::from([(other_disk.into(), content("summer"))]);
    assert!(!is_another_folder(&saved, &found));
    found.insert("sea.jpg".into(), content("the sea"));
    found.insert("noe\u{308}l/tree".into(), content("a tree"));
    assert_eq!(changes_between(&saved, &found), ["new: noe\u{308}l/tree"]);

    // Another content is still another content, and a second file of the same look is new.
    found.insert(other_disk.into(), content("winter"));
    found.remove("noe\u{308}l/tree".as_bytes());
    let expected = ["gone: no\u{eb}l/", "changed: \u{e9}t\u{e9}.txt"];
    assert_eq!(changes_between(&saved, &found), expected);
    found.insert("\u{e9}t\u{e9}.txt".into(), content("summer"));
    let expected = ["gone: no\u{eb}l/".to_owned(), format!("new: {other_disk}")];
    assert_eq!(changes_between(&saved, &found), expected);
    assert!(is_another_folder(&saved, &folder.found()));
}

fn hex_of(text: &str) -> String {
    bitcoin2050_primitives::hex::encode(&bitcoin2050_primitives::Sha256::digest(text.as_bytes()))
}

/// Names that a line cannot hold as they are, and the other forms that `sha256sum` writes.
#[test]
fn inverse_the_list_read_back_holds_every_name() {
    let folder = TestFolder::new("inverse");
    let mut found = folder.found();
    let fingerprint = "0f".repeat(32);
    for name in [&b"two\nlines"[..], b"a\\n bar", b"\\", b"end\r", b"\xff no text"] {
        found.insert(name.to_vec(), Ok(fingerprint.clone()));
        found.insert([name, b" pipe"].concat(), Ok("# pipe or device".to_owned()));
        found.insert([name, b" folder/"].concat(), Ok("# empty folder".to_owned()));
    }
    save(&found, &folder.list()).unwrap();
    let saved = read_list(&folder.list()).unwrap();
    assert!(saved.keys().eq(found.keys()));
    assert_eq!(changes_between(&saved, &found), [""; 0]);

    let capitals = "0F".repeat(32);
    fs::write(folder.list(), format!("{capitals} *./sea.jpg\n")).unwrap();
    let expected = Fingerprints::from([(b"sea.jpg".to_vec(), fingerprint)]);
    assert_eq!(read_list(&folder.list()).unwrap(), expected);
}

/// `sha256sum -c` takes a dash alone for the keyboard, and would wait for somebody to type.
#[test]
fn derived_a_file_named_by_a_dash_is_one_for_sha256sum_too() {
    let folder = TestFolder::new("dash");
    for name in ["-", "2026/-", "--"] {
        folder.write(name, b"a photo");
    }
    let found = folder.found();
    save(&found, &folder.list()).unwrap();
    let list = fs::read_to_string(folder.list()).unwrap();
    let hash = hex_of("a photo");
    for line in [format!("{hash}  ./-"), format!("{hash}  2026/-"), format!("{hash}  --")] {
        assert!(list.lines().any(|written| written == line), "{line}");
    }
    assert!(read_list(&folder.list()).unwrap().keys().eq(found.keys()));
}

/// The answers of `sha256sum`, for the empty file and for one read in four pieces.
#[test]
fn derived_the_fingerprints_are_those_of_sha256sum() {
    let folder = TestFolder::new("derived");
    let found = folder.found();
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let film = "58a5e35718631f3dfcecffb6be60725fe4faf2a0fab5588f15bc7692e55235d7";
    assert_eq!(found[&b"empty"[..]], Ok(empty.to_owned()));
    assert_eq!(found[&b"2026/film.mp4"[..]], Ok(film.to_owned()));
}
