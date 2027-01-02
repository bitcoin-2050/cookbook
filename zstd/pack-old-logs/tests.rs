use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Instant;

use bitcoin2050_zstd::stream::decode_all;

use super::*;
use holders::is_held_alone;
#[cfg(unix)]
use holders::{Holders, holders_among};
use logs::{SetAside, unless_taken};
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

fn write_log(folder: &TestFolder, name: &str, text: &[u8], days_ago: u32) -> PathBuf {
    write_log_at(folder, name, text, SystemTime::now() - ONE_DAY * days_ago)
}

fn write_log_at(folder: &TestFolder, name: &str, text: &[u8], written: SystemTime) -> PathBuf {
    let path = folder.write(name, text);
    File::options().write(true).open(&path).unwrap().set_modified(written).unwrap();
    path
}

fn text(week: u32) -> Vec<u8> {
    (0..20_000).flat_map(|page| format!("week {week} GET /{page} 200\n").into_bytes()).collect()
}

fn opened(folder: &TestFolder, name: &str) -> Vec<u8> {
    decode_all(File::open(folder.join(name)).unwrap()).unwrap()
}

fn a_week_ago() -> SystemTime {
    days_ago("7").unwrap()
}

#[test]
fn passing_an_old_log_is_replaced_by_its_compressed_copy() {
    let folder = TestFolder::new("logs-passing");
    let log = write_log(&folder, "access.log", &text(1), 10);
    let packed = pack(&log, IfHidden::PackIt).unwrap().unwrap();
    assert_eq!(packed.bytes_before, text(1).len() as u64);
    assert!(packed.bytes_after < packed.bytes_before / 4);
    assert_eq!(folder.names(), ["access.log.zst"]);
    assert!(opened(&folder, "access.log.zst") == text(1));
}

/// The server begins another `access.log` each time.
#[test]
fn breaking_the_log_of_another_week_is_never_written_over() {
    let folder = TestFolder::new("logs-weeks");
    for week in 1..=3 {
        let log = write_log(&folder, "access.log", &text(week), 10);
        pack(&log, IfHidden::PackIt).unwrap().unwrap();
    }
    assert_eq!(folder.names(), ["access.log.2.zst", "access.log.3.zst", "access.log.zst"]);
    for (name, week) in [("access.log.zst", 1), ("access.log.2.zst", 2), ("access.log.3.zst", 3)] {
        assert!(opened(&folder, name) == text(week), "{name}");
    }
}

#[test]
fn breaking_a_log_written_meanwhile_stays() {
    let folder = TestFolder::new("logs-meanwhile");
    let log = write_log(&folder, "access.log", &text(1), 10);
    let open = File::open(&log).unwrap();
    assert!(pack(&log, IfHidden::PackIt).unwrap().is_none(), "another round packs it");
    drop(open);
    assert_eq!(folder.names(), ["access.log"]);
    assert_eq!(refusal(days_ago("a week")), "a week: give a number of days, such as 7");
    assert_eq!(refusal(days_ago("-1")), "-1: give a number of days, such as 7");
}

/// Nobody came for ten days, and the server still has its log open. Removed, it would take the visits to come with it.
#[test]
fn breaking_a_log_that_a_server_has_open_stays() {
    let folder = TestFolder::new("logs-open");
    let log = folder.write("access.log", &text(1));
    // Opened to write, at the end: under Windows, `cat` cannot use a file that is open to append.
    let mut own_log = File::options().write(true).open(&log).unwrap();
    own_log.seek(SeekFrom::End(0)).unwrap();
    let mut server = Command::new("cat").stdin(Stdio::piped()).stdout(own_log).spawn().unwrap();
    write_log(&folder, "access.log", &text(1), 10);
    assert!(pack(&log, IfHidden::PackIt).unwrap().is_none());
    server.stdin.take().unwrap().write_all(b"GET /today 200\n").unwrap();
    assert!(server.wait().unwrap().success());
    assert_eq!(folder.names(), ["access.log"]);
    let kept = fs::read(&log).unwrap();
    let (before, visit) = kept.split_at(text(1).len());
    assert!(before == text(1));
    assert_eq!(String::from_utf8_lossy(visit), "GET /today 200\n");
    // It has stopped: nobody writes in it any more.
    assert!(pack(&log, IfHidden::PackIt).unwrap().is_some());
}

