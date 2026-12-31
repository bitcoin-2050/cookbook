//! What `files.rs` promises, whatever is in the folder already: included by one program of the page.

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::files::{Readers, read_small, rename_alone, replace, write_new, write_new_folder};

#[path = "../../zstd/shared/one_name.rs"]
mod one_name;

const SECRET: &[u8] = b"a secret";
const TAKEN: &str = "there is a file of this name already: take another name";

/// A folder, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("files-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write_secret(&self) -> Result<(), String> {
        let written = write_new(&self.at("key"), Readers::OwnerOnly, |file| file.write_all(SECRET));
        written.map_err(|error| error.replace(&self.at("key").display().to_string(), "key"))
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_a_file_has_its_name_once_it_is_whole() {
    let folder = Folder::new("whole");
    let path = folder.at("release");
    let written = write_new(&path, Readers::Everybody, |file| {
        file.write_all(b"one half")?;
        assert!(!path.exists());
        file.write_all(b", and the other")
    });
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read(&path).unwrap(), b"one half, and the other");
    assert_eq!(folder.names(), ["release"]);
}

/// Somebody who may write in the folder makes the file before us, and keeps it open.
#[test]
fn breaking_a_file_prepared_by_somebody_shows_them_nothing() {
    let folder = Folder::new("prepared");
    fs::write(folder.at("key.being-written"), "").unwrap();
    let mut theirs = File::open(folder.at("key.being-written")).unwrap();
    folder.write_secret().unwrap();
    fs::write(folder.at("state.being-written"), "").unwrap();
    let mut theirs_again = File::open(folder.at("state.being-written")).unwrap();
    replace(&folder.at("state"), Readers::OwnerOnly, SECRET).unwrap();

    let mut read = Vec::new();
    theirs.read_to_end(&mut read).unwrap();
    theirs_again.read_to_end(&mut read).unwrap();
    assert_eq!(read, b"");
    assert_eq!(fs::read(folder.at("key")).unwrap(), SECRET);
    assert_eq!(fs::read(folder.at("state")).unwrap(), SECRET);
}

#[cfg(unix)]
#[test]
fn breaking_the_rights_of_a_file_prepared_by_somebody_are_not_kept() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("rights");
    for name in ["key", "state"] {
        let prepared = folder.at(&format!("{name}.being-written"));
        fs::write(&prepared, "").unwrap();
        fs::set_permissions(&prepared, fs::Permissions::from_mode(0o666)).unwrap();
    }
    folder.write_secret().unwrap();
    replace(&folder.at("state"), Readers::OwnerOnly, SECRET).unwrap();
    for name in ["key", "state"] {
        let mode = fs::metadata(folder.at(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
}

/// A link leads what we write to another place, or over another file of ours.
#[cfg(unix)]
#[test]
fn breaking_a_link_prepared_by_somebody_is_not_followed() {
    use crate::files::{create_again, open_lock, open_ours};
    use std::os::unix::fs::symlink;
    let folder = Folder::new("link");
    fs::write(folder.at("letter"), "of ours").unwrap();
    for name in ["key.being-written", "state.being-written", "image.new", "lock"] {
        symlink("letter", folder.at(name)).unwrap();
    }
    symlink("not-there", folder.at("new-lock")).unwrap();
    folder.write_secret().unwrap();
    replace(&folder.at("state"), Readers::OwnerOnly, SECRET).unwrap();
    let mut image = create_again(&folder.at("image.new"), Readers::Everybody).unwrap();
    image.write_all(SECRET).unwrap();
    // These two are not made again at each turn: a link in their place is refused, and nothing is made where it leads.
    let refused = "a link is in the place of this file";
    for name in ["lock", "new-lock"] {
        assert_eq!(open_lock(&folder.at(name)).unwrap_err().to_string(), refused);
        let to_read = open_ours(&folder.at(name), fs::OpenOptions::new().read(true).write(true));
        assert_eq!(to_read.unwrap_err().to_string(), refused);
    }
    assert!(!folder.at("not-there").exists());

    assert_eq!(fs::read(folder.at("letter")).unwrap(), b"of ours");
    for name in ["key", "state", "image.new"] {
        assert_eq!(fs::read(folder.at(name)).unwrap(), SECRET, "{name}");
        assert!(!folder.at(name).is_symlink(), "{name}");
    }
}

/// Whoever copies would else accuse the file that is being written.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_cannot_be_read_is_the_one_that_is_told() {
    use crate::files::Source;
    let folder = Folder::new("source");
    let mut content = Source::open(&folder.0).unwrap(); // a folder opens, and nobody reads it
    let copied = write_new(&folder.at("copy"), Readers::Everybody, |target| {
        io::copy(&mut content, target).map(|_| ())
    });
    let why = fs::read(&folder.0).unwrap_err();
    let told = content.failure_or(copied.unwrap_err());
    assert_eq!(told, format!("{}: {why}", folder.0.display()));
    let letter = folder.at("letter");
    fs::write(&letter, "of ours").unwrap();
    let source = Source::open(&letter).unwrap();
    assert_eq!(source.size_bytes(), Ok(7));
    assert_eq!(source.failure_or("the disk is full".to_owned()), "the disk is full");
}

#[test]
fn breaking_two_programs_never_write_one_file() {
    let folder = Folder::new("two");
    let written = write_new(&folder.at("key"), Readers::OwnerOnly, |file| {
        assert_eq!(folder.write_secret(), Err("key: another program writes this file now".into()));
        file.write_all(b"the first")
    });
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read(folder.at("key")).unwrap(), b"the first");
    assert_eq!(folder.names(), ["key"]);
}

