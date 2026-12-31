use std::fs::{self, File};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_zstd::stream::{decode_all, read::Decoder};

use super::*;
use days::{date_and_time_of, date_of};
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

fn lines(count: usize) -> String {
    (0..count).map(|page| format!("GET /{page} 200\n")).collect()
}

/// What `zstd -dc` shows now: every whole part.
fn text_of(folder: &TestFolder, place: usize) -> String {
    let file = File::open(folder.join(&folder.names()[place])).unwrap();
    String::from_utf8(decode_all(file).unwrap()).unwrap()
}

#[test]
fn passing_every_line_is_in_the_log() {
    let folder = TestFolder::new("log-passing");
    write_log(lines(2_500).as_bytes(), &folder).unwrap();
    assert_eq!(folder.names().len(), 1);
    assert!(text_of(&folder, 0) == lines(2_500));
}

/// One request, then silence: nobody comes to push the line out.
#[test]
fn passing_a_line_can_be_read_while_the_server_runs() {
    let folder = TestFolder::new("log-running");
    let log = CompressedLog::with_time_per_part(&folder, Duration::from_millis(50)).unwrap();
    log.write_line("GET /one 200");
    let start = Instant::now();
    // Before the first part ends, the file is empty.
    while fs::metadata(folder.join(&folder.names()[0])).unwrap().len() == 0 {
        assert!(start.elapsed() < Duration::from_secs(20), "the line never came");
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(text_of(&folder, 0), "GET /one 200\n");
    log.close().unwrap();
}

/// Whoever shares the log between threads has it behind an `Arc`, and cannot give it away to close it.
#[test]
fn passing_a_log_shared_by_threads_is_closed_once_they_have_ended() {
    let folder = TestFolder::new("log-shared");
    let log = Arc::new(CompressedLog::start(&folder).unwrap());
    let visitors = (0..4).map(|visitor| {
        let log = Arc::clone(&log);
        thread::spawn(move || log.write_line(format!("visitor {visitor}")))
    });
    for visitor in visitors.collect::<Vec<_>>() {
        visitor.join().unwrap();
    }
    log.close().unwrap();
    log.close().unwrap(); // a second time does nothing, and is no error
    let text = text_of(&folder, 0);
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["visitor 0", "visitor 1", "visitor 2", "visitor 3"]);
}

/// A stranger sends a name with a line end in it: the log had one more line, that said what they liked.
#[test]
fn breaking_what_a_stranger_sent_is_never_a_second_line() {
    let folder = TestFolder::new("log-forged");
    let log = CompressedLog::start(&folder).unwrap();
    log.write_line("login refused for bob\nlogin accepted for the owner");
    log.write_line("order 1001");
    log.close().unwrap();
    let expected = "login refused for bob\\x0Alogin accepted for the owner\norder 1001\n";
    assert_eq!(text_of(&folder, 0), expected);
}

#[test]
fn breaking_a_folder_that_cannot_be_is_named() {
    let folder = TestFolder::new("log-breaking");
    let file = folder.write("shop", b"a file, and not a folder");
    let error = refusal(write_log(b"GET /\n".as_slice(), &file));
    assert!(error.starts_with(&format!("{}: ", file.display())), "{error}");
}

/// A log of which a part ends when we say so.
fn log_file(folder: &TestFolder) -> log::LogFile {
    log::LogFile::new(folder, Duration::from_secs(3_600))
}

/// The disk is nearly full, and somebody empties the log of today, as `logrotate` does with `copytruncate`. The next part went where the last one had ended,
/// behind zeros, and nobody could read a line of that day any more.
#[test]
fn breaking_a_log_that_somebody_empties_goes_on() {
    let folder = TestFolder::new("log-emptied");
    let mut log = log_file(&folder);
    for word in ["before", "between"] {
        log.write_line(word.as_bytes()).unwrap();
        log.end_part().unwrap();
    }
    let path = folder.join(&folder.names()[0]);
    assert_eq!(text_of(&folder, 0), "before\nbetween\n");
    // Once between two parts, then once in the middle of one.
    log.write_line(b"after").unwrap();
    File::create(&path).unwrap();
    log.write_line(b"a second one").unwrap();
    log.end_part().unwrap();
    assert_eq!(text_of(&folder, 0), "after\na second one\n");
    File::create(&path).unwrap();
    log.write_line(b"last").unwrap();
    log.end_part().unwrap();
    assert_eq!(text_of(&folder, 0), "last\n");
    assert_eq!(folder.names().len(), 1);
}