/// The log, for a server that starts once there is a copy beside it in the folder. None when the log is gone: the copy is over.
fn opened_during_the_copy(log: &Path, folder: &Path) -> Option<File> {
    let start = Instant::now();
    while log.exists() {
        assert!(start.elapsed() < Duration::from_secs(20), "no copy has begun");
        if fs::read_dir(folder).unwrap().count() > 1 {
            return File::options().append(true).open(log).ok();
        }
    }
    None
}

/// Whether the server had opened its log before the copy was over: a busy computer may leave it aside for too long.
fn stays_when_it_is_opened_meanwhile(keeps_it_open: bool) -> bool {
    let folder = TestFolder::new(&format!("logs-meanwhile-{keeps_it_open}"));
    let whole = text(1).repeat(80);
    let log = write_log(&folder, "access.log", &whole, 10);
    let (path, place) = (log.clone(), folder.to_path_buf());
    let (says, is_there) = channel();
    let server = thread::spawn(move || {
        says.send(()).unwrap();
        let Some(mut own_log) = opened_during_the_copy(&path, &place) else {
            return false;
        };
        if keeps_it_open {
            thread::sleep(Duration::from_secs(5));
        }
        own_log.write_all(b"GET /today 200\n").unwrap();
        true
    });
    is_there.recv().unwrap();
    let packed = pack(&log, IfHidden::PackIt).unwrap();
    if !server.join().unwrap() {
        return false;
    }
    assert!(packed.is_none(), "{keeps_it_open}");
    assert_eq!(folder.names(), ["access.log"]);
    assert!(fs::read(&log).unwrap() == [&whole[..], b"GET /today 200\n"].concat());
    true
}

/// A server that starts while its log is compressed: whether it keeps it open, or opens it for each line.
#[test]
fn breaking_a_log_opened_meanwhile_stays() {
    const MOST_TRIES: usize = 20;
    for keeps_it_open in [true, false] {
        let mut tries = (0..MOST_TRIES).map(|_| stays_when_it_is_opened_meanwhile(keeps_it_open));
        assert!(tries.any(|was_opened| was_opened), "the server never came in time");
    }
}

/// `/proc` as Linux shows it: a folder for each process, with a link to each file that it has open.
#[cfg(unix)]
#[test]
fn breaking_what_the_system_hides_is_not_taken_for_nobody() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = TestFolder::new("logs-holders");
    let log = folder.write("access.log", b"GET / 200\n");
    for process in ["1", "20", "300"] {
        folder.write(&format!("proc/{process}/status"), b"");
        fs::create_dir(folder.join("proc").join(process).join("fd")).unwrap();
    }
    folder.write("proc/uptime", b"");
    let holders = || holders_among(&folder.join("proc"), &log).unwrap();
    assert_eq!(holders(), Holders::Nobody);

    let hidden = folder.join("proc/1/fd");
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o000)).unwrap();
    let is_administrator = fs::read_dir(&hidden).is_ok();
    let expected = if is_administrator { Holders::Nobody } else { Holders::PerhapsHidden };
    assert_eq!(holders(), expected);
    symlink(&log, folder.join("proc/300/fd/4")).unwrap();
    assert_eq!(holders(), Holders::Somebody);
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o700)).unwrap();
}

/// `logs.rs` is copied in other programs, that have no `--no-server`: the advice is of this one alone.
#[test]
fn derived_the_advice_is_given_by_the_program_that_has_the_option() {
    let hidden = io::Error::new(ErrorKind::ResourceBusy, "shop.log: a server may have it open");
    let expected = "shop.log: a server may have it open: use sudo, or add --no-server if nothing writes in this folder";
    assert_eq!(with_advice(hidden).to_string(), expected);
    let full = with_advice(ErrorKind::StorageFull.into()).to_string();
    assert!(!full.contains(NO_SERVER), "{full}");
    assert!(!include_str!("logs.rs").contains(NO_SERVER));
}

#[test]
fn neutral_recent_logs_and_compressed_ones_are_left_alone() {
    let folder = TestFolder::new("logs-neutral");
    write_log(&folder, "today.log", b"", 0);
    write_log(&folder, "older.log.zst", b"", 30);
    write_log(&folder, "cut.log.zst.0123456789abcdef.unfinished", b"", 30);
    // What `logrotate` compressed would only grow, and this is no log.
    write_log(&folder, "access.log.2.gz", b"", 30);
    write_log(&folder, "README", b"", 30);
    let old = ["access.log.1", "error_log", "shop.log-20261127"]
        .map(|name| write_log(&folder, name, b"", 30));
    assert_eq!(old_logs(&folder, a_week_ago()).unwrap(), old);
}

