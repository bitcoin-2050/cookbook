//! The tests of `new_file.rs`, in one recipe of the page.

use std::fs;
use std::io::{ErrorKind, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use super::test_folder::{TestFolder, refusal};
use crate::new_file::{
    NewFile, NewFolder, hold, is_unfinished, named, remove_abandoned, rename_alone,
};

#[path = "one_name.rs"]
mod one_name;

fn new(folder: &TestFolder, content: &[u8]) -> NewFile {
    let mut file = NewFile::create(&folder.join("report")).unwrap();
    file.write_all(content).unwrap();
    file
}

#[test]
fn passing_a_file_has_its_name_once_it_is_whole() {
    let folder = TestFolder::new("new-file-passing");
    let file = new(&folder, b"whole");
    assert!(!folder.join("report").exists());
    file.keep().unwrap();
    assert_eq!(folder.names(), ["report"]);
    assert_eq!(fs::read(folder.join("report")).unwrap(), b"whole");
}

#[test]
fn breaking_a_name_taken_meanwhile_is_not_taken_back() {
    let folder = TestFolder::new("new-file-breaking");
    let (first, second) = (new(&folder, b"first"), new(&folder, b"second"));
    first.keep().unwrap();
    let expected =
        format!("{}: there is something of this name already", folder.join("report").display());
    assert_eq!(refusal(second.keep()), expected);
    assert_eq!(refusal(NewFile::create(&folder.join("report"))), expected);
    assert_eq!(fs::read(folder.join("report")).unwrap(), b"first");
    assert_eq!(folder.names(), ["report"]);
}

#[test]
fn breaking_where_a_file_has_one_name_one_program_alone_takes_it() {
    one_name::one_alone_takes_the_name(rename_alone);
}

/// "No space left on device", and nothing else, for a night that works in three folders. Here, the system refuses a large file.
#[cfg(unix)]
#[test]
fn breaking_a_disk_that_is_full_is_named_once() {
    const FOLDER: &str = "COOKBOOK_FULL_DISK_OF_A_FILE";
    if let Some(folder) = std::env::var_os(FOLDER) {
        // This same test, started again below, under the limit.
        let name = std::path::Path::new(&folder).join("report");
        let error = NewFile::create(&name).unwrap().write_all(&vec![b'x'; 100_000]).unwrap_err();
        let shown = error.to_string();
        assert!(shown.starts_with(&format!("{}: ", name.display())), "{shown}");
        assert_eq!(named(&name, &error).to_string(), shown);
        return;
    }
    let folder = TestFolder::new("new-file-full");
    let this_thread = thread::current();
    let limited = "ulimit -f 1; trap '' XFSZ; exec \"$0\" --exact \"$1\"";
    let mut again = std::process::Command::new("sh");
    again.args(["-c", limited]).arg(std::env::current_exe().unwrap());
    again.arg(this_thread.name().unwrap()).env(FOLDER, folder.as_os_str());
    let output = again.output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && said.contains("1 passed"), "{said}");
    assert!(folder.names().is_empty());
}

#[test]
fn neutral_an_error_in_the_middle_leaves_nothing() {
    let folder = TestFolder::new("new-file-neutral");
    drop(new(&folder, b"half"));
    assert!(folder.names().is_empty());
}

#[test]
fn inverse_what_a_power_cut_left_goes_and_what_is_being_written_stays() {
    let folder = TestFolder::new("new-file-inverse");
    folder.write("report.0123456789abcdef.unfinished", b"half");
    folder.write("report.old", b"mine");
    let running = new(&folder, b"half");
    remove_abandoned(&folder).unwrap();
    assert_eq!(folder.names().len(), 2, "{:?}", folder.names());
    running.replace().unwrap();
    assert_eq!(folder.names(), ["report", "report.old"]);
}