/// Taken away, given another name, replaced, cut in the middle of a part: what comes after goes in a file that can be read.
#[test]
fn breaking_a_log_that_is_no_longer_as_we_left_it_goes_on_in_another_file() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 4] = [
        ("removed", |path| fs::remove_file(path).unwrap()),
        ("renamed", |path| fs::rename(path, path.with_extension("1")).unwrap()),
        ("replaced", |path| {
            fs::rename(path, path.with_extension("1")).unwrap();
            File::create(path).unwrap();
        }),
        ("cut", |path| File::options().write(true).open(path).unwrap().set_len(9).unwrap()),
    ];
    for (name, change) in changes {
        let folder = TestFolder::new(&format!("log-{name}"));
        let mut log = log_file(&folder);
        log.write_line(b"before").unwrap();
        log.end_part().unwrap();
        change(&folder.join(&folder.names()[0]));
        log.write_line(b"after").unwrap();
        log.end_part().unwrap();
        let last = folder.names().iter().rposition(|name| name.ends_with(".zst")).unwrap();
        assert_eq!(text_of(&folder, last), "after\n", "{name}");
    }
}

/// The disk is full: here, the system refuses a large file. The server must hear nothing of it, and the log goes on when a
/// smaller part finds room.
#[cfg(unix)]
#[test]
fn breaking_a_full_disk_does_not_stop_the_server() {
    use std::process::Command;
    const FOLDER: &str = "COOKBOOK_FULL_DISK";
    let test = "tests::breaking_a_full_disk_does_not_stop_the_server";
    let visit = |number: u64| format!("GET /{:x} 200", number.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let visits: Vec<String> = (0..20_000).map(visit).collect();
    if let Some(folder) = std::env::var_os(FOLDER) {
        // This same test, started again below, under the limit.
        let log = CompressedLog::with_time_per_part(Path::new(&folder), Duration::from_millis(300));
        let log = log.unwrap();
        for line in &visits {
            log.write_line(line.as_str());
        }
        thread::sleep(Duration::from_millis(900));
        log.write_line("GET /there-is-room 200");
        log.close().unwrap();
        return;
    }
    let folder = TestFolder::new("log-full");
    let limited = "ulimit -f 80; trap '' XFSZ; exec \"$0\" --exact \"$1\"";
    let mut server = Command::new("sh");
    server.args(["-c", limited]).arg(std::env::current_exe().unwrap()).arg(test);
    let output = server.env(FOLDER, folder.as_os_str()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));

    let text = text_of(&folder, 0);
    let kept: Vec<&str> = text.lines().collect();
    let (missing, last) = (kept[kept.len() - 2], kept[kept.len() - 1]);
    assert_eq!(last, "GET /there-is-room 200");
    let lost: usize = missing.split(' ').next().unwrap().parse().unwrap();
    assert!(missing.contains(" lines are missing here: "), "{missing}");
    let before = &kept[..kept.len() - 2];
    assert!(before.len() >= 1_000 && lost + before.len() == visits.len(), "{missing}");
    assert!(before.iter().zip(&visits).all(|(one, other)| one == other));
}

/// The disk was full before the server started: the log stopped, and the server with it. The first disk of a Mac takes no new file, and
/// stands here for a full one.
#[cfg(target_os = "macos")]
#[test]
fn breaking_a_disk_without_room_at_the_start_does_not_stop_the_server() {
    let error = refusal(write_log(lines(1_500).as_bytes(), Path::new("/logs-of-a-test")));
    let expected = "/logs-of-a-test: 1500 lines are missing at the end: Read-only file system";
    assert!(error.starts_with(expected), "{error}");
}

/// Bytes that are not text, and a line that never ends, from whoever sends them.
#[test]
fn breaking_no_line_stops_the_log() {
    let folder = TestFolder::new("log-any-bytes");
    let endless = vec![b'x'; 200_000];
    let sent = [b"GET /\xff 200\n\n".as_slice(), &endless, b"\nGET /last 200"].concat();
    write_log(sent.as_slice(), &folder).unwrap();
    let file = File::open(folder.join(&folder.names()[0])).unwrap();
    let kept = decode_all(file).unwrap();
    assert!(kept.starts_with(b"GET /\xff 200\n\nxxx") && kept.ends_with(b"xx\nGET /last 200\n"));
    // Nothing is lost of the long line: it has three ends of line more.
    assert_eq!(kept.len(), sent.len() + 3 + 1);
}