/// A list of products went away with the old logs, because of the three letters in its name.
#[test]
fn breaking_a_file_that_only_looks_like_a_log_stays() {
    let folder = TestFolder::new("logs-names");
    // The last two were written by somebody, and went away too.
    for name in [
        "catalog.csv",
        "logo.png",
        "login.html",
        "blog.txt",
        "log-viewer.js",
        "Logic.pro",
        "change-log.txt",
        "captain log.txt",
    ] {
        write_log(&folder, name, b"", 30);
    }
    let mut logs = [
        "Error.LOG",
        "access.log-20261127",
        "app.2026-11-27.log",
        "mail.log.2026-11-27_10",
        "nightly_log",
        "shop.log.01234567890123456789.old",
        "syslog.1",
    ]
    .map(|name| write_log(&folder, name, b"", 30));
    logs.sort();
    assert_eq!(old_logs(&folder, a_week_ago()).unwrap(), logs);
}

/// A round stopped between two names leaves the log under the second one: the next night packs it.
#[test]
fn derived_the_other_name_of_a_log_is_that_of_a_log() {
    let folder = TestFolder::new("logs-aside");
    let log = write_log(&folder, "access.log", &text(1), 10);
    let aside = SetAside::new(&log).unwrap().unwrap();
    assert_eq!(old_logs(&folder, a_week_ago()).unwrap(), [aside.path.as_path()]);
    drop(aside);
    assert_eq!(folder.names(), ["access.log"]);
}

/// A program that only says `OK`: the second night went away as if it were a copy of the first.
#[test]
fn neutral_two_nights_that_say_the_same_are_two_logs() {
    let folder = TestFolder::new("logs-same-words");
    for days_ago in [12, 11, 10] {
        let log = write_log(&folder, "backup.log", b"OK\n", days_ago);
        pack(&log, IfHidden::PackIt).unwrap().unwrap();
    }
    let packed = ["backup.log.2.zst", "backup.log.3.zst", "backup.log.zst"];
    assert_eq!(folder.names(), packed);
    let dates: Vec<SystemTime> = ["backup.log.zst", "backup.log.2.zst", "backup.log.3.zst"]
        .map(|name| fs::metadata(folder.join(name)).unwrap().modified().unwrap())
        .to_vec();
    assert!(dates.is_sorted() && dates[0] < dates[2]);
}

/// The copy was whole, and the power failed before the log went.
#[test]
fn inverse_a_night_cut_short_is_done_again_without_a_second_copy() {
    let folder = TestFolder::new("logs-inverse");
    let written = SystemTime::now() - ONE_DAY * 10;
    let log = write_log_at(&folder, "access.log", &text(1), written);
    pack(&log, IfHidden::PackIt).unwrap();
    write_log_at(&folder, "access.log", &text(1), written);
    let packed = pack(&log, IfHidden::PackIt).unwrap().unwrap();
    assert_eq!(packed.path, folder.join("access.log.zst"));
    assert_eq!(folder.names(), ["access.log.zst"]);
}

/// The power failed between the copy and the end of the log, that had its other name then: the next night made a second copy of it.
#[test]
fn inverse_a_night_cut_at_the_very_end_makes_no_second_copy() {
    let folder = TestFolder::new("logs-inverse-aside");
    let written = SystemTime::now() - ONE_DAY * 10;
    let log = write_log_at(&folder, "access.log", &text(1), written);
    pack(&log, IfHidden::PackIt).unwrap();
    let aside = write_log_at(&folder, "access.log.01234567890123456789.old", &text(1), written);
    let packed = pack(&aside, IfHidden::PackIt).unwrap().unwrap();
    assert_eq!(packed.path, folder.join("access.log.zst"));
    assert_eq!(folder.names(), ["access.log.zst"]);
    // The log of another week, under its other name, is another log.
    let aside = write_log_at(&folder, "access.log.01234567890123456789.old", &text(2), written);
    pack(&aside, IfHidden::PackIt).unwrap().unwrap();
    assert_eq!(folder.names(), ["access.log.2.zst", "access.log.zst"]);
}

