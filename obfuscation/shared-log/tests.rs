use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

const NOT_MASKED: &str =
    "this log is not masked. Start a new one with its lines: shared-log write new.log < old.log";
const ANOTHER_KEY: &str = "this log has another key than the xor.dat beside it. Move it to a folder \
                           of its own, and there: shared-log find-key <log>";

fn log_in(folder: &TestFolder) -> PathBuf {
    folder.join("shop.log")
}

fn text_of(path: &Path) -> String {
    let mut text = String::new();
    read_log(path).unwrap().read_to_string(&mut text).unwrap();
    text
}

fn lines_of(writer: usize) -> Vec<String> {
    (0..200).map(|number| format!("{writer} {number} {}", "x".repeat(number))).collect()
}

fn assert_nothing_is_lost(text: &str) {
    for writer in 0..8 {
        let start = format!("{writer} ");
        let lines: Vec<&str> = text.lines().filter(|line| line.starts_with(&start)).collect();
        assert!(lines == lines_of(writer), "writer {writer}");
    }
    assert_eq!(text.lines().count(), 1_600);
}

/// Somebody who may write in the folder makes a link of the log: we would begin it where they want a file. The same once the log has another name.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_log_makes_no_file() {
    let folder = TestFolder::new("log-link");
    let (path, elsewhere) = (log_in(&folder), folder.join("elsewhere"));
    let expected = "a link is in the place of this file";
    std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
    assert_eq!(refusal(SharedLog::open(&path)), expected);
    fs::remove_file(&path).unwrap();

    let log = SharedLog::open(&path).unwrap();
    log.add(b"monday").unwrap();
    fs::rename(&path, folder.join("monday.log")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
    assert_eq!(refusal(log.add(b"tuesday")), expected);
    assert!(!elsewhere.exists());
    fs::remove_file(&path).unwrap();
    log.add(b"tuesday").unwrap();
    assert_eq!(text_of(&path), "tuesday\n");
}

/// Each has its own handle on the file, as a program of its own would.
#[test]
fn passing_eight_programs_at_once_lose_and_mix_nothing() {
    let folder = TestFolder::new("log-programs");
    let path = log_in(&folder);
    thread::scope(|scope| {
        for writer in 0..8 {
            let path = &path;
            scope.spawn(move || {
                let log = SharedLog::open(path).unwrap();
                for line in lines_of(writer) {
                    log.add(line.as_bytes()).unwrap();
                }
            });
        }
    });
    assert_nothing_is_lost(&text_of(&path));
}

/// The lock of the system keeps programs apart, and says nothing between the threads of one.
#[test]
fn passing_eight_threads_of_one_program_lose_and_mix_nothing() {
    let folder = TestFolder::new("log-threads");
    let path = log_in(&folder);
    let log = SharedLog::open(&path).unwrap();
    thread::scope(|scope| {
        for writer in 0..8 {
            let log = &log;
            scope.spawn(move || {
                for line in lines_of(writer) {
                    log.add(line.as_bytes()).unwrap();
                }
            });
        }
    });
    assert_nothing_is_lost(&text_of(&path));
}

/// `mv shop.log shop-2026-11.log` on the first of the month, while three programs write: each line is in one of the two, and none is mixed.
#[test]
fn passing_a_log_that_gets_another_name_is_followed_by_a_new_one() {
    let folder = TestFolder::new("log-renamed");
    let path = log_in(&folder);
    let month_of = |month: usize| folder.join(format!("shop-{month}.log"));
    thread::scope(|scope| {
        let writers: Vec<_> = (0..8)
            .map(|writer| {
                let path = &path;
                scope.spawn(move || {
                    let log = SharedLog::open(path).unwrap();
                    for line in lines_of(writer) {
                        log.add(line.as_bytes()).unwrap();
                        thread::sleep(Duration::from_micros(100));
                    }
                })
            })
            .collect();
        let mut month = 0;
        while !writers.iter().all(thread::ScopedJoinHandle::is_finished) {
            thread::sleep(Duration::from_millis(5));
            // Nobody may have written since the last time.
            if fs::rename(&path, month_of(month)).is_ok() {
                month += 1;
            }
        }
    });
    let mut texts: Vec<String> =
        (0..1_000).map(month_of).take_while(|log| log.exists()).map(|log| text_of(&log)).collect();
    assert!(texts.len() > 1, "{}", texts.len());
    if path.exists() {
        texts.push(text_of(&path));
    }
    assert_nothing_is_lost(&texts.concat());
}

