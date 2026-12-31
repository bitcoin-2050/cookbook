use std::fs;
use std::sync::Mutex;
use std::thread;

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

#[cfg(unix)]
use super::test_folder::see_each_file_that_is_closed;
use super::test_folder::{
    TestFolder, leave_a_start_that_was_killed, lose_the_last_steps, see_each_damage,
};
use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

const PARTS: &str = "A-1,1999,Oil filter\nA-12,100,Joint, 12 mm\nB-1,0,jack\n\u{e9}-1,5,Belt\n";

fn loaded(folder: &TestFolder, lines: &str) -> Result<usize, String> {
    load(lines.as_bytes(), &folder.0, SmallerList::Refused).map_err(|error| error.to_string())
}

fn exported(folder: &TestFolder) -> String {
    let mut lines = Vec::new();
    let catalogue = Catalogue::open(&folder.0).unwrap();
    catalogue.each(|part| lines.push(line_of(&part) + "\n")).unwrap();
    lines.concat()
}

fn names_in(folder: &TestFolder) -> Vec<String> {
    let entries = fs::read_dir(&folder.0).unwrap();
    let mut names: Vec<String> =
        entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.retain(|name| name != "LOCK"); // it says that a load is at work, and stays
    names.sort();
    names
}

#[test]
fn passing_each_part_is_found_by_its_reference() {
    let folder = TestFolder::new("passing");
    assert_eq!(loaded(&folder, PARTS), Ok(4));
    let catalogue = Catalogue::open(&folder.0).unwrap();
    for line in PARTS.lines() {
        let reference = line.split(',').next().unwrap();
        assert_eq!(line_of(&catalogue.find(reference).unwrap().unwrap()), line);
    }
    for absent in ["A-2", "", "A", "a reference much longer than any other one"] {
        assert_eq!(catalogue.find(absent).unwrap(), None, "{absent}");
    }
}

#[test]
fn breaking_a_wrong_line_is_named_and_changes_nothing() {
    let folder = TestFolder::new("breaking");
    loaded(&folder, PARTS).unwrap();
    let wrong = [
        ("A-1,5,a\nA-1,5,a\n", "line 2: A-1 is there twice"),
        ("B-1,5,a\nA-1,5,a\n", "line 2: sort the file first, with LC_ALL=C sort -t, -k1,1"),
        ("A-1,5\n", "line 1: not like `A-1207,1999,Oil filter`"),
        ("reference,cents,name\n", "line 1: the price is not a number of cents"),
        ("a reference much longer than any other one,5,a\n", "line 1: this reference is too long"),
        ("A-1,2100000000000001,a\n", "line 1: this price is too high"),
    ];
    for (lines, expected) in wrong {
        let error = loaded(&folder, lines).unwrap_err();
        assert!(error.starts_with(expected), "{error}");
        assert_eq!(exported(&folder), PARTS);
    }
}

/// Whoever asks for the reference would be told that there is no such part.
#[test]
fn breaking_a_reference_that_nobody_would_find_is_refused() {
    let folder = TestFolder::new("reference");
    let space = "line 1: there is a space before or after the reference: take it away";
    let wrong = [
        (",1,noref\n", "line 1: the reference is missing"),
        ("  ,1,Belt\n", space),
        (" A-1,1,Belt\n", space),
        ("A-1 ,1,Belt\n", space),
        (
            "\"A-1\",1,\"Belt\"\n",
            "line 1: take the quotation marks out of the file first, with tr -d '\"'",
        ),
    ];
    for (lines, expected) in wrong {
        assert_eq!(loaded(&folder, lines), Err(expected.to_owned()));
    }
    // Inside, a space is a letter like the others. Around, it comes from who typed it.
    loaded(&folder, "A 1,1,Belt\n").unwrap();
    let catalogue = Catalogue::open(&folder.0).unwrap();
    assert_eq!(catalogue.find(" A 1 ").unwrap().unwrap().name, "Belt");
}

/// Excel puts a mark before the first letter of a file. Once the file is sorted, the line that has it may be anywhere.
#[test]
fn breaking_the_mark_of_excel_is_no_part_of_a_reference() {
    let folder = TestFolder::new("mark");
    assert_eq!(loaded(&folder, &format!("\u{feff}{PARTS}")), Ok(4));
    assert_eq!(exported(&folder), PARTS);
    let sorted = loaded(&folder, "B-1,0,jack\n\u{feff}A-1,1999,Oil filter\n");
    let words = "line 2: Excel put a mark that nobody sees at the start of the file: take it away before you sort, \
                 with tail -c +4";
    assert_eq!(sorted, Err(words.to_owned()));
    for unseen in ["A\0-1", "A-1\u{7}"] {
        let refused = loaded(&folder, &format!("{unseen},1,Belt\n"));
        let words = "line 1: there is a character in the reference that nobody sees";
        assert_eq!(refused, Err(words.to_owned()), "{unseen:?}");
    }
}

