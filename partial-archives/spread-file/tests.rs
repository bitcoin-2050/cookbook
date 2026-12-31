use std::cell::RefCell;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::thread;

use super::*;
use key_files::{forget_key, new_key};
use sealed::PairingKey;
use spread::{text_of_list, write_pieces};
use whole_file::{hold, rename_alone};

#[path = "../../zstd/shared/one_name.rs"]
mod one_name;

const PIECE_BYTES: usize = 64 * 1024;

/// A folder of its own for each test, removed at the end, with a file to spread, and the key of the last cut.
struct Disks {
    folder: PathBuf,
    key: RefCell<PairingKey>,
}

impl Disks {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("spread-file-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("film"), film()).unwrap();
        let key = new_key(&folder.join("film.key")).unwrap();
        Self { folder, key: RefCell::new(key) }
    }

    fn path(&self, name: &str) -> String {
        self.folder.join(name).to_str().unwrap().to_owned()
    }

    fn cut(&self, disks: &[&str]) -> Result<usize, String> {
        self.cut_in_copies(disks, USUAL_COPIES)
    }

    fn cut_in_copies(&self, disks: &[&str], copies: usize) -> Result<usize, String> {
        let disks: Vec<String> = disks.iter().map(|disk| self.path(disk)).collect();
        let disks: Vec<&str> = disks.iter().map(String::as_str).collect();
        let key_file = self.folder.join("last.key");
        let count = cut(&self.folder.join("film"), &key_file, &disks, copies);
        let count = count.map_err(|error| error.to_string())?;
        self.key.replace(read_key(&key_file).unwrap());
        forget_key(&key_file).unwrap();
        Ok(count)
    }

    fn key(&self) -> PairingKey {
        self.key.borrow().clone()
    }

    fn open(&self, disks: &[&str]) -> Result<Vec<Share>, String> {
        let disks: Vec<String> = disks.iter().map(|disk| self.path(disk)).collect();
        open_all(&disks.iter().map(String::as_str).collect::<Vec<_>>(), |_| {})
    }

    /// The film made again from these disks, or the words of the refusal.
    fn restored_from(&self, disks: &[&str]) -> Result<Vec<u8>, String> {
        self.restored_with(&self.key(), disks)
    }

    fn restored_with(&self, key: &PairingKey, disks: &[&str]) -> Result<Vec<u8>, String> {
        let restored = self.folder.join("restored");
        let before = fs::read_dir(&self.folder).unwrap().count();
        let outcome = restore(&restored, key, &self.open(disks)?);
        let content = fs::read(&restored);
        fs::remove_file(&restored).ok();
        assert_eq!(fs::read_dir(&self.folder).unwrap().count(), before); // nothing unfinished is left
        outcome.map_err(|error| error.to_string())?;
        Ok(content.unwrap())
    }

    fn copies(&self, disks: &[&str]) -> Vec<usize> {
        open_every_copy(&self.key(), &self.open(disks).unwrap()).unwrap().copies
    }

    /// What is wrong in these disks, for who has the key.
    fn faults(&self, disks: &[&str]) -> Vec<String> {
        open_every_copy(&self.key(), &self.open(disks).unwrap()).unwrap().faults
    }

    /// Changes one byte in the middle of a file.
    fn damage(&self, name: &str) {
        let mut content = fs::read(self.folder.join(name)).unwrap();
        let middle = content.len() / 2;
        content[middle] ^= 1;
        fs::write(self.folder.join(name), content).unwrap();
    }

    /// What somebody does who holds the folder, and wants nobody to see that they changed something.
    fn write_the_list_again(&self, disk: &str, change: impl Fn(&mut Vec<String>)) {
        use bitcoin2050_primitives::{Sha256, hex};
        let path = self.folder.join(disk).join("list");
        let text = fs::read_to_string(&path).unwrap();
        let mut lines: Vec<String> = text.lines().skip(1).map(str::to_owned).collect();
        change(&mut lines);
        let list = lines.join("\n");
        fs::write(path, format!("{}\n{list}", hex::encode(&Sha256::digest(list.as_bytes()))))
            .unwrap();
    }
}

