use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use super::*;

#[path = "../shared/test_folder.rs"]
mod test_folder;
use test_folder::make_folder_of_ours;

/// A table on a socket, in a folder that goes away at the end.
struct Office {
    folder: PathBuf,
    table: Arc<Table>,
}

impl Office {
    fn new(test: &str, text: &str) -> Self {
        // A path to a socket takes 104 bytes at most.
        let folder = PathBuf::from("/tmp").join(format!("table-{}-{test}", std::process::id()));
        make_folder_of_ours(&folder);
        fs::write(folder.join("file"), text).unwrap();
        let table = Arc::new(Table::open(&folder.join("file")).unwrap());
        let (door, served) = (open_door(&folder.join("socket")).unwrap(), Arc::clone(&table));
        thread::spawn(move || serve(&door, "ask-table", || served.clone()));
        Self { folder, table }
    }

    /// Writes the file again, and says that this was done long enough ago.
    fn write(&self, text: &str) {
        let file = self.folder.join("file");
        fs::write(&file, text).unwrap();
        let file = fs::File::options().write(true).open(file).unwrap();
        file.set_modified(std::time::SystemTime::now() + Duration::from_secs(5)).unwrap();
    }

    fn find(&self, start: &str) -> Vec<String> {
        let caller = Caller::new(&self.folder.join("socket"), Some(PATIENCE)).unwrap();
        let mut lines = Vec::new();
        let push = |line: &[u8]| lines.push(String::from_utf8(line.to_owned()).unwrap());
        let count = find(&caller, start, push).unwrap();
        assert_eq!(count, lines.len());
        lines
    }
}