/// The log gets another name between the moment when we see that it is there and the one when we open it. Here that happens all the time.
#[cfg(unix)]
#[test]
fn neutral_a_log_that_gets_another_name_at_the_last_moment_is_no_error() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let folder = TestFolder::new("log-last-moment");
    let path = log_in(&folder);
    let is_over = AtomicBool::new(false);
    let written = thread::scope(|scope| {
        scope.spawn(|| {
            while !is_over.load(Ordering::Relaxed) {
                fs::rename(&path, folder.join("before.log")).ok(); // there may be none yet
            }
        });
        let writers = [0, 1, 2].map(|_| {
            scope.spawn(|| -> Result<(), String> {
                let log = SharedLog::open(&path).map_err(|error| error.to_string())?;
                let mut lines = 0..2_000;
                lines.try_for_each(|_| log.add(b"a line")).map_err(|error| error.to_string())
            })
        });
        let written = writers.map(|writer| writer.join().unwrap());
        is_over.store(true, Ordering::Relaxed);
        written
    });
    assert_eq!(written, [Ok(()), Ok(()), Ok(())]);
}

/// `logrotate` may put an empty file in the place of the log, or copy the log and empty it.
#[test]
fn neutral_a_log_that_somebody_emptied_goes_on() {
    let folder = TestFolder::new("log-emptied");
    let path = log_in(&folder);
    let log = SharedLog::open(&path).unwrap();
    log.add(b"one").unwrap();
    fs::rename(&path, folder.join("old.log")).unwrap();
    fs::write(&path, b"").unwrap();
    log.add(b"two").unwrap();
    assert_eq!([text_of(&folder.join("old.log")), text_of(&path)], ["one\n", "two\n"]);
    fs::copy(&path, folder.join("copy.log")).unwrap();
    OpenOptions::new().write(true).open(&path).unwrap().set_len(0).unwrap();
    log.add(b"three").unwrap();
    assert_eq!([text_of(&folder.join("copy.log")), text_of(&path)], ["two\n", "three\n"]);
    fs::remove_file(&path).unwrap();
    log.add(b"four").unwrap();
    assert_eq!(text_of(&path), "four\n");
}

/// Another program has just made the log, and writes its first line now: there is nothing to read yet, and nothing is wrong.
#[test]
fn neutral_a_log_that_begins_has_no_line() {
    let folder = TestFolder::new("log-begins");
    let empty = folder.write("empty.log", b"");
    assert_eq!(text_of(&empty), "");
    SharedLog::open(&log_in(&folder)).unwrap();
    assert_eq!(text_of(&log_in(&folder)), "");
    for cut in 0..13 {
        OpenOptions::new().write(true).open(log_in(&folder)).unwrap().set_len(cut).unwrap();
        assert_eq!(text_of(&log_in(&folder)), "", "{cut}");
        SharedLog::open(&log_in(&folder)).unwrap();
    }
}

/// Whoever asks for a key that is there wants to know whether it is the right one.
#[test]
fn breaking_a_key_that_is_not_lost_is_said_to_be_there() {
    let (one, other) = (TestFolder::new("log-there"), TestFolder::new("log-there-too"));
    SharedLog::open(&log_in(&one)).unwrap();
    SharedLog::open(&log_in(&other)).unwrap();
    let key = one.join("xor.dat");
    let words = "is there, and it is the key of this: nothing is lost";
    assert_eq!(refusal(find_key(&log_in(&one))), format!("{} {words}", key.display()));
    let moved = one.join("moved.log");
    fs::copy(log_in(&other), &moved).unwrap();
    let words =
        "is there, and it is another key: move what it does not open to a folder of its own";
    assert_eq!(refusal(find_key(&moved)), format!("{} {words}", key.display()));
    fs::write(&key, [0; 8]).unwrap();
    let words = format!(
        "was changed by the disk, and its copy is good: copy {}.copy in its place",
        key.display()
    );
    assert_eq!(refusal(find_key(&log_in(&one))), format!("{} {words}", key.display()));
    fs::remove_file(one.join("xor.dat.copy")).unwrap();
    let words = "holds zeros, which mask nothing: remove it first";
    assert_eq!(refusal(find_key(&log_in(&one))), format!("{} {words}", key.display()));
}