impl Drop for Disks {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Ten pieces and a half that are all different.
fn film() -> Vec<u8> {
    (0..84_000_u64).flat_map(|number| (number * number).to_le_bytes()).collect()
}

#[test]
fn passing_any_folder_may_be_missing() {
    let disks = Disks::new("passing");
    assert_eq!(disks.cut(&["a", "b", "c", "d"]), Ok(11));
    for left in [["b", "c", "d"], ["a", "c", "d"], ["a", "b", "d"], ["a", "b", "c"]] {
        assert!(disks.restored_from(&left).unwrap() == film(), "{left:?}");
    }
}

#[test]
fn passing_an_empty_file_and_one_that_fills_its_pieces_come_back() {
    let disks = Disks::new("sizes");
    for (size, pieces) in [(0, 1), (1, 1), (PIECE_BYTES, 1), (PIECE_BYTES + 1, 2)] {
        fs::write(disks.folder.join("film"), &film()[..size]).unwrap();
        let [a, b] = ["a", "b"].map(|name| format!("{name}{size}"));
        assert_eq!(disks.cut(&[&a, &b]), Ok(pieces));
        assert!(disks.restored_from(&[&b]).unwrap() == film()[..size], "{size}");
    }
}

#[test]
fn breaking_a_piece_that_is_nowhere_is_told_and_no_file_is_made() {
    let disks = Disks::new("breaking");
    let error = disks.cut(&["a"]).unwrap_err();
    assert_eq!(error, "give two folders at least: each piece goes in two of them");
    disks.cut(&["a", "b", "c", "d"]).unwrap();
    // `c` and `d` have the pieces 2, 3, 6, 7 and 10, and those of `a`: 0, 4 and 8.
    let error = disks.restored_from(&["c", "d"]).unwrap_err();
    assert_eq!(error, "piece 1 is in none of these folders");
    let error = disks.restored_from(&["nowhere"]).unwrap_err();
    assert_eq!(error, "none of these folders can be read");

    let its_key = disks.key();
    fs::write(disks.folder.join("film"), b"another film").unwrap();
    disks.cut(&["e", "f"]).unwrap();
    disks.key.replace(its_key);
    let of_another_film = format!("{}: pieces that are lost there: 11 of 11", disks.path("e"));
    assert_eq!(disks.faults(&["a", "b", "c", "d", "e"]), [of_another_film]);
    // The disk is good, and nobody has to look for a damage on it.
    let error = disks.restored_from(&["c", "e"]).unwrap_err();
    let of_another_key = format!("{} was cut under another key", disks.path("e"));
    assert_eq!(error, format!("piece 0 is in none of these folders. {of_another_key}"));
}

/// The cloud drive that holds a folder reads nothing, and who changes a piece is caught, whatever they do to the list.
#[test]
fn breaking_a_stranger_who_holds_a_folder_reads_nothing_and_changes_nothing() {
    let disks = Disks::new("stranger");
    fs::write(disks.folder.join("film"), "a secret, many times. ".repeat(20_000)).unwrap();
    disks.cut(&["a", "b"]).unwrap();
    let held = fs::read(disks.folder.join("a/part-0")).unwrap();
    assert!(!held.windows(8).any(|part| part == b"a secret"));

    let another_key = new_key(&disks.folder.join("another.key")).unwrap();
    let error = disks.restored_with(&another_key, &["a", "b"]).unwrap_err();
    assert_eq!(error, "this is not the key of this file");

    // They change a piece, and its fingerprint in their list: the piece of the other folder is taken.
    let mut changed = held;
    changed[1_000] ^= 1;
    fs::write(disks.folder.join("a/part-0"), &changed).unwrap();
    let first_piece = &changed[..PIECE_BYTES + 21];
    let fingerprint = bitcoin2050_primitives::Sha256::digest(first_piece);
    let fingerprint = bitcoin2050_primitives::hex::encode(&fingerprint);
    disks.write_the_list_again("a", |lines| lines[1].clone_from(&fingerprint));
    assert_eq!(disks.copies(&["a", "b"]), [1, 2, 2, 2, 2, 2, 2]);
    let lost = format!("{}: pieces that are lost there: 1 of 7", disks.path("a"));
    assert_eq!(disks.faults(&["a", "b"]), [lost]);
    let film = fs::read(disks.folder.join("film")).unwrap();
    assert!(disks.restored_from(&["a", "b"]).unwrap() == film);
    assert_eq!(disks.restored_from(&["a"]).unwrap_err(), "this is not the key of this file");
}

/// They take pieces away from the end, and write the list again: the file would be shorter, and look whole.
#[test]
fn breaking_a_file_that_somebody_made_shorter_is_seen() {
    let disks = Disks::new("shorter");
    disks.cut(&["a", "b"]).unwrap();
    for disk in ["a", "b"] {
        // The last piece, half of one, is at the end of the part 0.
        let part = fs::File::options().write(true).open(disks.folder.join(disk).join("part-0"));
        part.unwrap().set_len(5 * (PIECE_BYTES as u64 + 21)).unwrap();
        disks.write_the_list_again(disk, |lines| {
            lines.pop();
        });
    }
    assert_eq!(disks.copies(&["a", "b"]), [vec![2; 10], vec![0]].concat());
    let error = disks.restored_from(&["a", "b"]).unwrap_err();
    assert_eq!(error, "piece 10 is in none of these folders");
}

/// A stranger, or a disk, adds to a folder: behind a whole piece, behind the last one, or in the list.
#[test]
fn breaking_a_byte_that_was_added_or_a_list_written_again_is_seen() {
    let disks = Disks::new("added");
    disks.cut(&["a", "b", "c"]).unwrap();
    assert_eq!(disks.faults(&["a", "b", "c"]), Vec::<String>::new());
    let add_a_byte = |name: &str| {
        let mut content = fs::read(disks.folder.join(name)).unwrap();
        content.push(7);
        fs::write(disks.folder.join(name), content).unwrap();
    };
    add_a_byte("a/part-1"); // the last piece, 10, is in the parts 1 of `a` and `b`
    add_a_byte("b/part-2");
    disks.write_the_list_again("c", |lines| lines[4] = "0".repeat(64));
    let [a, b, c] = ["a", "b", "c"].map(|name| disks.path(name));
    let faults = [
        format!("{a}: pieces that are lost there: 1 of 8"),
        format!("{b}: something was added after its last piece"),
        format!("{c}: its list was changed"),
    ];
    assert_eq!(disks.faults(&["a", "b", "c"]), faults);
    // Without the key, each one sees what happened to their own folder, unless its list was written again.
    let held = disks.open(&["a", "b", "c"]).unwrap();
    let changed: Vec<_> = held.iter().map(Share::kept_and_changed).collect();
    assert_eq!(changed, [Some((8, 1)), Some((7, 0)), Some((7, 1))]);
    assert!(disks.restored_from(&["a", "b", "c"]).unwrap() == film());
}

/// The disk has changed the first piece, and the folder that has the other copy is lost. The key is the right one.
#[test]
fn breaking_a_first_piece_that_is_damaged_does_not_accuse_the_key() {
    let disks = Disks::new("first-piece");
    disks.cut(&["a", "b"]).unwrap();
    let mut part = fs::read(disks.folder.join("a/part-0")).unwrap();
    part[1_000] ^= 1;
    fs::write(disks.folder.join("a/part-0"), part).unwrap();
    let error = disks.restored_from(&["a"]).unwrap_err();
    assert_eq!(error, "piece 0 is in none of these folders");
    assert!(disks.restored_from(&["a", "b"]).unwrap() == film());
}

/// The files of a folder, and what they hold. `None` when the folder is not there.
type State = Option<Vec<(&'static str, &'static [u8])>>;

/// What a cut leaves in a folder, whatever the moment when the computer went off: the unfinished list first, then the parts, and all this goes
/// away in the other order.
fn every_state_of_a_folder() -> Vec<State> {
    let cut = [7; 100].as_slice();
    // The file was longer yesterday, and so was its list.
    let longer_list = [b'0'; 4_000].as_slice();
    let mut states = vec![None, Some(vec![])];
    for list in [b"".as_slice(), longer_list] {
        for parts in
            [vec![], vec![("part-0", b"".as_slice())], vec![("part-0", cut)], vec![("part-1", cut)]]
        {
            states.push(Some([vec![("list.unfinished", list)], parts].concat()));
        }
        states.push(Some(vec![("list.unfinished", list), ("part-0", cut), ("part-1", cut)]));
    }
    states
}

/// The computer went off in the middle of a cut. Whatever it left in the folders and of the key, the same command starts again.
#[test]
fn neutral_a_cut_that_was_stopped_at_any_step_starts_again() {
    let disks = Disks::new("any-step");
    let short = &film()[..=PIECE_BYTES]; // two pieces: each part has one
    fs::write(disks.folder.join("film"), short).unwrap();
    let states = every_state_of_a_folder();
    let last = states.len() - 1;
    // The folders are made one after the other, and go away one after the other.
    let pairs = (0..=last).flat_map(|state| [(state, 0), (state, last), (last, state)]);
    let keys: [Option<&[u8]>; 3] = [None, Some(b""), Some(&[7; 32])];
    for ((first, second), key) in pairs.zip(keys.into_iter().cycle()) {
        let place = disks.folder.join("place");
        fs::create_dir(&place).unwrap();
        for (folder, state) in [("a", first), ("b", second)] {
            let Some(files) = &states[state] else { continue };
            fs::create_dir(place.join(folder)).unwrap();
            for (name, content) in files {
                fs::write(place.join(folder).join(name), content).unwrap();
            }
        }
        if let Some(bytes) = key {
            fs::write(place.join("new.key.unfinished"), bytes).unwrap();
        }
        let [new_key, a, b] =
            ["new.key", "a", "b"].map(|name| disks.path(&format!("place/{name}")));
        let film = disks.folder.join("film");
        let count = cut(&film, Path::new(&new_key), &[&a, &b], USUAL_COPIES);
        assert_eq!(count.map_err(|error| error.to_string()), Ok(2), "{first} {second} {key:?}");
        let its_key = read_key(Path::new(&new_key)).unwrap();
        for folder in ["place/a", "place/b"] {
            assert!(disks.restored_with(&its_key, &[folder]).unwrap() == short, "{first} {second}");
            assert_eq!(names_in(&disks.folder.join(folder)), ["list", "part-0", "part-1"]);
        }
        assert_eq!(names_in(&place), ["a", "b", "new.key", "new.key.lock"]);
        fs::remove_dir_all(&place).unwrap();
    }
}

/// The computer went off once the key had its name. The pieces are not made again: the same command gives the names that are missing.
#[test]
fn neutral_a_cut_that_lacks_its_end_alone_is_ended() {
    let disks = Disks::new("its-end");
    let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
    let again = || cut(Path::new(&film_file), Path::new(&key), &[&a, &b], USUAL_COPIES);
    assert_eq!(again().unwrap(), 11);
    let its_key = read_key(Path::new(&key)).unwrap();
    let first_part = || fs::read(disks.folder.join("a/part-0")).unwrap();
    let before = first_part();
    for without_a_name in [vec![&a, &b], vec![&b], vec![]] {
        for has_the_first_name_of_the_key in [true, false] {
            for folder in &without_a_name {
                let folder = Path::new(folder);
                fs::rename(folder.join("list"), folder.join("list.unfinished")).unwrap();
            }
            if has_the_first_name_of_the_key {
                fs::hard_link(&key, disks.path("new.key.unfinished")).unwrap();
            }
            assert!(disks.restored_with(&its_key, &["b"]).unwrap() == film());
            let told = check(&key, &[&a, &b]).map_err(|error| error.to_string());
            let words = "this cut was stopped just before its end: give the same command again";
            assert_eq!(told, if without_a_name.is_empty() { Ok(()) } else { Err(words.into()) });
            assert_eq!(again().unwrap(), 11);
            assert!(disks.restored_with(&its_key, &["a"]).unwrap() == film());
            assert!(first_part() == before && !disks.folder.join("new.key.unfinished").exists());
            for folder in [&a, &b] {
                assert_eq!(names_in(Path::new(folder)), ["list", "part-0", "part-1"]);
            }
        }
    }
}

/// While it reads the pieces again before it names them, nobody may take them for what a crash left.
#[test]
fn breaking_the_end_of_a_cut_waits_for_a_program_that_is_in_its_folder() {
    let disks = Disks::new("end-held");
    let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
    let again = || {
        let count = cut(Path::new(&film_file), Path::new(&key), &[&a, &b], USUAL_COPIES);
        count.map_err(|error| error.to_string())
    };
    assert_eq!(again(), Ok(11));
    let unfinished = Path::new(&b).join("list.unfinished");
    fs::rename(Path::new(&b).join("list"), &unfinished).unwrap();
    let at_work = fs::File::open(&unfinished).unwrap();
    at_work.lock().unwrap();
    assert_eq!(again(), Err(format!("{b}: another program is writing it")));
    assert!(unfinished.exists());
    at_work.unlock().unwrap();
    assert_eq!(again(), Ok(11));
}

/// The same command says that all is done only when it is true: these folders, under this key, with the file as it is today.
#[test]
fn breaking_a_key_that_is_there_is_never_written_over() {
    let disks = Disks::new("key-there");
    let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
    let cut_with = |key: &str, folders: &[&str]| {
        let count = cut(Path::new(&film_file), Path::new(key), folders, USUAL_COPIES);
        count.map_err(|error| error.to_string())
    };
    assert_eq!(cut_with(&key, &[&a, &b]), Ok(11));
    let kept = fs::read(&key).unwrap();
    let refusal =
        |key: &str| Err(format!("{key}: there is a key already, and it is never written over"));
    let other_key = disks.path("film.key");
    assert_eq!(cut_with(&other_key, &[&a, &b]), refusal(&other_key));
    assert_eq!(cut_with(&key, &[&a, &disks.path("c")]), refusal(&key));
    assert_eq!(cut_with(&key, &[&a]), refusal(&key));
    disks.damage("b/part-0");
    assert_eq!(cut_with(&key, &[&a, &b]), refusal(&key));
    disks.damage("b/part-0"); // as it was
    disks.damage("a/list");
    assert_eq!(cut_with(&key, &[&a, &b]), refusal(&key));
    disks.damage("a/list"); // as it was
    let mut longer = film();
    longer.push(1);
    fs::write(&film_file, longer).unwrap();
    assert_eq!(cut_with(&key, &[&a, &b]), refusal(&key));
    assert_eq!(fs::read(&key).unwrap(), kept);
}

/// Your own files stay, even those that have a name of ours, and so do the folders of a program that is at work.
#[test]
fn breaking_a_folder_that_has_something_of_yours_is_refused() {
    let disks = Disks::new("yours");
    let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
    let cut_there = || {
        let count = cut(Path::new(&film_file), Path::new(&key), &[&a, &b], USUAL_COPIES);
        count.map_err(|error| error.to_string())
    };
    for yours in [vec!["notes.txt"], vec!["part-0"], vec!["list.unfinished", "part-0", "photo.jpg"]]
    {
        fs::create_dir(&b).unwrap();
        for name in &yours {
            fs::write(Path::new(&b).join(name), "mine").unwrap();
        }
        let reported = yours.last().unwrap();
        let words = format!("{b}: {reported} is there already, and nothing is written over");
        assert_eq!(cut_there(), Err(words));
        assert_eq!(names_in(Path::new(&b)), yours);
        assert!(!Path::new(&a).exists() && !Path::new(&key).exists());
        fs::remove_dir_all(&b).unwrap();
    }

    // Under another key, another program is at work in these folders, then has ended.
    let its_pieces = write_pieces(Path::new(&film_file), &disks.key(), &[&a, &b], 2).unwrap();
    assert_eq!(cut_there(), Err(format!("{a}: another program is writing it")));
    drop(its_pieces);
    assert_eq!(disks.cut(&["a", "b"]), Ok(11));
    assert_eq!(
        cut_there(),
        Err(format!("{a}: list is there already, and nothing is written over"))
    );
    assert!(disks.restored_from(&["a"]).unwrap() == film());
}

/// Somebody believes that the first program has stopped, and gives the same command again. The key that the first one is about to name stays its own.
#[test]
fn breaking_a_second_cut_under_the_same_key_is_refused_and_touches_nothing() {
    let disks = Disks::new("same-key");
    let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
    let cut_there = || {
        let count = cut(Path::new(&film_file), Path::new(&key), &[&a, &b], USUAL_COPIES);
        count.map_err(|error| error.to_string())
    };
    let at_work = hold(Path::new(&key)).unwrap();
    let its_key = disks.folder.join("new.key.unfinished");
    fs::write(&its_key, [7; 32]).unwrap();
    assert_eq!(cut_there(), Err(format!("{key}: another program holds it")));
    assert_eq!(fs::read(&its_key).unwrap(), [7; 32]);
    assert!(!Path::new(&a).exists() && !Path::new(&key).exists());
    // It was killed: nothing holds the key any more, and the empty file of the lock stays there.
    drop(at_work);
    assert_eq!(cut_there(), Ok(11));
    assert_eq!(check(&key, &[&a, &b]).map_err(|error| error.to_string()), Ok(()));
}

/// Whatever the moments, each one that says that it is done has left a key that opens the folders.
#[test]
fn derived_of_several_cuts_at_once_the_key_that_stays_opens_the_folders() {
    let disks = Disks::new("at-once");
    for round in 0..10 {
        let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
        let [key, a, b] = [key, a, b].map(|name| format!("{name}-{round}"));
        let cut_there = || {
            cut(Path::new(&film_file), Path::new(&key), &[&a, &b], USUAL_COPIES)
                .map_err(|error| error.to_string())
        };
        let counts: Vec<_> = thread::scope(|scope| {
            let programs: Vec<_> = (0..3).map(|_| scope.spawn(cut_there)).collect();
            programs.into_iter().map(|program| program.join().unwrap()).collect()
        });
        let refusal = Err(format!("{key}: another program holds it"));
        assert!(counts.iter().all(|count| *count == Ok(11) || *count == refusal), "{counts:?}");
        assert!(counts.contains(&Ok(11)));
        let its_key = read_key(Path::new(&key)).unwrap();
        for folder in [a, b] {
            let folder = folder.rsplit('/').next().unwrap();
            assert!(disks.restored_with(&its_key, &[folder]).unwrap() == film());
        }
    }
}

/// The disk said that all was written, and gives back something else. Nothing of this cut is left, and nobody is told that it is done.
#[test]
fn breaking_a_disk_that_does_not_keep_what_is_written_is_found_out_at_once() {
    let disks = Disks::new("bad-disk");
    let [film_file, a, b] = ["film", "a", "b"].map(|name| disks.path(name));
    let write = || write_pieces(Path::new(&film_file), &disks.key(), &[&a, &b], 2).unwrap();
    let read_again = |pieces: spread::Pieces, key: &PairingKey| {
        pieces.read_again_with(key).err().map(|error| error.to_string())
    };
    let pieces = write();
    disks.damage("b/part-1");
    let lost = "pieces that are lost there: 1 of 11: this disk does not keep what is written";
    assert_eq!(read_again(pieces, &disks.key()), Some(format!("{b}: {lost}")));
    assert!(!Path::new(&a).exists() && !Path::new(&b).exists());

    let another_key = new_key(&disks.folder.join("another.key")).unwrap();
    let all_lost = lost.replace("1 of", "11 of");
    assert_eq!(read_again(write(), &another_key), Some(format!("{a}: {all_lost}")));
    assert_eq!(read_again(write(), &disks.key()), None);
}

#[test]
fn breaking_a_folder_given_twice_is_refused_before_any_is_made() {
    let disks = Disks::new("twice");
    let [d, same, inside] = ["d", "./d", "d/inside"].map(|name| disks.path(name));
    let refusal =
        |folder: &str| format!("{folder}: this is the place of another one of these folders");
    let cut_in = |folders: &[&str]| {
        let key = disks.folder.join("new.key");
        cut(&disks.folder.join("film"), &key, folders, USUAL_COPIES).unwrap_err().to_string()
    };
    assert_eq!(cut_in(&[&d, &d]), refusal(&d));
    assert_eq!(cut_in(&[&d, &same]), refusal(&same));
    fs::create_dir(&d).unwrap();
    assert_eq!(cut_in(&[&d, &inside]), refusal(&inside));
    assert_eq!(cut_in(&[&inside, &d]), refusal(&d));
    assert!(names_in(Path::new(&d)).is_empty());
}

/// Every month, the only alarm is the code at the end.
#[test]
fn breaking_a_check_ends_with_an_error_when_a_disk_or_a_copy_is_lost() {
    let disks = Disks::new("check");
    let [film_file, key, a, b, c, copy] =
        ["film", "new.key", "a", "b", "c", "copy"].map(|name| disks.path(name));
    cut(Path::new(&film_file), Path::new(&key), &[&a, &b, &c], USUAL_COPIES).unwrap();
    let checked = |folders: &[&str]| check(&key, folders).map_err(|error| error.to_string());
    let make_it_again = Err("a folder is bad, or away: make it again elsewhere, with spread-file \
                             replace, while the others have every piece"
        .to_owned());
    assert_eq!(checked(&[&a, &b, &c]), Ok(()));
    assert_eq!(checked(&[&a, &b]), make_it_again);
    copy_files(Path::new(&c), Path::new(&copy));
    disks.damage("c/part-2");
    assert_eq!(checked(&[&a, &b, &c]), make_it_again);
    // Each piece has its two copies still, and a disk is bad, or gone, all the same.
    assert_eq!(checked(&[&a, &b, &c, &copy]), make_it_again);
    fs::remove_dir_all(&c).unwrap();
    assert_eq!(checked(&[&a, &b, &c, &copy]), make_it_again);
    assert_eq!(checked(&[&a, &b, &copy]), Ok(()));
    let lost = Err("some pieces are in none of these folders".to_owned());
    assert_eq!(checked(&[&a, &c]), lost);
    // Every piece is good, and the list of one folder is not: this disk has begun to fail.
    disks.damage("b/list");
    assert_eq!(checked(&[&a, &b, &copy]), make_it_again);
}

/// All the pieces are as they were written, and nothing opens them: the key on the disk is another one, was changed, or is gone.
#[test]
fn breaking_a_check_never_says_that_all_is_well_without_the_right_key() {
    let disks = Disks::new("check-key");
    let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
    cut(Path::new(&film_file), Path::new(&key), &[&a, &b], USUAL_COPIES).unwrap();
    let checked = |key: &str| check(key, &[&a, &b]).map_err(|error| error.to_string());
    assert_eq!(checked(&key), Ok(()));
    assert_eq!(
        checked(&disks.path("film.key")),
        Err("this is not the key of this file".to_owned())
    );
    let changed = format!("{key}: this key was changed on the disk: take the copy that you saved");
    disks.damage("new.key");
    assert_eq!(checked(&key), Err(changed));
    fs::remove_file(&key).unwrap();
    assert!(checked(&key).unwrap_err().starts_with(&format!("{key}: ")));
    // For who keeps the folders and has no key, they are as on the first day.
    assert_eq!(look(&[&a, &b]).map_err(|error| error.to_string()), Ok(()));
    disks.damage("a/part-0");
    let words = "tell the one who has the key".to_owned();
    assert_eq!(look(&[&a, &b]).map_err(|error| error.to_string()), Err(words));
}

#[test]
fn derived_two_folders_on_one_disk_are_named_whatever_is_missing() {
    let disks = Disks::new("one-disk");
    disks.cut(&["a", "b"]).unwrap();
    let [a, b, gone] = ["a", "b", "gone"].map(|name| disks.path(name));
    assert_eq!(on_one_disk(&[&gone, &a, &b]), Some((a.clone(), b)));
    assert_eq!(on_one_disk(&[&a, &gone]), None);
}

/// 60 GB were on their way when the computer went off: they do not stay on the disk.
#[test]
fn neutral_a_restore_that_was_stopped_starts_again() {
    let disks = Disks::new("restore-stopped");
    disks.cut(&["a", "b"]).unwrap();
    let again = disks.folder.join("again");
    let left = disks.folder.join("again.0123456789abcdef.unfinished");
    fs::write(&left, vec![7; 2 * film().len()]).unwrap();
    let shares = disks.open(&["a"]).unwrap();
    let at_work = fs::File::open(&left).unwrap();
    at_work.lock().unwrap();
    let error = restore(&again, &disks.key(), &shares).unwrap_err().to_string();
    assert_eq!(error, format!("{}: another program is writing it", again.display()));
    at_work.unlock().unwrap();
    assert_eq!(restore(&again, &disks.key(), &shares).unwrap(), 11);
    assert!(fs::read(&again).unwrap() == film() && !left.exists());
    // Stopped just after the file took its name: its first name goes, and the file stays.
    fs::hard_link(&again, &left).unwrap();
    let error = restore(&again, &disks.key(), &shares).unwrap_err().to_string();
    assert_eq!(error, format!("{}: there is a file already", again.display()));
    assert!(fs::read(&again).unwrap() == film() && !left.exists());
}

fn names_in(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap();
    let mut names: Vec<String> =
        names.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn copy_files(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for file in fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), to.join(file.file_name())).unwrap();
    }
}