/// Two people start the load of Monday. The second one comes while the first is in the middle of the file.
#[test]
fn breaking_two_loads_at_once_do_not_mix() {
    struct SecondLoad<'test>(&'test TestFolder, &'test [u8]);

    impl io::Read for SecondLoad<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            assert_eq!(loaded(self.0, PARTS), Err("another load is at work".to_owned()));
            self.1.read(buffer)
        }
    }

    let folder = TestFolder::new("two-loads");
    let first = BufReader::new(SecondLoad(&folder, b"A-1,5,Belt\n"));
    assert_eq!(load(first, &folder.0, SmallerList::Refused).unwrap(), 1);
    assert_eq!(
        (exported(&folder), names_in(&folder)),
        ("A-1,5,Belt\n".to_owned(), vec!["1".to_owned()])
    );
}

/// Eight loads that start together, again and again: each one ends, or is told to come back.
#[test]
fn derived_loads_that_come_together_take_nothing_from_each_other() {
    let folder = TestFolder::new("eight-loads");
    for _ in 0..10 {
        let outcomes: Vec<Result<usize, String>> = thread::scope(|scope| {
            let loads: Vec<_> = (0..8).map(|_| scope.spawn(|| loaded(&folder, PARTS))).collect();
            loads.into_iter().map(|load| load.join().unwrap()).collect()
        });
        assert!(outcomes.contains(&Ok(4)));
        let at_work = Err("another load is at work".to_owned());
        assert!(outcomes.iter().all(|end| *end == Ok(4) || *end == at_work), "{outcomes:?}");
    }
    assert_eq!(exported(&folder), PARTS);
}

/// A lock that is a link would make a file where somebody else wants one, `/etc/nologin` for example.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_lock_is_not_followed() {
    let folder = TestFolder::new("lock-link");
    let lock = folder.0.join("LOCK");
    fs::create_dir_all(&folder.0).unwrap();
    std::os::unix::fs::symlink("elsewhere", &lock).unwrap();
    let expected = format!("{}: a link is in the place of this file", lock.display());
    assert_eq!(loaded(&folder, PARTS), Err(expected));
    assert!(!folder.0.join("elsewhere").exists());
    fs::remove_file(lock).unwrap();
    assert_eq!(loaded(&folder, PARTS), Ok(4));
}

/// On Monday the download failed: the file is empty, or has its beginning alone.
#[test]
fn breaking_a_list_that_came_cut_is_not_taken() {
    let folder = TestFolder::new("cut-list");
    let lines: Vec<String> = (0..100).map(|part| format!("P-{part:03},5,Belt\n")).collect();
    let all = lines.concat();
    loaded(&folder, &all).unwrap();
    assert_eq!(loaded(&folder, ""), Err("there is no part in it".to_owned()));
    let cut = lines[..89].concat();
    let expected =
        "89 parts only, and the list before has 100. Is the file whole? If it is, add --smaller";
    assert_eq!(loaded(&folder, &cut), Err(expected.to_owned()));
    assert_eq!((exported(&folder), names_in(&folder)), (all, vec!["1".to_owned()]));

    // A few parts that go are the life of a shop, and so is a shorter list when somebody says so.
    assert_eq!(loaded(&folder, &lines[..90].concat()), Ok(90));
    let few = lines[..3].concat();
    assert_eq!(load(few.as_bytes(), &folder.0, SmallerList::Taken).unwrap(), 3);
    let nothing = load(&b""[..], &folder.0, SmallerList::Taken).unwrap_err();
    assert_eq!(nothing.to_string(), "there is no part in it");
    assert_eq!(exported(&folder), few);
}

#[test]
fn breaking_a_damaged_catalogue_asks_for_the_file_again() {
    let folder = TestFolder::new("damaged");
    loaded(&folder, PARTS).unwrap();
    lose_the_last_steps(&folder.0.join("1"));
    let error = Catalogue::open(&folder.0).err().unwrap().to_string();
    assert!(error.ends_with(". Load the file again"), "{error}");
    loaded(&folder, PARTS).unwrap();
    assert_eq!(exported(&folder), PARTS);
}

/// The file that says how many parts there are was lost, and with it the parts that were missing: nobody knew.
#[test]
fn breaking_a_count_that_cannot_be_read_asks_for_the_file_again() {
    let folder = TestFolder::new("count");
    for (load, damage) in (1..).zip([None, Some(""), Some("4 parts")]) {
        loaded(&folder, PARTS).unwrap();
        let count = folder.0.join(format!("{load}/count.txt"));
        match damage {
            None => fs::remove_file(&count).unwrap(),
            Some(text) => fs::write(&count, text).unwrap(),
        }
        let error = Catalogue::open(&folder.0).err().unwrap().to_string();
        assert_eq!(error, "parts are missing in it. Load the file again", "{damage:?}");
    }
    loaded(&folder, PARTS).unwrap();
    assert_eq!(exported(&folder), PARTS);
}