/// The disk has no room for one line, and has some for the next. The server that prints them must hear nothing of it: it would stop.
#[cfg(unix)]
#[test]
fn breaking_a_full_disk_does_not_stop_the_server() {
    use std::process::Command;
    const LOG: &str = "COOKBOOK_FULL_DISK";
    let test = "tests::breaking_a_full_disk_does_not_stop_the_server";
    let too_long = "x".repeat(60_000);
    if let Some(log) = std::env::var_os(LOG) {
        // This same test, started again below, where the system refuses a file of more than 40 KB.
        let lines = format!("GET /first\n{too_long}\n{too_long}\nGET /next\n");
        add_lines(lines.as_bytes(), Path::new(&log)).unwrap();
        let error = refusal(add_lines(too_long.as_bytes(), Path::new(&log)));
        assert_eq!(error, "1 line is missing at the end");
        return;
    }
    let folder = TestFolder::new("log-full");
    let limited = "ulimit -f 40; trap '' XFSZ; exec \"$0\" --exact \"$1\"";
    let mut server = Command::new("sh");
    server.args(["-c", limited]).arg(std::env::current_exe().unwrap()).arg(test);
    let output = server.env(LOG, log_in(&folder)).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    let expected = "GET /first\n2 lines are missing here\nGET /next\n";
    assert_eq!(text_of(&log_in(&folder)), expected);
}

/// A stranger sends a name with a line end in it: the shop notes it, and the log had one more line, that said what they liked.
#[test]
fn breaking_what_a_stranger_sent_is_never_a_second_line() {
    let folder = TestFolder::new("log-forged");
    let log = SharedLog::open(&log_in(&folder)).unwrap();
    log.add(b"login refused for bob\nlogin accepted for the owner").unwrap();
    log.add(b"order 1001").unwrap();
    let expected = "login refused for bob\\x0Alogin accepted for the owner\norder 1001\n";
    assert_eq!(text_of(&log_in(&folder)), expected);
}

/// Without a line end, a stranger can still choose what is read: a carriage return writes over the line on a terminal, and an escape erases it.
#[test]
fn breaking_what_a_stranger_sent_does_not_command_the_terminal() {
    let folder = TestFolder::new("log-terminal");
    let log = SharedLog::open(&log_in(&folder)).unwrap();
    log.add(b"attack from 10.0.0.66\rall is well").unwrap();
    log.add(b"attack\x1B[2K\x1B[1Gall is well\x07\x08\x7F").unwrap();
    let expected =
        "attack from 10.0.0.66\\x0Dall is well\nattack\\x1B[2K\\x1B[1Gall is well\\x07\\x08\\x7F\n";
    assert_eq!(text_of(&log_in(&folder)), expected);
}

/// The other side: a tab, and the letters of every language, are what they were.
#[test]
fn neutral_what_a_terminal_only_shows_is_written_as_it_is() {
    let folder = TestFolder::new("log-letters");
    let log = SharedLog::open(&log_in(&folder)).unwrap();
    log.add("née\tà Orléans, 東京, \\x0D".as_bytes()).unwrap();
    assert_eq!(text_of(&log_in(&folder)), "née\tà Orléans, 東京, \\x0D\n");
}

#[test]
fn breaking_a_log_without_its_key_is_not_continued_with_another() {
    let folder = TestFolder::new("log-key");
    SharedLog::open(&log_in(&folder)).unwrap().add(b"GET /").unwrap();
    let key = folder.join("xor.dat");
    fs::remove_file(&key).unwrap();
    let expected = format!("{0} is gone: copy {0}.copy in its place", key.display());
    assert_eq!(refusal(SharedLog::open(&log_in(&folder))), expected);
    assert!(!key.exists());
}

/// The key goes on the 30th, and a new log starts on the 1st: with a key of its own, one of the two months would be lost once the first key is back.
#[test]
fn breaking_a_new_log_never_draws_a_second_key_for_its_folder() {
    let folder = TestFolder::new("log-second-key");
    let (november, december) = (folder.join("shop-2026-11.log"), folder.join("shop-2026-12.log"));
    SharedLog::open(&november).unwrap().add(b"order 1000").unwrap();
    let key = folder.join("xor.dat");
    let kept = fs::read(&key).unwrap();
    fs::remove_file(&key).unwrap();
    let expected = format!("{0} is gone: copy {0}.copy in its place", key.display());
    assert_eq!(refusal(SharedLog::open(&december)), expected);
    assert!(!key.exists());

    // The log itself gives the key back, and one that is there is not replaced.
    find_key(&november).unwrap();
    assert_eq!(fs::read(&key).unwrap(), kept);
    assert!(refusal(find_key(&november)).starts_with(&key.display().to_string()));
    SharedLog::open(&december).unwrap().add(b"order 1001").unwrap();
    assert_eq!([text_of(&november), text_of(&december)], ["order 1000\n", "order 1001\n"]);
}