/// The key of a cut goes on a USB stick.
#[test]
fn breaking_where_a_file_has_one_name_one_program_alone_takes_it() {
    one_name::one_alone_takes_the_name(rename_alone);
}

#[test]
fn neutral_nothing_that_exists_is_written_over() {
    let disks = Disks::new("neutral");
    disks.cut(&["a", "b"]).unwrap();
    let before = fs::read(disks.folder.join("a/part-0")).unwrap();
    // The second folder is there: the first one, that was just made, goes away.
    let error = disks.cut(&["new", "a"]).unwrap_err();
    assert!(error.starts_with(&format!("{}: ", disks.path("a"))), "{error}");
    assert!(!disks.folder.join("new").exists());
    assert!(fs::read(disks.folder.join("a/part-0")).unwrap() == before);

    let notes = disks.folder.join("film.unfinished");
    fs::write(&notes, "my notes").unwrap();
    let film = disks.folder.join("film");
    let shares = disks.open(&["a"]).unwrap();
    let error = restore(&film, &disks.key(), &shares).unwrap_err().to_string();
    assert_eq!(error, format!("{}: there is a file already", film.display()));
    fs::remove_file(&film).unwrap();
    restore(&film, &disks.key(), &shares).unwrap();
    assert_eq!(fs::read_to_string(notes).unwrap(), "my notes");
}