#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let folder = TestFolder::new("each-damage");
    loaded(&folder, PARTS).unwrap();
    see_each_damage(&folder.0.join("1"), 4, &["Load the file again"], |copy| {
        let shop = TestFolder::new("each-damage-shop");
        fs::create_dir_all(&shop.0).unwrap();
        fs::rename(copy, shop.0.join("1")).unwrap();
        let mut count = 0;
        let read = Catalogue::open(&shop.0).and_then(|parts| parts.each(|_| count += 1));
        fs::rename(shop.0.join("1"), copy).unwrap();
        read.map(|()| count).map_err(|error| error.to_string())
    });
}

#[cfg(unix)]
#[test]
fn neutral_a_file_that_may_not_be_read_is_not_a_damage() {
    let folder = TestFolder::new("closed");
    loaded(&folder, PARTS).unwrap();
    see_each_file_that_is_closed(&folder.0.join("1"), || {
        Catalogue::open(&folder.0).map(|_| 4).map_err(|error| error.to_string())
    });
}

/// Two tills, and a site that starts the program at each visit: they take turns, and each has its answer.
#[test]
fn passing_readers_who_come_together_all_have_their_answer() {
    let folder = TestFolder::new("readers");
    loaded(&folder, PARTS).unwrap();
    let ask = || {
        let catalogue = Catalogue::open(&folder.0).map_err(|error| error.to_string())?;
        Ok(catalogue.find("A-1").unwrap().map(|part| part.cents))
    };
    let answers: Vec<Result<Option<u64>, String>> = thread::scope(|scope| {
        let readers: Vec<_> = (0..20).map(|_| scope.spawn(ask)).collect();
        readers.into_iter().map(|reader| reader.join().unwrap()).collect()
    });
    assert_eq!(answers, vec![Ok(Some(1_999)); 20]);
}

/// One program that keeps it open answers everybody, on as many threads as it likes.
#[test]
fn neutral_the_threads_of_one_program_share_a_catalogue() {
    let folder = TestFolder::new("threads");
    loaded(&folder, PARTS).unwrap();
    let catalogue = Mutex::new(Catalogue::open(&folder.0).unwrap());
    thread::scope(|scope| {
        for line in PARTS.lines() {
            let catalogue = &catalogue;
            scope.spawn(move || {
                let reference = line.split(',').next().unwrap();
                for _ in 0..100 {
                    let part = catalogue.lock().unwrap().find(reference).unwrap().unwrap();
                    assert_eq!(line_of(&part), line);
                }
            });
        }
    });
}

/// A program that has the catalogue open goes on with it while the next one is loaded.
#[test]
fn neutral_who_reads_the_catalogue_is_not_disturbed() {
    let folder = TestFolder::new("neutral");
    loaded(&folder, PARTS).unwrap();
    let before = Catalogue::open(&folder.0).unwrap();
    loaded(&folder, &PARTS.replace("1999", "2099")).unwrap();
    assert_eq!(before.find("A-1").unwrap().unwrap().cents, 1_999);
    assert_eq!(Catalogue::open(&folder.0).unwrap().find("A-1").unwrap().unwrap().cents, 2_099);
}

/// The power went off at the end of a load, before the catalogue took its name.
#[test]
fn neutral_a_load_that_was_cut_starts_again() {
    let folder = TestFolder::new("cut");
    loaded(&folder, "A-1,5,Oil filter\n").unwrap();
    fs::rename(folder.0.join("1"), folder.0.join("1.unfinished")).unwrap();
    assert!(Catalogue::open(&folder.0).is_err());
    assert_eq!(loaded(&folder, PARTS), Ok(4));
    assert_eq!(names_in(&folder), ["1"]);
}

/// Five million parts take 300 MB: the disk would be full after some wrong files.
#[test]
fn neutral_a_load_that_is_refused_leaves_nothing_behind() {
    let folder = TestFolder::new("refused");
    for lines in ["A-1,5,Belt\nA-1,5,Belt\n", ",1,noref\n", ""] {
        loaded(&folder, lines).unwrap_err();
        assert_eq!(names_in(&folder), Vec::<String>::new(), "{lines}");
    }
    loaded(&folder, PARTS).unwrap();
    loaded(&folder, "A-1,5,Belt\n").unwrap_err();
    assert_eq!((exported(&folder), names_in(&folder)), (PARTS.to_owned(), vec!["1".to_owned()]));
}