/// Between its birth and its lock, a file looks like one that a power cut left.
#[test]
fn breaking_a_file_just_begun_is_not_taken_for_an_abandoned_one() {
    let folder = TestFolder::new("new-file-begun");
    let is_over = AtomicBool::new(false);
    let is_lost = |_: u32| {
        let _begun = NewFile::create(&folder.join("report")).map_err(|error| error.to_string())?;
        Ok::<bool, String>(folder.names().is_empty())
    };
    let lost: Result<Vec<bool>, String> = thread::scope(|scope| {
        scope.spawn(|| {
            while !is_over.load(Ordering::Relaxed) {
                remove_abandoned(&folder).unwrap();
            }
        });
        let lost = (0..5_000).map(is_lost).collect();
        is_over.store(true, Ordering::Relaxed);
        lost
    });
    assert_eq!(lost.map(|lost| lost.contains(&true)), Ok(false));
}

#[cfg(unix)]
#[test]
fn derived_a_private_file_and_a_copy_keep_their_rights() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("new-file-derived");
    let mode = |name: &str| fs::metadata(folder.join(name)).unwrap().permissions().mode() & 0o777;
    NewFile::create_private(&folder.join("secret")).unwrap().keep().unwrap();
    assert_eq!(mode("secret"), 0o600);

    folder.write("log", b"");
    for rights in [0o600, 0o640, 0o644] {
        let name = format!("log-{rights:o}.zst");
        fs::set_permissions(folder.join("log"), fs::Permissions::from_mode(rights)).unwrap();
        let log = fs::File::open(folder.join("log")).unwrap().metadata().unwrap();
        NewFile::create_like(&folder.join(&name), &log).unwrap().keep().unwrap();
        assert_eq!(mode(&name), rights);
    }
}

/// A letter box: we may put a file in it, and not look at what is there. The file has its name, and this is no failure.
#[cfg(unix)]
#[test]
fn neutral_a_folder_that_hides_what_it_holds_takes_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("new-file-hidden");
    let place = folder.join("box");
    fs::create_dir(&place).unwrap();
    fs::set_permissions(&place, fs::Permissions::from_mode(0o300)).unwrap();
    for content in [b"one".as_slice(), b"two"] {
        let path = place.join("letter");
        let mut file = NewFile::again(&path, &fs::metadata(&*folder).unwrap()).unwrap();
        file.write_all(content).unwrap();
        file.replace().unwrap();
    }
    NewFile::create(&place.join("other")).unwrap().keep().unwrap();
    fs::set_permissions(&place, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(fs::read(place.join("letter")).unwrap(), b"two");
    assert_eq!(fs::read_dir(&place).unwrap().count(), 2);
}

#[test]
fn derived_an_error_names_the_file() {
    let folder = TestFolder::new("new-file-error");
    let path = folder.join("absent/report");
    let error = NewFile::create(&path).unwrap_err();
    assert!(error.to_string().starts_with(&format!("{}: ", path.display())), "{error}");
    let again = named(&path, &std::io::ErrorKind::AlreadyExists.into()).to_string();
    assert_eq!(again, format!("{}: there is something of this name already", path.display()));
}

#[test]
fn breaking_two_programs_do_not_hold_the_same_thing() {
    let folder = TestFolder::new("new-file-hold");
    let lock = folder.join("lock");
    let first = hold(&lock).unwrap();
    let taken = hold(&lock).unwrap_err();
    let expected = format!("{}: another program is at work here", lock.display());
    assert_eq!((taken.kind(), taken.to_string()), (ErrorKind::WouldBlock, expected));
    drop(first);
    hold(&lock).unwrap();
}

#[test]
fn neutral_a_folder_has_its_name_once_it_is_whole() {
    let folder = TestFolder::new("new-file-folder");
    let name = folder.join("photos");
    let half = NewFolder::create(&name).unwrap();
    fs::write(half.path().join("beach"), b"half").unwrap();
    drop(half);
    assert!(folder.names().is_empty());
    let whole = NewFolder::create(&name).unwrap();
    fs::write(whole.path().join("beach"), b"whole").unwrap();
    whole.keep().unwrap();
    assert_eq!(fs::read(name.join("beach")).unwrap(), b"whole");
    let expected = format!("{}: there is something of this name already", name.display());
    assert_eq!(refusal(NewFolder::create(&name)), expected);
}