#[test]
fn inverse_a_damaged_piece_is_taken_from_the_other_folder() {
    let disks = Disks::new("inverse");
    disks.cut(&["a", "b", "c"]).unwrap();
    disks.damage("a/part-1");
    assert!(disks.restored_from(&["a", "b", "c"]).unwrap() == film());
    disks.damage("b/part-2");
    fs::remove_dir_all(disks.folder.join("c")).unwrap();
    // Without `c`: the part 0 is in `a` alone, the part 2 in `b` alone, and one piece of it is damaged.
    let copies = disks.copies(&["a", "b"]);
    let summary = "11 pieces: in 2 folders 3, in 1 folder 7, in no folder 1";
    assert_eq!(summary_of(&copies), summary);
    let error = disks.restored_from(&["a", "b", "c"]).unwrap_err();
    assert_eq!(error, "piece 5 is in none of these folders");
}

/// Each piece proves itself with its seal, and the names of the files say which parts a folder has: the list is no reason to throw away 40 GB.
#[test]
fn inverse_a_damaged_list_costs_no_piece() {
    let disks = Disks::new("list");
    disks.cut(&["a", "b", "c"]).unwrap();
    disks.damage("a/list");
    let mut part = fs::read(disks.folder.join("b/part-1")).unwrap();
    part[100] ^= 1; // the piece 1, that `a` has too
    fs::write(disks.folder.join("b/part-1"), part).unwrap();
    assert!(disks.restored_from(&["a", "b", "c"]).unwrap() == film());
    let copies = disks.copies(&["a", "b", "c"]);
    assert_eq!(summary_of(&copies), "11 pieces: in 2 folders 10, in 1 folder 1");

    // Every list, cut, gone or damaged where it says the parts.
    fs::write(disks.folder.join("a/list"), "").unwrap();
    fs::remove_file(disks.folder.join("b/list")).unwrap();
    let list = fs::read_to_string(disks.folder.join("c/list")).unwrap();
    fs::write(disks.folder.join("c/list"), list.replacen("3:", "7:", 1)).unwrap();
    assert!(disks.restored_from(&["a", "b", "c"]).unwrap() == film());
    assert!(disks.restored_from(&["a", "c"]).unwrap() == film());
    assert_eq!(disks.copies(&["a", "b", "c"]), copies);
    // Nobody knows any more how many folders there were.
    let new = disks.folder.join("new");
    let error = replace(&new, &disks.key(), &disks.open(&["a", "c"]).unwrap()).unwrap_err();
    let words = "the list of each of these folders is damaged: restore the file";
    assert_eq!(error.to_string(), words);
}