/// The load was killed: in its first instants, then the next Monday in the middle of the file.
#[test]
fn inverse_what_a_kill_left_is_replaced() {
    let folder = TestFolder::new("killed");
    let left_by = |load: &str| folder.0.join(format!("{load}.unfinished"));
    leave_a_start_that_was_killed(&left_by("1"));
    assert_eq!(loaded(&folder, PARTS), Ok(4));
    leave_a_start_that_was_killed(&left_by("2"));
    fs::write(left_by("2").join("0000000000000002.segment"), "half").unwrap();
    assert_eq!(loaded(&folder, PARTS), Ok(4));
    assert_eq!(
        (exported(&folder), names_in(&folder)),
        (PARTS.to_owned(), vec!["1".to_owned(), "2".to_owned()])
    );
}

#[test]
fn inverse_what_comes_out_is_what_went_in() {
    let folder = TestFolder::new("inverse");
    loaded(&folder, PARTS).unwrap();
    assert_eq!(exported(&folder), PARTS);
}

fn put_a_file_in(folder: &TestFolder, own: &str) {
    fs::create_dir_all(folder.0.join(own)).unwrap();
    fs::write(folder.0.join(own).join("accounts.ods"), "mine").unwrap();
}

const OTHER_FILES: &str = "there are other files in this folder: give a new one, or an empty one";

/// Folders by year, in the place of the catalogue: all but the last two went away with their files, as old catalogues do.
#[test]
fn breaking_a_folder_with_other_files_is_left_alone() {
    let folder = TestFolder::new("archives");
    let own = ["1", "2", "2023", "2024", "2025", "7", "notes"];
    for name in own {
        put_a_file_in(&folder, name);
    }
    for _ in 0..3 {
        assert_eq!(loaded(&folder, PARTS), Err(OTHER_FILES.to_owned()));
    }
    assert_eq!(names_in(&folder), own);
    assert!(own.iter().all(|name| folder.0.join(name).join("accounts.ods").exists()));
    assert!(!folder.0.join("LOCK").exists());
}

/// The files of the crate are in the folder itself: it is that of the gift cards, or of another program.
#[test]
fn breaking_the_folder_of_another_program_is_left_alone() {
    let folder = TestFolder::new("neighbour");
    loaded(&folder, PARTS).unwrap();
    let other = folder.0.join("1");
    let refused = load(PARTS.as_bytes(), &other, SmallerList::Refused).unwrap_err();
    assert_eq!(refused.to_string(), OTHER_FILES);
    assert_eq!(exported(&folder), PARTS);
}

/// Once the catalogue is there, a folder of yours beside it stays, whatever its name, and is never taken for the list of the day.
#[test]
fn neutral_a_folder_of_yours_beside_the_catalogues_stays() {
    let folder = TestFolder::new("beside");
    loaded(&folder, PARTS).unwrap();
    for name in ["2", "2023"] {
        put_a_file_in(&folder, name);
    }
    for load in 0..3 {
        assert_eq!(loaded(&folder, PARTS), Ok(4), "load {load}");
        assert_eq!(exported(&folder), PARTS, "load {load}");
    }
    assert_eq!(names_in(&folder), ["2", "2023", "4", "5"]);
    assert!(
        folder.0.join("2023/accounts.ods").exists() && folder.0.join("2/accounts.ods").exists()
    );
}

/// macOS leaves one in each folder that somebody opens in the Finder.
#[test]
fn neutral_a_hidden_file_does_not_stop_the_first_load() {
    let folder = TestFolder::new("hidden");
    fs::create_dir_all(&folder.0).unwrap();
    fs::write(folder.0.join(".DS_Store"), "").unwrap();
    assert_eq!(loaded(&folder, PARTS), Ok(4));
}

/// The last catalogue and the one before, and nothing of a load that was cut.
#[test]
fn derived_old_catalogues_go_away() {
    let folder = TestFolder::new("derived");
    for _ in 0..4 {
        loaded(&folder, "A-1,5\n").unwrap_err();
        loaded(&folder, PARTS).unwrap();
    }
    assert_eq!(names_in(&folder), ["3", "4"]);
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first =
        one_piece::first_piece_of(|| command::end(Err("prices.csv: line 7 has no price".into())));
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}

/// Another thread starts programs, and each has a copy of our lock for an instant: the next load was told that another one was at work.
#[cfg(unix)]
#[test]
fn neutral_a_folder_is_free_after_a_load_while_programs_start() {
    let folder = TestFolder::new("starting");
    let refusals: Vec<String> = starting::while_programs_start(|| {
        let turns = (0..2_000).map(|_| catalogue::take_turn(&folder.0));
        turns.filter_map(|turn| Some(turn.err()?.to_string())).collect()
    });
    assert_eq!(refusals, Vec::<String>::new());
}