impl Drop for Office {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn passing_the_lines_that_start_so_are_found_in_their_order() {
    let office = Office::new("passing", "75011 Paris\n69001 Lyon\n75001 Paris\n13001 Marseille\n");
    assert_eq!(office.find("75"), ["75011 Paris", "75001 Paris"]);
    assert_eq!(office.find("69001"), ["69001 Lyon"]);
    assert_eq!(office.find("").len(), 4);
}

/// Three megabytes of answer, in pieces of one: each line once.
#[test]
fn passing_a_long_answer_comes_whole() {
    let lines: Vec<String> =
        (0..100_000).map(|number| format!("{number:06} a line of the table")).collect();
    let office = Office::new("long", &lines.join("\n"));
    assert!(office.find("") == lines);
    assert_eq!(office.find("0999").len(), 100);
}

#[test]
fn breaking_what_is_not_there_is_said_to_be_so() {
    let office = Office::new("absent", "b\nd\n");
    for start in ["a", "c", "e", "bb", "é"] {
        assert_eq!(office.find(start), [""; 0]);
    }
    let refused = Table::open(&office.folder.join("nothing")).err().unwrap();
    assert!(refused.ends_with("nothing: No such file or directory (os error 2)"), "{refused}");
}

#[test]
fn breaking_another_kind_of_program_on_the_socket_is_told_apart() {
    let office = Office::new("other", "a\n");
    let caller = Caller::new(&office.folder.join("socket"), Some(PATIENCE)).unwrap();
    let other = bitcoin2050_ipc::schema::Method {
        interface: bitcoin2050_ipc::schema::InterfaceId(7),
        ordinal: 0,
        name: "other",
        execution: bitcoin2050_ipc::schema::Execution::OnEventLoop,
    };
    let refused = caller.service.call(other, |_| Ok(())).unwrap_err();
    assert_eq!(in_words(refused), "another kind of program answers there");
}

/// Three orders of a mug are three orders, and they come in the order in which they were taken, as with `grep`.
#[test]
fn neutral_the_lines_are_those_of_the_file_in_its_order() {
    let office = Office::new("neutral", "75 mug\r\n\r\n69 lamp\n75 lamp\n75 mug\n75 mug");
    assert_eq!(office.find("75"), ["75 mug", "75 lamp", "75 mug", "75 mug"]);
    assert_eq!(office.find(""), ["75 mug", "", "69 lamp", "75 lamp", "75 mug", "75 mug"]);
}

/// The file is written again in the middle of a long answer: the whole of it is of one version, with no line twice and none missing.
#[test]
fn neutral_an_answer_that_has_begun_is_not_changed() {
    let old: Vec<String> =
        (0..60_000).map(|number| format!("{number:06} of the old file")).collect();
    let office = Office::new("version", &old.join("\n"));
    let caller = Caller::new(&office.folder.join("socket"), Some(PATIENCE)).unwrap();
    let mut lines = Vec::new();
    find(&caller, "", |line| {
        if lines.is_empty() {
            office.write("a new file\n");
            assert_eq!(office.table.look(), Ok(true));
        }
        lines.push(String::from_utf8(line.to_owned()).unwrap());
    })
    .unwrap();
    assert!(lines == old);
    assert_eq!(office.find(""), ["a new file"]);
}

/// A log is never at rest. It gets longer, and is read again; another file that somebody is writing is waited for.
#[test]
fn derived_a_log_that_is_written_without_an_end_is_read_again() {
    let office = Office::new("log", "10:01 start\n");
    let (folder, is_over) = (office.folder.clone(), Arc::new(AtomicBool::new(false)));
    let over = Arc::clone(&is_over);
    let writer = thread::spawn(move || {
        let mut log = fs::File::options().append(true).open(folder.join("file")).unwrap();
        while !over.load(Ordering::Relaxed) {
            log.write_all(b"10:02 again\n").unwrap();
            thread::sleep(Duration::from_millis(50));
        }
    });
    let started = Instant::now();
    while !office.table.look().unwrap() {
        assert!(started.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(100));
    }
    is_over.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    assert_eq!(office.find("10:01"), ["10:01 start"]);
    assert!(office.find("10:02").len() > 10);
}

/// Any visitor of a shop can put a strange byte in its log. It costs no line, and each one comes as it is in the file.
#[test]
fn passing_a_file_that_is_not_all_text_is_served_as_it_is() {
    let office = Office::new("strange", "a\n");
    fs::write(office.folder.join("file"), b"caf\xe9 1\ncafe 2\n\xff\nlamp\n").unwrap();
    let file = fs::File::options().write(true).open(office.folder.join("file")).unwrap();
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(5)).unwrap();
    assert_eq!(office.table.look(), Ok(true));
    let caller = Caller::new(&office.folder.join("socket"), Some(PATIENCE)).unwrap();
    let mut found = Vec::new();
    find(&caller, "caf", |line| found.push(line.to_owned())).unwrap();
    assert_eq!(found, [b"caf\xe9 1", b"cafe 2"]);
    assert_eq!(office.find("lamp"), ["lamp"]);
}

/// A log gets longer again and again, in the middle of a line sometimes. At each moment, the answers are those of `grep`.
#[test]
fn derived_a_log_that_gets_longer_answers_as_the_whole_file_does() {
    let office = Office::new("longer", "10:00 open\n");
    let mut log = "10:00 open\n".to_owned();
    for step in 0..200 {
        let start = if step % 3 == 0 { "10:0" } else { "11:0" };
        let ordered = format!("{start}{} order {step}\n{start}1 half of", step % 10);
        log.push_str(&ordered);
        if step % 4 == 0 {
            log += " a line\n";
        }
        office.write(&log);
        assert_eq!(office.table.look(), Ok(true));
        assert_eq!(office.table.count(), log.lines().count());
        for start in ["", "10:0", "11:01", "half"] {
            let expected: Vec<&str> = log.lines().filter(|line| line.starts_with(start)).collect();
            assert_eq!(office.find(start), expected, "{step} {start}");
        }
    }
}