/// Whoever may write in the folder puts a link under the name of a lock, that everybody knows: the administrator's program made a file of their choice.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_lock_leads_nowhere() {
    use crate::new_file::wait_for;
    use std::os::unix::fs::symlink;
    let folder = TestFolder::new("new-file-link");
    let theirs = folder.write("theirs", b"precious");
    let not_there = folder.join("not-there");
    for (name, target) in [("one.lock", &theirs), ("two.lock", &not_there)] {
        let lock = folder.join(name);
        symlink(target, &lock).unwrap();
        let expected =
            format!("{}: a link, or a folder, is in the place of our file", lock.display());
        let refused = hold(&lock).unwrap_err();
        // Whoever calls says "another program is at work" for the first kind alone.
        assert_eq!((refused.kind(), refused.to_string()), (ErrorKind::Other, expected.clone()));
        assert_eq!(refusal(wait_for(&lock)), expected);
        assert_eq!(refusal(NewFile::in_place_of(&lock)), expected);
    }
    assert!(!not_there.exists());
    assert_eq!(fs::read(theirs).unwrap(), b"precious");
}

/// A pipe that has the name of a file left by a power cut: opened, it waits for ever for somebody to write in it.
#[cfg(unix)]
#[test]
fn breaking_only_our_own_files_are_removed_as_abandoned() {
    let folder = TestFolder::new("new-file-pipe");
    let pipe = folder.join("a.0123456789abcdef.unfinished");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    fs::create_dir(folder.join("b.0123456789abcdef.unfinished")).unwrap();
    folder.write("c.0123456789abcdef.unfinished", b"half");
    remove_abandoned(&folder).unwrap();
    assert_eq!(folder.names(), ["a.0123456789abcdef.unfinished", "b.0123456789abcdef.unfinished"]);
}

/// The folder is that of somebody, who gives their files the names that they like.
#[test]
fn neutral_a_file_of_yours_that_ends_like_ours_stays() {
    let folder = TestFolder::new("new-file-yours");
    let yours = [
        ".unfinished",
        "0123456789abcdef.unfinished",
        "novel.0123456789ABCDEF.unfinished",
        "novel.0123456789abcde.unfinished",
        "novel.0123456789abcdef",
        "novel.0123456789abcdef0.unfinished",
        "novel.chapter-the-tenth.unfinished",
        "novel.unfinished",
    ];
    for name in yours {
        folder.write(name, b"the only copy");
        assert!(!is_unfinished(&folder.join(name)), "{name}");
    }
    remove_abandoned(&folder).unwrap();
    assert_eq!(folder.names(), yours);
}

/// Both sides of one name: what we give it, and how we know it again.
#[test]
fn derived_the_name_that_a_file_has_until_it_is_whole_is_known_again() {
    let folder = TestFolder::new("new-file-names");
    let (running, half) = (new(&folder, b"half"), NewFolder::create(&folder.join("photos")));
    let names = folder.names();
    assert_eq!(names.len(), 2);
    assert!(names.iter().all(|name| is_unfinished(&folder.join(name))), "{names:?}");
    drop((running, half));
}

#[test]
fn inverse_a_file_written_again_has_its_next_content() {
    let folder = TestFolder::new("new-file-again");
    for content in ["first", "second"] {
        let mut file = NewFile::in_place_of(&folder.join("list")).unwrap();
        file.write_all(content.as_bytes()).unwrap();
        file.replace().unwrap();
        assert_eq!(fs::read_to_string(folder.join("list")).unwrap(), content);
    }
    assert_eq!(folder.names(), ["list"]);
}