/// Another program, that does not look for ours, takes the name while we write.
#[test]
fn breaking_a_file_that_came_meanwhile_is_not_written_over() {
    let folder = Folder::new("meanwhile");
    let path = folder.at("key");
    let written = write_new(&path, Readers::OwnerOnly, |file| {
        fs::write(&path, "of somebody else")?;
        file.write_all(SECRET)
    });
    assert_eq!(written, Err(format!("{}: {TAKEN}", path.display())));
    assert_eq!(fs::read(&path).unwrap(), b"of somebody else");
    assert_eq!(folder.names(), ["key"]);
}

#[test]
fn breaking_where_a_file_has_one_name_one_program_alone_takes_it() {
    one_name::one_alone_takes_the_name(rename_alone);
}

#[test]
fn breaking_a_file_that_could_not_be_written_leaves_nothing() {
    let folder = Folder::new("cannot");
    let path = folder.at("key");
    let written = write_new(&path, Readers::Everybody, |file| {
        file.write_all(b"half")?;
        Err(io::Error::other("the disk is full"))
    });
    assert_eq!(written, Err(format!("{}: the disk is full", path.display())));
    assert_eq!(folder.names(), Vec::<String>::new());
}

/// It was made in its place: after a power cut, half of it was there, and the next try was refused.
#[test]
fn derived_a_folder_has_its_name_once_it_is_whole() {
    let folder = Folder::new("folder");
    let path = folder.at("keys");
    write_new_folder(&path, |unfinished| {
        assert!(!path.exists());
        put_a_key(unfinished)
    })
    .unwrap();
    assert_eq!(fs::read(path.join("key")).unwrap(), SECRET);
    // It may be written with its last sign, as a terminal completes it.
    write_new_folder(&folder.at("others/"), put_a_key).unwrap();
    assert_eq!(folder.names(), ["keys", "others"]);

    let again = write_new_folder(&path, put_a_key).unwrap_err().to_string();
    assert_eq!(again, format!("{}: {TAKEN}", path.display()));
    let failed = write_new_folder(&folder.at("new"), |_| Err("no room left".into()));
    assert_eq!(failed.unwrap_err().to_string(), "no room left");
    assert_eq!(folder.names(), ["keys", "others"]);
}

/// The second one erased what the first one was writing, and the first one gave its name to a folder where a secret was missing, and said that all was done.
#[test]
fn breaking_two_programs_never_write_one_folder() {
    let folder = Folder::new("two-folders");
    let path = folder.at("keys");
    write_new_folder(&path, |unfinished| {
        put_a_key(unfinished)?;
        let second = write_new_folder(&path, put_a_key).unwrap_err().to_string();
        assert_eq!(second, format!("{}: another program writes this file now", path.display()));
        Ok(fs::write(unfinished.join("list"), "of the first")?)
    })
    .unwrap();
    assert_eq!(fs::read(path.join("key")).unwrap(), SECRET);
    assert_eq!(fs::read(path.join("list")).unwrap(), b"of the first");
    assert_eq!(folder.names(), ["keys"]);
}