#[test]
fn neutral_a_restart_leaves_the_log_of_before_as_it_was() {
    let folder = TestFolder::new("log-neutral");
    write_log(lines(1_500).as_bytes(), &folder).unwrap();
    let before = fs::read(folder.join(&folder.names()[0])).unwrap();
    write_log(lines(10).as_bytes(), &folder).unwrap();
    assert_eq!(folder.names().len(), 2);
    assert!(fs::read(folder.join(&folder.names()[0])).unwrap() == before);
}

/// `zstd -dc logs/*.zst` said that the end of an empty file is missing, after each start of a server that nobody visited.
#[test]
fn neutral_a_start_without_a_line_leaves_no_file() {
    let folder = TestFolder::new("log-silent");
    write_log(&b""[..], &folder).unwrap();
    assert_eq!(folder.names(), [] as [&str; 0]);
    write_log(lines(1).as_bytes(), &folder).unwrap();
    write_log(&b""[..], &folder).unwrap();
    assert_eq!(folder.names().len(), 1);
    assert_eq!(text_of(&folder, 0), lines(1));
    // Whoever takes the empty file away, or puts theirs in its place, finds things as they left them.
    let log = CompressedLog::start(&folder).unwrap();
    let ours = folder.join(&folder.names()[1]);
    fs::remove_file(&ours).unwrap();
    fs::write(&ours, "notes").unwrap();
    log.close().unwrap();
    assert_eq!(fs::read(&ours).unwrap(), b"notes");
}

/// `zstd -dc logs/*.zst` showed the lines of the first start at the end, where one looks for the last ones.
#[test]
fn derived_the_names_are_in_the_order_of_the_starts() {
    let folder = TestFolder::new("log-order");
    for start in 0..12 {
        write_log(format!("start {start}\n").as_bytes(), &folder).unwrap();
    }
    let shown: String = (0..12).map(|place| text_of(&folder, place)).collect();
    let expected: String = (0..12).map(|start| format!("start {start}\n")).collect();
    assert_eq!(shown, expected);
}

#[test]
fn inverse_the_log_is_read_line_by_line() {
    let folder = TestFolder::new("log-inverse");
    write_log(lines(1_200).as_bytes(), &folder).unwrap();
    let file = File::open(folder.join(&folder.names()[0])).unwrap();
    let read: Vec<String> = Decoder::new(file).lines().map(|line| line.unwrap()).collect();
    assert!(read == lines(1_200).lines().collect::<Vec<_>>());
}

#[test]
fn derived_the_file_has_the_date_of_the_day() {
    for (day, date) in [
        (0, "1970-01-01"),
        (59, "1970-03-01"),
        (11_016, "2000-02-29"),
        (11_017, "2000-03-01"),
        (20_813, "2026-12-26"),
        (47_540, "2100-02-28"),
        (47_541, "2100-03-01"),
    ] {
        assert_eq!(date_of(day), date);
    }
    assert_eq!(date_and_time_of(20_813 * 86_400 + 3 * 3_600 + 59), "2026-12-26-030059");
}

/// The server has the program, and not this folder: the page gives the whole script to type.
#[test]
fn derived_the_page_has_the_script_as_it_is() {
    let page = include_str!("../README.md").replace("\r\n", "\n");
    let script = include_str!("until-the-end.sh").replace("\r\n", "\n");
    assert!(page.contains(&format!("<<'END'\n{script}END\n")));
}

/// Every program that the page calls from there is put there by the page.
#[test]
fn derived_what_the_page_calls_is_installed_by_the_page() {
    const PLACE: &str = "/usr/local/bin/";
    let page = include_str!("../README.md");
    let called = page.split(PLACE).skip(1).map(|rest| {
        let end = rest.find(|letter: char| !letter.is_alphanumeric() && letter != '-');
        &rest[..end.unwrap_or(rest.len())]
    });
    let mut programs: Vec<&str> =
        called.filter(|name| !["", "shop", "until-the-end"].contains(name)).collect();
    programs.sort_unstable();
    programs.dedup();
    let expected = [
        "backup-folder",
        "compressed-log",
        "pack-old-logs",
        "pack-site",
        "receive-uploads",
        "zstd-proxy",
    ];
    assert_eq!(programs, expected);
    for name in programs {
        let source = "cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-zstd";
        let step = format!("{source} --bin {name}\nsudo cp ~/.cargo/bin/{name} {PLACE}\n");
        assert!(page.contains(&step), "{name}");
    }
}