/// It is looked at while a line is being written, a few letters at a time: the line that had no end goes on, and does not become two.
#[test]
fn derived_a_line_that_comes_in_pieces_is_one_line() {
    let whole: String = (0..40).map(|step| format!("10:{step:02} order {step} paid\n")).collect();
    let office = Office::new("pieces", &whole[..1]);
    let mut length = 1;
    for step in 0.. {
        length = whole.len().min(length + 1 + step % 23);
        office.write(&whole[..length]);
        assert_eq!(office.table.look(), Ok(true));
        assert_eq!(office.find(""), whole[..length].lines().collect::<Vec<_>>(), "{length}");
        if length == whole.len() {
            break;
        }
    }
}

/// Somebody corrects one line in the middle, and adds others: what was read before the change is kept, and nothing after it.
#[test]
fn neutral_a_change_in_the_middle_is_seen_whatever_was_kept() {
    let line = |number: usize| format!("{number:05} a line of the table\n");
    let mut text: String = (0..100).map(line).collect();
    let office = Office::new("middle", &text);
    for step in 0..10 {
        text += &(1_000 * (step + 1)..1_000 * (step + 1) + 40).map(line).collect::<String>();
        office.write(&text);
        assert_eq!(office.table.look(), Ok(true));
        text = text.replacen(
            &format!("{:05} a line", step * 9),
            &format!("{:05} A LINE", step * 9),
            1,
        );
        office.write(&text);
        assert_eq!(office.table.look(), Ok(true));
        assert!(office.find("") == text.lines().collect::<Vec<_>>(), "{step}");
    }
}

#[test]
fn inverse_a_file_that_is_written_again_is_read_again() {
    let office = Office::new("inverse", "lamp 12.50\n");
    assert_eq!(office.table.look(), Ok(false));
    office.write("lamp 11.90\n");
    assert_eq!(office.table.look(), Ok(true));
    assert_eq!(office.find("lamp"), ["lamp 11.90"]);
    // Gone, it leaves the lines that we have.
    fs::remove_file(office.folder.join("file")).unwrap();
    assert_eq!(office.table.look(), Ok(false));
    assert_eq!(office.find("lamp"), ["lamp 11.90"]);
}

/// A line is written so soon after the table was read that the file keeps its date. It is found all the same.
#[test]
fn inverse_a_line_that_leaves_the_date_of_the_file_is_found() {
    let office = Office::new("date", "10:01 lamp\n");
    let file = office.folder.join("file");
    let date = fs::metadata(&file).unwrap().modified().unwrap();
    let mut log = fs::File::options().append(true).open(file).unwrap();
    log.write_all(b"10:02 mug\n").unwrap();
    log.set_modified(date).unwrap();
    let started = Instant::now();
    while !office.table.look().unwrap() {
        assert!(started.elapsed() < Duration::from_secs(10), "nobody saw the last line");
        thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(office.find("10:02"), ["10:02 mug"]);
    // The file has not changed since: nothing is announced.
    assert_eq!(office.table.look(), Ok(false));
}

/// Seventy-five megabytes in all, more than one message may hold.
#[test]
fn derived_a_line_longer_than_a_piece_goes_alone() {
    let long = "x".repeat(1_500_000);
    let mut lines = vec!["a"];
    lines.extend([long.as_str(); 50]);
    lines.push("z");
    let office = Office::new("derived", &lines.join("\n"));
    assert!(office.find("") == lines);
}

/// The export of the night has another name since yesterday: the lines of before still answer, and whoever keeps the table is told.
#[test]
fn breaking_a_file_that_does_not_come_back_is_told() {
    let office = Office::new("gone", "a 1\n");
    let file = office.folder.join("file");
    fs::remove_file(&file).unwrap();
    assert_eq!(office.table.look(), Ok(false)); // it may be on its way
    let mut looks = std::iter::repeat_with(|| {
        thread::sleep(Duration::from_millis(100));
        office.table.look().err()
    });
    let refusal = looks.by_ref().take(200).flatten().next();
    let expected = format!("{}: No such file or directory (os error 2)", file.display());
    assert_eq!(refusal, Some(expected));
    assert_eq!(office.find("a"), ["a 1"]);
    office.write("a 2\n");
    assert_eq!(office.table.look(), Ok(true));
    assert_eq!(office.find("a"), ["a 2"]);
}