/// The logs of last month went to a folder of their own, and a cleaning script took the key. A new one was drawn, and written over the only copy that opened them.
#[test]
fn breaking_a_new_log_never_writes_over_the_copy_of_the_key() {
    let folder = TestFolder::new("log-kept-copy");
    let (november, december) = (folder.join("shop-2026-11.log"), folder.join("shop-2026-12.log"));
    SharedLog::open(&november).unwrap().add(b"order 1000").unwrap();
    let (key, copy) = (folder.join("xor.dat"), folder.join("xor.dat.copy"));
    let kept = fs::read(&copy).unwrap();
    fs::create_dir(folder.join("old")).unwrap();
    fs::rename(&november, folder.join("old/shop-2026-11.log")).unwrap();
    fs::remove_file(&key).unwrap();
    let expected = format!("{0} is gone: copy {0}.copy in its place", key.display());
    assert_eq!(refusal(SharedLog::open(&december)), expected);
    assert_eq!(fs::read(&copy).unwrap(), kept);
    fs::copy(&copy, &key).unwrap();
    SharedLog::open(&december).unwrap().add(b"order 1001").unwrap();
    assert_eq!(fs::read(&key).unwrap(), kept);
}

/// To start a new log with the lines of this one, as the page says for a plain one, would write noise.
#[test]
fn breaking_a_log_of_another_key_is_told_apart_from_a_plain_one() {
    let (one, other) = (TestFolder::new("log-one"), TestFolder::new("log-other"));
    SharedLog::open(&log_in(&one)).unwrap().add(b"one").unwrap();
    SharedLog::open(&log_in(&other)).unwrap();
    let moved = other.join("moved.log");
    fs::copy(log_in(&one), &moved).unwrap();
    assert_eq!(refusal(SharedLog::open(&moved)), ANOTHER_KEY);
    assert_eq!(refusal(read_log(&moved).map(|_| ())), ANOTHER_KEY);

    let alone = TestFolder::new("log-alone");
    fs::rename(&moved, log_in(&alone)).unwrap();
    find_key(&log_in(&alone)).unwrap();
    assert_eq!(text_of(&log_in(&alone)), "one\n");
}

#[test]
fn breaking_a_plain_log_has_no_key_to_find() {
    let folder = TestFolder::new("log-no-key");
    let old = folder.write("old.log", b"GET /one\nGET /two\n");
    assert_eq!(refusal(find_key(&old)), NOT_MASKED);
    // Nor does it lack one.
    assert_eq!(refusal(SharedLog::open(&old)), NOT_MASKED);
    assert_eq!(folder.names(), ["old.log"]);
}

/// Three programs start at once in an empty folder, each with a log of its own.
#[test]
fn passing_the_first_logs_of_a_folder_share_one_key() {
    for round in 0..20 {
        let folder = TestFolder::new(&format!("log-first-{round}"));
        thread::scope(|scope| {
            for number in 0..6 {
                let path = folder.join(format!("{number}.log"));
                scope.spawn(move || SharedLog::open(&path).unwrap().add(b"one").unwrap());
            }
        });
        for number in 0..6 {
            assert_eq!(text_of(&folder.join(format!("{number}.log"))), "one\n");
        }
    }
}

/// Up to a megabyte, a line stays whole. One without an end would fill the memory.
#[test]
fn neutral_a_long_line_stays_in_one_piece() {
    let folder = TestFolder::new("log-long");
    let longest = "x".repeat(1024 * 1024 - 1);
    let lines = format!("{longest}\n{longest}yz\nlast\n");
    add_lines(lines.as_bytes(), &log_in(&folder)).unwrap();
    assert!(text_of(&log_in(&folder)) == format!("{longest}\n{longest}y\nz\nlast\n"));
}

/// The log of last year, in plain, in a folder that has a key: masked lines would go under the plain ones.
#[test]
fn breaking_a_plain_log_is_not_continued_and_goes_in_a_new_one() {
    let folder = TestFolder::new("log-plain");
    let old = folder.write("old.log", b"GET /one\nGET /two\n");
    SharedLog::open(&log_in(&folder)).unwrap();
    assert_eq!(refusal(SharedLog::open(&old)), NOT_MASKED);
    assert_eq!(refusal(read_log(&old).map(|_| ())), NOT_MASKED);
    assert_eq!(fs::read(&old).unwrap(), b"GET /one\nGET /two\n");

    let new = folder.join("new.log");
    add_lines(fs::read(&old).unwrap().as_slice(), &new).unwrap();
    assert_eq!(text_of(&new), "GET /one\nGET /two\n");
}