/// A file so small that a part has one piece, or none.
#[test]
fn inverse_a_damaged_list_costs_no_piece_of_a_small_file() {
    let disks = Disks::new("small-list");
    for (size, folders) in [(1, ["a", "b", "c"]), (3 * PIECE_BYTES + 1, ["d", "e", "f"])] {
        fs::write(disks.folder.join("film"), &film()[..size]).unwrap();
        disks.cut(&folders).unwrap();
        for folder in folders {
            fs::remove_file(disks.folder.join(folder).join("list")).unwrap();
        }
        assert!(disks.restored_from(&folders).unwrap() == film()[..size], "{size}");
    }
}

/// The USB disk is dead, and the two other places are far away: a new folder takes its place, and nothing else moves.
#[test]
fn passing_a_folder_that_is_lost_is_made_again_from_the_others() {
    let disks = Disks::new("again");
    for count in 2..6 {
        let names: Vec<String> = (0..count).map(|place| format!("{count}-{place}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        disks.cut(&names).unwrap();
        for lost in 0..count {
            let left: Vec<&str> =
                (0..count).filter(|place| *place != lost).map(|place| names[place]).collect();
            let new = format!("{count}-{lost}-again");
            let shares = disks.open(&left).unwrap();
            let made = replace(&disks.folder.join(&new), &disks.key(), &shares).unwrap();
            assert_eq!(made, 11);
            let files = names_in(&disks.folder.join(names[lost]));
            assert_eq!(names_in(&disks.folder.join(&new)), files);
            for file in files {
                let read = |folder: &str| fs::read(disks.folder.join(folder).join(&file)).unwrap();
                assert!(read(&new) == read(names[lost]), "{count} {lost} {file}");
            }
            let with_the_new_one = [left, vec![&new]].concat();
            assert_eq!(disks.copies(&with_the_new_one), [2; 11]);
            assert!(disks.restored_from(&with_the_new_one[1..]).unwrap() == film());
        }
    }
}

#[test]
fn breaking_a_folder_is_not_made_again_out_of_what_is_not_good() {
    let disks = Disks::new("not-again");
    disks.cut(&["a", "b", "c"]).unwrap();
    let new = disks.folder.join("new");
    let refusal = |key: &PairingKey, folders: &[&str]| {
        let shares = disks.open(folders).unwrap();
        replace(&new, key, &shares).unwrap_err().to_string()
    };
    let words = "none of these folders is missing: leave out the one to make again";
    assert_eq!(refusal(&disks.key(), &["a", "b", "c"]), words);
    let another_key = new_key(&disks.folder.join("another.key")).unwrap();
    assert_eq!(refusal(&another_key, &["a", "b"]), "this is not the key of this file");
    disks.damage("b/part-2");
    assert_eq!(refusal(&disks.key(), &["a", "b"]), "piece 5 is in none of these folders");
    assert!(!new.exists());
    // Nothing of yours is written over.
    fs::create_dir(&new).unwrap();
    fs::write(new.join("notes.txt"), "mine").unwrap();
    let words =
        format!("{}: notes.txt is there already, and nothing is written over", new.display());
    assert_eq!(refusal(&disks.key(), &["a", "c"]), words);
    assert_eq!(names_in(&new), ["notes.txt"]);
}

/// The computer goes off once the new folder has its list, and before anybody is told: the same command ends well, and says the same.
#[test]
fn passing_a_replacement_that_nobody_was_told_of_is_found_made() {
    let disks = Disks::new("made-before");
    disks.cut(&["a", "b", "c"]).unwrap();
    let new = disks.folder.join("new");
    let made = |folders: &[&str]| {
        let shares = disks.open(folders).unwrap();
        replace(&new, &disks.key(), &shares).map_err(|error| error.to_string())
    };
    assert_eq!(made(&["b", "c"]), Ok(11));
    let written = fs::metadata(new.join("part-0")).unwrap().modified().unwrap();
    assert_eq!(made(&["b", "c"]), Ok(11));
    assert_eq!(fs::metadata(new.join("part-0")).unwrap().modified().unwrap(), written);

    // It lacks another part than this one, or does not have all of its own any more: it is not touched, and nobody is told that it is good.
    let refusal = format!("{}: list is there already, and nothing is written over", new.display());
    assert_eq!(made(&["a", "c"]), Err(refusal.clone()));
    disks.damage("new/part-0");
    assert_eq!(made(&["b", "c"]), Err(refusal));
}

/// A folder of a cloud drive, where somebody else can write. The names that we use before the end are known: a link there leads to a file of yours.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_our_files_is_never_followed() {
    use std::os::unix::fs::symlink;
    let disks = Disks::new("trap");
    let [film_file, key, a, b] = ["film", "new.key", "a", "b"].map(|name| disks.path(name));
    let mine = disks.folder.join("my-letter.txt");
    fs::write(&mine, "dear Ada").unwrap();
    let is_untouched = || fs::read_to_string(&mine).unwrap() == "dear Ada";
    let cut_there = || {
        let count = cut(Path::new(&film_file), Path::new(&key), &[&a, &b], USUAL_COPIES);
        count.map_err(|error| error.to_string())
    };
    fs::create_dir(&b).unwrap();
    symlink(&mine, Path::new(&b).join("list.unfinished")).unwrap();
    let words = format!("{b}: list.unfinished is there already, and nothing is written over");
    assert_eq!(cut_there(), Err(words));
    assert!(is_untouched() && !Path::new(&a).exists());
    fs::remove_dir_all(&b).unwrap();

    let first_name = disks.folder.join("new.key.unfinished");
    symlink(&mine, &first_name).unwrap();
    let words = format!("{}: this is a link, and no key of ours: remove it", first_name.display());
    assert_eq!(cut_there(), Err(words));
    assert!(is_untouched());
    fs::remove_file(&first_name).unwrap();
    assert_eq!(cut_there(), Ok(11));

    // The name that a restore had before it took one that nobody knows.
    symlink(&mine, disks.folder.join("restored.being-restored")).unwrap();
    let its_key = read_key(Path::new(&key)).unwrap();
    assert!(disks.restored_with(&its_key, &["a"]).unwrap() == film());
    assert!(is_untouched());
}

#[test]
fn derived_each_piece_is_in_two_folders_whatever_their_number() {
    let disks = Disks::new("derived");
    for count in 2..8 {
        let names: Vec<String> = (0..count).map(|disk| format!("{count}-{disk}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        disks.cut(&names).unwrap();
        assert_eq!(disks.copies(&names), [2; 11], "{count}");
    }
}

/// The same folder given twice protects from nothing, and a third copy does not make the others disappear from the count.
#[test]
fn derived_a_folder_counts_once_and_every_piece_is_counted() {
    let disks = Disks::new("counted");
    disks.cut(&["a", "b", "c"]).unwrap();
    let twice = disks.copies(&["a", "a/../a"]);
    assert_eq!(summary_of(&twice), "11 pieces: in 1 folder 8, in no folder 3");
    copy_files(&disks.folder.join("a"), &disks.folder.join("copy"));
    let copies = disks.copies(&["a", "b", "c", "copy"]);
    assert_eq!(summary_of(&copies), "11 pieces: in 3 folders 8, in 2 folders 3");
}

/// One of the two files of a folder is gone: the other one still counts, and the message says how much is lost.
#[test]
fn neutral_a_part_that_is_gone_hides_no_other_piece() {
    let disks = Disks::new("part-gone");
    disks.cut(&["a", "b", "c"]).unwrap();
    fs::remove_file(disks.folder.join("a/part-1")).unwrap();
    let lost = format!("{}: pieces that are lost there: 4 of 8", disks.path("a"));
    assert_eq!(disks.faults(&["a", "b", "c"]), [lost]);
    let copies = disks.copies(&["a", "b", "c"]);
    assert_eq!(summary_of(&copies), "11 pieces: in 2 folders 7, in 1 folder 4");
}

/// One folder out of six is left, and it has nothing of the end: its list knows how long the file was.
#[test]
fn derived_the_pieces_that_nobody_has_are_counted_to_the_last_one() {
    let disks = Disks::new("to-the-end");
    disks.cut(&["a", "b", "c", "d", "e", "f"]).unwrap();
    let copies = disks.copies(&["a"]);
    assert_eq!(summary_of(&copies), "11 pieces: in 1 folder 4, in no folder 7");
}

/// Six posts, and a fire in two of them: three copies of each piece.
#[test]
fn passing_with_three_copies_any_two_folders_may_be_lost() {
    let disks = Disks::new("three-copies");
    let posts = ["a", "b", "c", "d", "e"];
    assert_eq!(disks.cut_in_copies(&posts, 3), Ok(11));
    assert_eq!(disks.copies(&posts), [3; 11]);
    for (first, lost) in posts.iter().enumerate() {
        for other in &posts[first + 1..] {
            let left: Vec<&str> =
                posts.iter().copied().filter(|post| ![lost, other].contains(&post)).collect();
            assert!(disks.restored_from(&left).unwrap() == film(), "{lost} {other}");
            // Both are made again, one after the other.
            let [new, newer] = ["1", "2"].map(|number| format!("{lost}{other}{number}"));
            let make = |new: &str, from: &[&str]| {
                let shares = disks.open(from).unwrap();
                replace(&disks.folder.join(new), &disks.key(), &shares).unwrap()
            };
            assert_eq!(make(&new, &left), 11);
            let with_one = [left, vec![&new]].concat();
            assert_eq!(make(&newer, &with_one), 11);
            let with_both = [with_one, vec![&newer]].concat();
            assert_eq!(disks.copies(&with_both), [3; 11]);
        }
    }
}

#[test]
fn breaking_a_number_of_copies_that_protects_from_nothing_is_refused() {
    let disks = Disks::new("copies");
    let error = |copies: usize| disks.cut_in_copies(&["a", "b", "c"], copies).unwrap_err();
    let too_few = "two copies of each piece at least: with one, a dead disk takes the file";
    assert_eq!([error(0), error(1)], [too_few, too_few]);
    assert_eq!(error(4), "4 copies need 4 folders, and there are 3");
    assert_eq!(names_in(&disks.folder), ["film", "film.key", "last.key.lock"]);
    assert!(!are_names(&["a", "b", "--copies"]) && are_names(&["a", "-b", "c--copies"]));
}

/// Who holds a folder makes its files a thousand times longer. The new part holds nothing, and takes no room on their disk: we read it for hours.
#[cfg(unix)]
#[test]
fn breaking_a_part_made_endless_does_not_keep_us_for_ever() {
    let disks = Disks::new("endless");
    disks.cut(&["a", "b", "c", "d"]).unwrap();
    for part in ["a/part-0", "a/part-1"] {
        let part = fs::File::options().write(true).open(disks.folder.join(part)).unwrap();
        part.set_len(4_000_000_000_000).unwrap();
    }
    let all = ["a", "b", "c", "d"];
    let added = format!("{}: something was added after its last piece", disks.path("a"));
    assert_eq!(disks.faults(&all), [added]);
    assert!(disks.restored_from(&["a", "c"]).unwrap() == film());
    // No list says how many pieces there are.
    for disk in all {
        fs::write(disks.folder.join(disk).join("list"), "damaged").unwrap();
    }
    assert_eq!(disks.copies(&all), [2; 11]);
}

/// The list too, and all of it was taken in memory.
#[test]
fn breaking_a_list_made_endless_is_not_read_to_its_end() {
    let list = b"4:0,1\n0123456789abcdef";
    assert_eq!(text_of_list(&list[..]).unwrap().as_bytes(), list);
    let zeros_bytes = 100 * PIECE_BYTES as u64;
    let mut zeros = io::repeat(0).take(zeros_bytes);
    assert_eq!(text_of_list(list.chain(&mut zeros)), None);
    assert!(zeros.limit() > zeros_bytes / 2, "{} bytes left", zeros.limit());
}

/// A pipe under the name of a part, or of the list: whoever opens one waits until somebody writes in it.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_in_the_place_of_a_file_is_not_opened() {
    let disks = Disks::new("pipe");
    disks.cut(&["a", "b", "c"]).unwrap();
    for name in ["a/part-1", "b/list"] {
        let path = disks.folder.join(name);
        fs::remove_file(&path).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
    }
    let all = ["a", "b", "c"];
    assert_eq!(
        disks.faults(&all),
        [format!("{}: pieces that are lost there: 4 of 8", disks.path("a"))]
    );
    let shares = disks.open(&all).unwrap();
    assert_eq!(shares[0].kept_and_changed(), Some((8, 4)));
    assert_eq!(shares[1].kept_and_changed(), None);
    assert!(disks.restored_from(&["a", "b"]).unwrap() == film());
}

/// Who holds `a` writes in its list that the file was cut in eight, and not in four. The folder that was made again had half of the pieces, and was said
/// to be good.
#[test]
fn breaking_a_list_that_says_another_cut_makes_no_folder() {
    let disks = Disks::new("another-cut");
    disks.cut(&["a", "b", "c", "d"]).unwrap();
    disks.write_the_list_again("a", |lines| "8:0,1".clone_into(&mut lines[0]));
    let new = disks.folder.join("new");
    let make = |from: &[&str]| {
        let made = replace(&new, &disks.key(), &disks.open(from).unwrap());
        made.map_err(|error| error.to_string())
    };
    let [a, b, d] = ["a", "b", "d"].map(|name| disks.path(name));
    let words = format!(
        "these folders do not say the same of how the file was cut: {a} says 8:0,1, {b} says 4:1,2, {d} says 4:0,3"
    );
    let advice = "Leave out the one that was changed, or restore the file";
    assert_eq!(make(&["a", "b", "d"]), Err(format!("{words}. {advice}")));
    assert!(!new.exists());
    assert_eq!(lists_that_differ(&disks.open(&["a", "b", "d"]).unwrap()), Some(words));
    // The other lists are damaged, and their folders still say in how many parts the file was cut.
    fs::write(disks.folder.join("b/list"), "damaged").unwrap();
    fs::write(disks.folder.join("d/list"), "damaged").unwrap();
    assert!(make(&["a", "b", "d"]).unwrap_err().ends_with(advice));
    assert!(!new.exists());
}

/// The lists agree on the cut, and one of them says that it has the parts of the folder that is lost.
#[test]
fn breaking_a_folder_made_again_is_not_enough_when_another_one_lies() {
    let disks = Disks::new("another-lies");
    disks.cut(&["a", "b", "c", "d"]).unwrap();
    let new = disks.path("new");
    let make = |from: &[&str]| {
        let made = replace(Path::new(&new), &disks.key(), &disks.open(from).unwrap());
        made.map_err(|error| error.to_string())
    };
    let words = |thin: usize| {
        format!(
            "{new}: made again, and {thin} of 11 pieces still have fewer copies than at first: another folder is bad, or away, and spread-file check says which"
        )
    };
    disks.write_the_list_again("a", |lines| "4:2,3".clone_into(&mut lines[0]));
    // The parts 2 and 3 have one copy each, in `b` and in `d`: the pieces 2, 6, 10, 3 and 7.
    assert_eq!(make(&["a", "b", "d"]), Err(words(5)));
    assert_eq!(disks.copies(&["a", "b", "d", "new"]), [2, 2, 1, 1, 2, 2, 1, 1, 2, 2, 1]);
    fs::remove_dir_all(&new).unwrap();
    // The truth again: `c` is made, and all is well.
    disks.write_the_list_again("a", |lines| "4:0,1".clone_into(&mut lines[0]));
    assert_eq!(make(&["a", "b", "d"]), Ok(11));
}

/// Two places burnt out of five: the first one that is made again is good, and somebody must be told that one more is missing.
#[test]
fn neutral_two_folders_are_made_again_one_after_the_other() {
    let disks = Disks::new("one-more");
    disks.cut_in_copies(&["a", "b", "c", "d", "e"], 3).unwrap();
    let shares = disks.open(&["a", "d", "e"]).unwrap();
    assert_eq!(still_away(&shares), 1);
    assert_eq!(replace(&disks.folder.join("f"), &disks.key(), &shares).unwrap(), 11);
    let shares = disks.open(&["a", "d", "e", "f"]).unwrap();
    assert_eq!(still_away(&shares), 0);
    assert_eq!(replace(&disks.folder.join("g"), &disks.key(), &shares).unwrap(), 11);
    assert_eq!(disks.copies(&["a", "d", "e", "f", "g"]), [3; 11]);
}