/// The one of last night lasts until the next one: each took the other name of a log for an old log.
#[cfg(unix)]
#[test]
fn breaking_two_rounds_never_work_in_one_folder() {
    let folder = TestFolder::new("logs-one-round");
    let first = wait_for_the_other_round(&folder).unwrap();
    thread::scope(|scope| {
        let second = scope.spawn(|| wait_for_the_other_round(&folder).unwrap().is_some());
        thread::sleep(Duration::from_millis(200));
        assert!(!second.is_finished(), "it did not wait");
        drop(first);
        assert!(second.join().unwrap());
    });
    assert_eq!(folder.names(), Vec::<String>::new(), "the lock leaves nothing");
}

/// The second round had its list before the first one packed what is in it, and said `No such file or directory` for each log.
#[test]
fn neutral_a_log_that_another_round_has_packed_is_no_error() {
    let folder = TestFolder::new("logs-two-rounds");
    let logs: Vec<_> = (0..40)
        .map(|number| write_log(&folder, &format!("shop-{number}.log"), &text(number), 10))
        .collect();
    assert!(pack(&folder.join("never.log"), IfHidden::LeaveIt).unwrap().is_none());
    thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                for log in old_logs(&folder, a_week_ago()).unwrap() {
                    pack(&log, IfHidden::PackIt).unwrap();
                }
            });
        }
    });
    // Two rounds that read the same log each see the other one, and may leave it for the next night.
    for log in old_logs(&folder, a_week_ago()).unwrap() {
        pack(&log, IfHidden::PackIt).unwrap().unwrap();
    }
    assert_eq!(folder.names().len(), logs.len());
    for number in 0..40 {
        assert!(opened(&folder, &format!("shop-{number}.log.zst")) == text(number));
    }
}

/// Two rounds go on together on Windows. What one has taken from the other is no error, and everything else is still one.
#[test]
fn neutral_what_another_round_has_taken_is_nothing_to_do() {
    let after =
        |kind: ErrorKind| unless_taken::<()>(Err(kind.into())).map_err(|error| error.kind());
    assert_eq!(unless_taken(Ok(5)).unwrap(), Some(5));
    assert_eq!(after(ErrorKind::NotFound), Ok(None));
    assert_eq!(after(ErrorKind::AlreadyExists), Ok(None));
    assert_eq!(after(ErrorKind::PermissionDenied), Err(ErrorKind::PermissionDenied));

    let held_alone = io::Error::from_raw_os_error(32); // on Windows; another number elsewhere
    assert_eq!(is_held_alone(&held_alone), cfg!(windows));
}

/// A log that goes between the list of the folder and the question of its date.
#[test]
fn neutral_a_folder_is_listed_while_another_round_empties_it() {
    let folder = TestFolder::new("logs-listed");
    let logs: Vec<_> = (0..200).map(|number| folder.join(format!("{number}.log"))).collect();
    thread::scope(|scope| {
        let emptying = scope.spawn(|| {
            for _ in 0..20 {
                for log in &logs {
                    fs::write(log, b"OK\n").unwrap();
                }
                for log in &logs {
                    fs::remove_file(log).unwrap();
                }
            }
        });
        while !emptying.is_finished() {
            old_logs(&folder, SystemTime::now()).unwrap();
        }
    });
}

#[test]
fn derived_several_rounds_at_once_leave_one_copy() {
    let folder = TestFolder::new("logs-rounds");
    let whole = text(1).repeat(10);
    let log = write_log(&folder, "access.log", &whole, 10);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| pack(&log, IfHidden::PackIt));
        }
    });
    // Each may have seen the others at work, and left it for the next night.
    if folder.names() == ["access.log"] {
        pack(&log, IfHidden::PackIt).unwrap().unwrap();
    }
    assert_eq!(folder.names(), ["access.log.zst"]);
    assert!(opened(&folder, "access.log.zst") == whole);
}

#[test]
fn derived_the_copy_keeps_the_date_of_the_log() {
    let folder = TestFolder::new("logs-derived");
    let log = write_log(&folder, "access.log", &text(1), 10);
    let date = fs::metadata(&log).unwrap().modified().unwrap();
    let packed = pack(&log, IfHidden::PackIt).unwrap().unwrap();
    assert_eq!(fs::metadata(packed.path).unwrap().modified().unwrap(), date);
}