/// Another program, that does not look for ours, takes the name while we write.
#[test]
fn breaking_a_folder_that_came_meanwhile_is_not_written_over() {
    let folder = Folder::new("folder-meanwhile");
    let path = folder.at("keys");
    let written = write_new_folder(&path, |unfinished| {
        fs::create_dir(&path)?;
        fs::write(path.join("letter"), "of somebody else")?;
        put_a_key(unfinished)
    });
    assert_eq!(written.unwrap_err().to_string(), format!("{}: {TAKEN}", path.display()));
    assert_eq!(fs::read(path.join("letter")).unwrap(), b"of somebody else");
    assert_eq!(fs::read_dir(&path).unwrap().count(), 1);
    assert_eq!(folder.names(), ["keys"]);
}

/// The power went off while a folder was written. The next try takes these secrets away, and a folder of yours that has nearly the same name stays.
#[test]
fn neutral_a_folder_that_a_crash_left_goes_away_and_nothing_else() {
    let folder = Folder::new("folder-crash");
    let left = "keys.0123456789abcdef.being-written";
    let yours = ["keys.0123456789abcdee.being-written.folder", "keys.being-written"];
    fs::write(folder.at(left), "").unwrap();
    for name in [&format!("{left}.folder")[..], yours[0], yours[1]] {
        fs::create_dir(folder.at(name)).unwrap();
        put_a_key(&folder.at(name)).unwrap();
    }
    write_new_folder(&folder.at("keys"), put_a_key).unwrap();
    assert_eq!(folder.names(), ["keys", yours[0], yours[1]]);
}

fn put_a_key(folder: &Path) -> Result<(), Box<dyn Error>> {
    Ok(fs::write(folder.join("key"), SECRET)?)
}

/// The power went off while the file was written, once or twice. The next try needs no help, and only what looks like its own goes away.
#[test]
fn neutral_what_a_crash_left_goes_away_and_nothing_else() {
    let folder = Folder::new("crash");
    let left = ["key.being-written", "key.0123456789abcdef.being-written"];
    let others = [
        "key.0123456789abcdef.being-written.txt",
        "key.notes.being-written",
        "key.sixteen-letters-.being-written",
        "key2.0123456789abcdef.being-written",
        "monkey.0123456789abcdef.being-written",
    ];
    for name in left.iter().chain(&others) {
        fs::write(folder.at(name), "half").unwrap();
    }
    folder.write_secret().unwrap();
    assert_eq!(folder.names(), [&["key"][..], &others].concat());
    assert_eq!(fs::read(folder.at("key")).unwrap(), SECRET);
}

/// The power went off after the file had its name, and before the other one was gone: a second copy of a key stayed for ever, that nobody thinks of when
/// they erase the first. The same command, asked again, takes it away, and the key stays.
#[test]
fn breaking_a_second_name_that_a_crash_left_goes_away() {
    let folder = Folder::new("second-name");
    folder.write_secret().unwrap();
    fs::hard_link(folder.at("key"), folder.at("key.0123456789abcdef.being-written")).unwrap();
    assert_eq!(folder.write_secret(), Err(format!("key: {TAKEN}")));
    assert_eq!(folder.names(), ["key"]);
    assert_eq!(fs::read(folder.at("key")).unwrap(), SECRET);
}

#[test]
fn inverse_what_was_replaced_is_read_back_and_the_old_one_is_gone() {
    let folder = Folder::new("inverse");
    for text in ["a long one, of the first day", "short"] {
        replace(&folder.at("list"), Readers::Everybody, text.as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(folder.at("list")).unwrap(), text);
    }
    assert_eq!(folder.names(), ["list"]);
}

/// One byte more than expected is enough to know that it is something else.
#[test]
fn derived_a_huge_file_in_the_place_of_a_small_one_is_not_read_whole() {
    let folder = Folder::new("huge");
    let huge = File::create(folder.at("signature")).unwrap();
    huge.set_len(100_000_000).unwrap();
    assert_eq!(read_small(&folder.at("signature"), 100).unwrap().len(), 101);
    fs::write(folder.at("small"), SECRET).unwrap();
    assert_eq!(read_small(&folder.at("small"), 100).unwrap(), SECRET);
}