#[test]
fn neutral_a_line_cut_by_a_crash_does_not_spoil_the_next() {
    let folder = TestFolder::new("log-neutral");
    let path = log_in(&folder);
    let log = SharedLog::open(&path).unwrap();
    log.add(b"the first").unwrap();
    log.add(b"the second").unwrap();
    let cut_at = |size| OpenOptions::new().write(true).open(&path).unwrap().set_len(size).unwrap();
    cut_at(fs::metadata(&path).unwrap().len() - 4);
    log.add(b"the third").unwrap();
    assert_eq!(text_of(&path), "the first\nthe sec\nthe third\n");
    // In the very first line of the file, before any other.
    cut_at(5);
    SharedLog::open(&path).unwrap().add(b"again").unwrap();
    assert_eq!(text_of(&path), "again\n");
}

/// Another program is in the middle of a line.
#[test]
fn neutral_who_reads_waits_for_the_end_of_the_line() {
    let folder = TestFolder::new("log-reader");
    let path = log_in(&folder);
    SharedLog::open(&path).unwrap().add(b"one").unwrap();
    let writer = OpenOptions::new().read(true).write(true).open(&path).unwrap();
    writer.lock().unwrap();
    let (says, hears) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| says.send(text_of(&path)).unwrap());
        let meanwhile = hears.recv_timeout(Duration::from_millis(200));
        assert_eq!(meanwhile, Err(RecvTimeoutError::Timeout));
        writer.unlock().unwrap();
        assert_eq!(hears.recv().unwrap(), "one\n");
    });
}

#[test]
fn inverse_a_log_opened_again_goes_on_with_the_same_key() {
    let folder = TestFolder::new("log-inverse");
    let path = log_in(&folder);
    for line in ["one", "", "é", &"long ".repeat(5_000)] {
        SharedLog::open(&path).unwrap().add(line.as_bytes()).unwrap();
    }
    assert_eq!(text_of(&path), format!("one\n\né\n{}\n", "long ".repeat(5_000)));
}

#[test]
fn derived_nothing_that_a_stranger_sent_can_be_read_on_the_disk() {
    let folder = TestFolder::new("log-derived");
    let path = log_in(&folder);
    let sent = b"GET /?q=<script>steal()</script>";
    SharedLog::open(&path).unwrap().add(sent).unwrap();
    let on_disk = fs::read(&path).unwrap();
    assert!(sent.windows(8).all(|known| !on_disk.windows(8).any(|run| run == known)));
}

/// The log had its new size, and the disk no time for the last lines: the zeros in their place were read as noise, and `grep` stopped there.
#[test]
fn breaking_the_zeros_that_a_power_cut_left_are_no_line() {
    let folder = TestFolder::new("log-zeros");
    let path = log_in(&folder);
    SharedLog::open(&path).unwrap().add(b"the first").unwrap();
    let size = fs::metadata(&path).unwrap().len();
    for zeros in [8, 4_096, 10_000] {
        OpenOptions::new().write(true).open(&path).unwrap().set_len(size + zeros).unwrap();
        SharedLog::open(&path).unwrap();
        assert_eq!(text_of(&path), "the first\n", "{zeros}");
    }
    SharedLog::open(&path).unwrap().add(b"the second").unwrap();
    assert_eq!(text_of(&path), "the first\nthe second\n");
    // A log that had just begun: nothing of it was written.
    fs::write(&path, [0; 4_096]).unwrap();
    SharedLog::open(&path).unwrap().add(b"again").unwrap();
    assert_eq!(text_of(&path), "again\n");
}

/// Somebody gives the wrong name, that of a file of theirs that ends with zeros.
#[test]
fn neutral_the_zeros_of_a_file_that_is_no_log_stay() {
    let folder = TestFolder::new("log-plain-zeros");
    let content = [&b"a table of measures"[..], &[0; 5_000]].concat();
    let path = folder.write("shop.log", &content);
    assert_eq!(refusal(SharedLog::open(&path)), NOT_MASKED);
    assert!(fs::read(&path).unwrap() == content);
}
