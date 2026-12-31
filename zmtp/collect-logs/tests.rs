use std::fs::{self, File};
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use collector::Has;
use intruder::{Intruder, Moment, Reports, Stage, at_each_moment};
use link::{Line, Link, Report};
use sender::Here;

const PATIENCE: Duration = Duration::from_secs(20);

struct Office {
    stage: Stage,
    address: String,
    reports: Reports,
}

fn quick(report: Report) -> Line {
    Line { longest_silence: Duration::from_secs(1), ..collector::line(report) }
}

fn quiet() -> Line {
    quick(Arc::new(|_| {}))
}

fn office(machines: &[&str]) -> Office {
    let stage = Stage::with_keys_of(machines).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (report, reports) = Reports::new();
    let (keys, folder) = (stage.keys(), stage.file("all-logs"));
    thread::spawn(move || {
        collector::serve(&quick(report), &listener, &keys, &folder)
            .map_err(|error| eprintln!("{error}"))
    });
    Office { stage, address, reports }
}

fn at(path: &Path) -> Log {
    let mut log = Log::at(path).unwrap();
    log.time_between_looks = Duration::from_millis(10);
    log.time_for_the_last_lines = Duration::from_millis(300);
    log
}

impl Office {
    /// A sender on a thread, that calls again when the line ends. It says each time that all is there.
    fn send(&self, machine: &str, log: &Path) -> Receiver<u64> {
        self.send_by(&self.address, machine, log)
    }

    fn send_by(&self, address: &str, machine: &str, log: &Path) -> Receiver<u64> {
        self.follow(address, machine, at(log))
    }

    fn follow(&self, address: &str, machine: &str, mut log: Log) -> Receiver<u64> {
        let (sender, seen) = channel();
        let (address, key) = (address.to_owned(), self.stage.key_of(machine));
        thread::spawn(move || {
            while key.exists() {
                let see = |bytes| sender.send(bytes).unwrap_or_default();
                let _the_line_ended = sender::send(&quiet(), &address, &key, &mut log, see);
                thread::sleep(Duration::from_millis(20));
            }
        });
        seen
    }

    fn collected(&self, machine: &str, log: &Path) -> String {
        let name = Log::at(log).unwrap().name;
        fs::read_to_string(self.stage.file("all-logs").join(machine).join(name)).unwrap_or_default()
    }

    fn wait_for(&self, machine: &str, log: &Path, expected: &str) {
        let started = Instant::now();
        while self.collected(machine, log) != expected {
            assert!(started.elapsed() < PATIENCE, "{:?}", self.collected(machine, log));
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn call(&self, machine: &str) -> Link {
        quiet().call(&self.address, &self.stage.key_of(machine)).unwrap()
    }
}

/// Offers a piece of the log `access.log`, as a sender does, and gives how many bytes are there then.
fn offer(link: &mut Link, what: &[u8], position: u64, piece: &[u8]) -> u64 {
    link.say(&[what, b"access.log", &position.to_le_bytes(), piece]).unwrap();
    let has = link.hear().unwrap().unwrap();
    u64::from_le_bytes(has[0].as_slice().try_into().unwrap())
}

fn add(log: &Path, text: &str) {
    let mut log = File::options().create(true).append(true).open(log).unwrap();
    log.write_all(text.as_bytes()).unwrap();
}

/// What `logrotate` does with `copytruncate`: the server goes on writing in the same file.
fn copy_and_empty(log: &Path, copy: &Path) {
    fs::copy(log, copy).unwrap();
    File::options().write(true).open(log).unwrap().set_len(0).unwrap();
}

#[test]
fn passing_a_log_arrives_whole_and_goes_on() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    let text: String = (0..40_000).map(|number| format!("visit number {number}\n")).collect();
    fs::write(&log, &text).unwrap();
    let seen = office.send("web-1", &log);
    assert_eq!(seen.recv_timeout(PATIENCE).unwrap(), text.len() as u64);
    add(&log, "one more\n");
    office.wait_for("web-1", &log, &format!("{text}one more\n"));
}

/// At midnight the log is renamed, and a new one begins. The old one still gets a line or two.
#[test]
fn passing_the_night_when_the_log_is_renamed_loses_nothing() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    add(&log, "monday 1\n");
    let mut followed = at(&log);
    // A computer that does much else may take a second to write the late line.
    followed.time_for_the_last_lines = Duration::from_secs(3);
    let a_quiet_evening = followed.time_for_the_last_lines + Duration::from_millis(100);
    let seen = office.follow(&office.address, "web-1", followed);
    seen.recv_timeout(PATIENCE).unwrap();
    thread::sleep(a_quiet_evening);
    let renamed = office.stage.file("access.log.1");
    fs::rename(&log, &renamed).unwrap();
    add(&log, "tuesday 1\n");
    thread::sleep(Duration::from_millis(100));
    add(&renamed, "monday 2, a little late\n");
    office.wait_for("web-1", &log, "monday 1\nmonday 2, a little late\ntuesday 1\n");
    add(&log, "tuesday 2\n");
    let all = "monday 1\nmonday 2, a little late\ntuesday 1\ntuesday 2\n";
    office.wait_for("web-1", &log, all);
}

/// A server ends a long download an hour after midnight, and writes it in the log of yesterday. It is not at the collector, and we say so.
#[test]
fn breaking_a_line_that_comes_too_late_is_told() {
    let office = office(&["web-1"]);
    let path = office.stage.file("access.log");
    add(&path, "monday\n");
    let (report, reports) = Reports::new();
    let (address, key, mut log) = (office.address.clone(), office.stage.key_of("web-1"), at(&path));
    thread::spawn(move || {
        sender::send(&quick(report), &address, &key, &mut log, |_| {}).map_err(|_| ())
    });
    office.wait_for("web-1", &path, "monday\n");
    let old = office.stage.file("access.log.1");
    fs::rename(&path, &old).unwrap();
    add(&path, "tuesday\n");
    office.wait_for("web-1", &path, "monday\ntuesday\n");
    add(&old, "the film\n");
    let reported = reports.next_with("bytes came").unwrap();
    assert_eq!(reported, "bytes came at the end of the old log too late to be sent");
    add(&path, "tuesday 2\n");
    office.wait_for("web-1", &path, "monday\ntuesday\ntuesday 2\n");
    assert_eq!(reports.already_with("bytes came"), None); // once
}

/// The other way of `logrotate`: the log is copied, then emptied, and grows again. It may be longer than before when the sender looks.
#[test]
fn passing_a_log_that_is_copied_and_emptied_loses_nothing() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    add(&log, "monday 1\n");
    let seen = office.send("web-1", &log);
    seen.recv_timeout(PATIENCE).unwrap();
    add(&log, "monday 2, that nobody sent yet\n");
    copy_and_empty(&log, &office.stage.file("access.log.1"));
    let tuesday: String = (0..50).map(|visit| format!("tuesday {visit}\n")).collect();
    add(&log, &tuesday);
    let monday = "monday 1\nmonday 2, that nobody sent yet\n";
    office.wait_for("web-1", &log, &format!("{monday}{tuesday}"));
    add(&log, "one more\n");
    office.wait_for("web-1", &log, &format!("{monday}{tuesday}one more\n"));
}

/// The log is emptied and written again just after the look, and it is longer than before at once.
#[test]
fn passing_a_log_that_is_emptied_under_our_eyes_gives_nothing_wrong() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let path = stage.file("access.log");
    add(&path, "monday 1\n");
    let mut log = at(&path);
    let has = Has::beginning_of(&mut File::open(&path).unwrap()).unwrap();
    add(&path, "monday 2\n");
    let mut here = Here::now(&mut log, &has).unwrap();
    assert_eq!(here.rest_of_the_current(&has).unwrap(), b"monday 2\n");
    let mut here = Here::now(&mut log, &has).unwrap();
    copy_and_empty(&path, &stage.file("access.log.1"));
    add(&path, "tuesday, a line that is longer than all of monday\n");
    assert_eq!(here.rest_of_the_current(&has).unwrap(), b"");
    // At the next look, monday is where it was copied.
    let mut here = Here::now(&mut log, &has).unwrap();
    assert_eq!(here.rest_of_the_current(&has).unwrap(), b"monday 2\n");
}

/// The collector was off for the night, and has nothing yet when it answers. The sender knows how the log began.
#[test]
fn passing_a_night_before_the_first_call_loses_nothing() {
    for is_renamed in [true, false] {
        let office = office(&["web-1"]);
        let path = office.stage.file("access.log");
        add(&path, "monday\n");
        let mut log = at(&path);
        let old = office.stage.file("access.log.1");
        if is_renamed {
            fs::rename(&path, &old).unwrap();
        } else {
            copy_and_empty(&path, &old);
        }
        add(&path, "tuesday\n");
        let (address, key) = (office.address.clone(), office.stage.key_of("web-1"));
        thread::spawn(move || {
            sender::send(&quiet(), &address, &key, &mut log, |_| {}).map_err(|_| ())
        });
        office.wait_for("web-1", &path, "monday\ntuesday\n");
    }
}

/// Somebody empties the log by hand, without a copy.
#[test]
fn passing_a_log_that_was_emptied_goes_on_from_its_new_start() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    add(&log, "before, a long line\n");
    let seen = office.send("web-1", &log);
    seen.recv_timeout(PATIENCE).unwrap();
    File::options().write(true).open(&log).unwrap().set_len(0).unwrap();
    add(&log, "after\n");
    office.wait_for("web-1", &log, "before, a long line\nafter\n");
}

/// The whole demonstration, that the page shows.
#[test]
fn breaking_somebody_on_the_cable_reads_nothing_and_changes_nothing() {
    let changed = "a message was changed on the way, or is not from the other end";
    assert_eq!(
        demo::play().unwrap(),
        [
            "the collector has: 10:01 ana is in",
            "somebody holds the cable, and looks for \"ana is\": nothing",
            &format!("they change a message: the line ends, {changed}"),
            "they send one twice: the line ends, a message came twice",
            "they take one away: the line ends, a message was taken on the way",
            &format!("they send one of their own: the line ends, {changed}"),
            "they call with a key of their own: not let in, this is not the key of web-1",
            "the sender called again each time, and the collector has:",
            "10:01 ana is in",
            "10:02 ana opens the safe",
            "10:04 ana closes the safe",
            "10:05 ana is out",
            "10:07 the light is off",
        ]
    );
}

/// Somebody strikes at each moment, through a night where the log is renamed and one where it is emptied: each line is there, once.
#[test]
fn breaking_no_moment_is_good_to_take_a_line_away() {
    let story = |moment: Moment| {
        let office = office(&["web-1"]);
        let log = office.stage.file("access.log");
        add(&log, "monday 1\n");
        let intruder = Intruder::who_waits_for(office.address.parse().unwrap(), moment).unwrap();
        let _seen = office.send_by(&intruder.address, "web-1", &log);
        thread::sleep(Duration::from_millis(30));
        add(&log, "monday 2\n");
        fs::rename(&log, office.stage.file("access.log.1")).unwrap();
        add(&log, "tuesday 1\n");
        thread::sleep(Duration::from_millis(30));
        add(&log, "tuesday 2\n");
        // The log of tuesday is there before that of wednesday begins.
        let two_days = "monday 1\nmonday 2\ntuesday 1\ntuesday 2\n";
        fs::rename(office.stage.file("access.log.1"), office.stage.file("access.log.2")).unwrap();
        copy_and_empty(&log, &office.stage.file("access.log.1"));
        add(&log, "wednesday, a line that is longer than all of tuesday\n");
        let all = format!("{two_days}wednesday, a line that is longer than all of tuesday\n");
        office.wait_for("web-1", &log, &all);
    };
    at_each_moment(24, story);
}

#[test]
fn breaking_a_path_that_leaves_the_folder_ends_the_line() {
    let office = office(&["web-1"]);
    for name in ["../../passwords", "/etc/passwords", "a//b", "a/./b", "", "C:\\passwords", "a\nb"]
    {
        let mut link = office.call("web-1");
        link.say(&[b"same file", name.as_bytes(), &[0; 8], b"x"]).unwrap();
        let reason = format!("{name:?}: this path would leave the folder");
        let reported = office.reports.next_with("web-1 is gone").unwrap();
        assert_eq!(reported, format!("web-1 is gone: {reason}"));
        assert_eq!(
            link.hear().unwrap_err().to_string(),
            format!("the other end says no: {reason}")
        );
    }
}

#[test]
fn breaking_two_collectors_do_not_share_a_folder() {
    let stage = Stage::with_keys_of(&["web-1"]).unwrap();
    let folder = stage.file("all-logs");
    fs::create_dir_all(&folder).unwrap();
    let _first = whole_file::hold(&folder.join("collector")).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let refused = collector::serve(&quiet(), &listener, &stage.keys(), &folder);
    assert!(refused.unwrap_err().to_string().ends_with("another program holds it"));
}

/// Whoever may write in the folder puts links there: we would make a file where they want one, or write in one of theirs.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_log_ends_the_line() {
    let office = office(&["web-1"]);
    let folder = office.stage.file("all-logs/web-1");
    let elsewhere = office.stage.file("elsewhere");
    fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(&elsewhere, folder.join("access.log")).unwrap();
    let mut link = office.call("web-1");
    link.say(&[b"same file", b"access.log", &[0; 8], b"monday\n"]).unwrap();
    let log = folder.join("access.log");
    let reason = format!("{}: a link is in the place of this file", log.display());
    let reported = office.reports.next_with("web-1 is gone").unwrap();
    assert_eq!(reported, format!("web-1 is gone: {reason}"));
    let refused = link.hear().unwrap_err().to_string();
    assert_eq!(refused, format!("the other end says no: {reason}"));
    assert!(!elsewhere.exists());
}

#[cfg(unix)]
#[test]
fn breaking_the_other_accounts_do_not_read_the_logs() {
    use std::os::unix::fs::PermissionsExt;
    let office = office(&["web-1"]);
    offer(&mut office.call("web-1"), b"same file", 0, b"10.0.0.7 looked at /salaries\n");
    let mode = fs::metadata(office.stage.file("all-logs")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

/// Somebody copied the disk of web-1 to make web-2, with its key.
#[test]
fn breaking_two_machines_with_one_key_do_not_mix_their_lines() {
    let office = office(&["web-1"]);
    let (mut first, mut second) = (office.call("web-1"), office.call("web-1"));
    assert_eq!(offer(&mut first, b"same file", 0, b"of the first\n"), 13);
    second.say(&[b"same file", b"access.log", &[0; 8], b""]).unwrap();
    let reason = "access.log: another sender with this key sends it already";
    assert_eq!(second.hear().unwrap_err().to_string(), format!("the other end says no: {reason}"));
    first.hang_up().unwrap();
    let mut after = office.call("web-1");
    assert_eq!(offer(&mut after, b"same file", 13, b"later\n"), 19);
}

/// A disk that takes `Access.log` for `access.log` gives the same place to both.
#[test]
fn breaking_two_logs_in_one_place_are_refused() {
    let office = office(&["web-1"]);
    let mut link = office.call("web-1");
    offer(&mut link, b"same file", 0, b"one\n");
    let starts = office.stage.file("all-logs/.starts/web-1/access.log");
    let text = fs::read_to_string(&starts).unwrap();
    fs::write(&starts, text.replace("access.log", "Access.log")).unwrap();
    link.say(&[b"same file", b"access.log", &4_u64.to_le_bytes(), b"two\n"]).unwrap();
    let refused = link.hear().unwrap_err().to_string();
    assert!(refused.ends_with("access.log: here is already the log Access.log"), "{refused}");
}

#[test]
fn breaking_a_log_that_is_not_there_is_told() {
    let office = office(&["web-1"]);
    let mut log = at(&office.stage.file("acess.log"));
    let ended =
        sender::send(&quiet(), &office.address, &office.stage.key_of("web-1"), &mut log, |_| {});
    assert!(ended.unwrap_err().to_string().contains("acess.log: "));
    let folder = Log::at(&office.stage.folder).err().unwrap().to_string();
    assert!(folder.ends_with(": this is a folder: give one log"), "{folder}");
}

/// The sender was off when its first log was renamed: nobody but the disk has that one, and it has to be said.
#[test]
fn breaking_older_logs_that_nobody_has_are_named() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    for (name, text) in [("access.log.2", "monday\n"), ("access.log.1", "tuesday\n")] {
        fs::write(office.stage.file(name), text).unwrap();
        thread::sleep(Duration::from_millis(20)); // so that one is older
    }
    fs::write(&log, "wednesday\n").unwrap();
    let reported = || {
        let (report, reports) = Reports::new();
        let (key, address) = (office.stage.key_of("web-1"), office.address.clone());
        let mut followed = at(&log);
        let (sender, seen) = channel();
        thread::spawn(move || {
            let see = |bytes| sender.send(bytes).unwrap_or_default();
            sender::send(&quick(report), &address, &key, &mut followed, see).map_err(|_| ())
        });
        seen.recv_timeout(PATIENCE).unwrap();
        reports
    };
    let older = "access.log.2, access.log.1 stay here";
    assert_eq!(
        reported().next_with("nothing of it").unwrap(),
        format!("nothing of it is there yet, and this begins with it: {older}")
    );
    office.wait_for("web-1", &log, "wednesday\n");
}

fn names_of(versions: &[PathBuf]) -> Vec<String> {
    let name = |path: &PathBuf| path.file_name().unwrap().to_string_lossy().into_owned();
    versions.iter().map(name).collect()
}

/// The download of last night ends at one in the morning, and its line goes in the log of yesterday: by its time, this one was the newest, and all of it left a
/// second time.
#[test]
fn breaking_a_late_line_does_not_change_the_order_of_the_days() {
    let days = [
        vec!["app.log.10", "app.log.2", "app.log.1"],
        vec!["app.log-20261227", "app.log-20261230", "app.log-20270102"],
        vec!["app.log.2026-12-30", "app.log.2027-01-02"],
        vec!["app.log-20261230-1798588800", "app.log-20261230-1798592400"],
    ];
    for expected in days {
        let stage = Stage::with_keys_of(&[]).unwrap();
        let log = stage.file("app.log");
        // Each is made on its day. The oldest has the last line, and those that are compressed are no longer read.
        for name in expected.iter().chain(expected.iter().rev()) {
            add(&stage.file(name), "a line\n");
            thread::sleep(Duration::from_millis(15));
        }
        for packed in ["app.log.3.gz", "app.log-20261201.zst"] {
            fs::write(stage.file(packed), "").unwrap();
        }
        fs::write(&log, "today\n").unwrap();
        let found = names_of(&sender::versions(&log).unwrap());
        assert_eq!(found, [&expected[..], &["app.log"]].concat());
    }
}

/// Some programs give the 1 to the first log that there was, and the 2 to the next one: the collector was away for two nights, and all the lines of the second
/// one stayed behind without a word. A disk that does not say when a file was made cannot tell: then the sender names the log that stays.
#[test]
fn passing_numbers_that_go_up_are_followed_or_the_log_that_stays_is_named() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    add(&log, "monday\n");
    let name = Log::at(&log).unwrap().name;
    let mut link = office.call("web-1");
    link.say(&[b"same file", name.as_bytes(), &0_u64.to_le_bytes(), b"monday\n"]).unwrap();
    link.hear().unwrap().unwrap();
    link.hang_up().unwrap();
    for (renamed, next) in [("access.log.1", "tuesday\n"), ("access.log.2", "wednesday\n")] {
        thread::sleep(Duration::from_millis(20));
        fs::rename(&log, office.stage.file(renamed)).unwrap();
        add(&log, next);
    }
    // Windows may give a new file the date of the one that had its name just before. It depends on the disk, so the disk is asked.
    let made = |name: &str| fs::metadata(office.stage.file(name)).unwrap().created().ok();
    let says_when_it_was_made = made("access.log.1")
        .zip(made("access.log.2"))
        .is_some_and(|(monday, tuesday)| monday < tuesday);

    let (report, reports) = Reports::new();
    let (address, key, mut log_again) =
        (office.address.clone(), office.stage.key_of("web-1"), at(&log));
    thread::spawn(move || {
        sender::send(&quick(report), &address, &key, &mut log_again, |_| {}).map_err(|_| ())
    });
    if says_when_it_was_made {
        office.wait_for("web-1", &log, "monday\ntuesday\nwednesday\n");
        assert_eq!(reports.already_with("stays here"), None);
    } else {
        let told = reports.next_with("the collector goes on").unwrap();
        let stays = "access.log.1, and this was written after it: access.log.2 stays here";
        assert_eq!(told, format!("the collector goes on from {stays}"));
    }
}

/// The folder was copied to a new computer, the first name first: there, the log of today was made before those of the other days, and the server goes on in
/// it. After the next night, the numbers go down as before, and nothing is sent twice.
#[test]
fn neutral_a_folder_that_was_copied_keeps_its_order() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = |name: &str| stage.file(name);
    for name in ["app.log", "app.log.1", "app.log.2"] {
        fs::write(file(name), "a line\n").unwrap();
        thread::sleep(Duration::from_millis(15));
    }
    add(&file("app.log"), "written on the new one\n");
    for (name, next) in
        [("app.log.2", "app.log.3"), ("app.log.1", "app.log.2"), ("app.log", "app.log.1")]
    {
        fs::rename(file(name), file(next)).unwrap();
    }
    fs::write(file("app.log"), "today\n").unwrap();
    let found = names_of(&sender::versions(&file("app.log")).unwrap());
    assert_eq!(found, ["app.log.3", "app.log.2", "app.log.1", "app.log"]);
}

/// The numbers go down, and somebody wrote in the log of the day before, after the sender had left it: nobody but the disk has this line.
#[test]
fn breaking_a_log_that_was_written_after_the_one_of_the_collector_is_named() {
    let stays = |sent_first: &str, expected: &str| {
        let office = office(&["web-1"]);
        let log = office.stage.file("access.log");
        for (name, text) in [("access.log.2", "monday\n"), ("access.log.1", "tuesday\n")] {
            add(&office.stage.file(name), text);
            thread::sleep(Duration::from_millis(20));
        }
        add(&log, "wednesday\n");
        thread::sleep(Duration::from_millis(20));
        add(&office.stage.file("access.log.2"), "monday, very late\n");
        let name = Log::at(&log).unwrap().name;
        let mut link = office.call("web-1");
        let nothing = 0_u64.to_le_bytes();
        link.say(&[b"same file", name.as_bytes(), &nothing, sent_first.as_bytes()]).unwrap();
        link.hear().unwrap().unwrap();
        link.hang_up().unwrap();
        let (report, reports) = Reports::new();
        let (address, key, mut followed) =
            (office.address.clone(), office.stage.key_of("web-1"), at(&log));
        thread::spawn(move || {
            sender::send(&quick(report), &address, &key, &mut followed, |_| {}).map_err(|_| ())
        });
        let first_words = expected.split_once(':').unwrap().0;
        assert_eq!(reports.next_with(first_words).unwrap(), expected);
        office.wait_for("web-1", &log, &format!("{sent_first}wednesday\n"));
    };
    stays(
        "tuesday\n",
        "the collector goes on from access.log.1, and this was written after it: access.log.2 stays here",
    );
    // The one where it was is no longer here at all: compressed too early, or removed.
    stays(
        "sunday\n",
        "the one before is no longer here: on to this one, and access.log.2, access.log.1 stay here",
    );
}

/// A day that is written before its year tells no order by its digits, and neither does `.old`: the time of the last line says it, as before.
#[test]
fn neutral_names_that_say_no_order_go_by_their_time() {
    let days = [["app.log-31122026", "app.log-01012027"], ["app.log.old", "app.log.1"]];
    for expected in days {
        let stage = Stage::with_keys_of(&[]).unwrap();
        for name in expected {
            fs::write(stage.file(name), "a line\n").unwrap();
            thread::sleep(Duration::from_millis(15));
        }
        let log = stage.file("app.log");
        fs::write(&log, "today\n").unwrap();
        let found = names_of(&sender::versions(&log).unwrap());
        assert_eq!(found, [&expected[..], &["app.log"]].concat());
    }
}

/// Three nights, then somebody packs, renames, empties or removes what was collected. The note said a start that was beyond the end of the new file: the lines
/// of the day were written again until the disk was full.
#[test]
fn breaking_a_collected_log_that_is_taken_away_is_begun_again_once() {
    type Hand = fn(&Path);
    let hands: [Hand; 3] = [
        |log| fs::rename(log, log.with_extension("kept")).unwrap(),
        |log| fs::remove_file(log).unwrap(),
        |log| File::options().write(true).open(log).unwrap().set_len(0).unwrap(),
    ];
    for hand in hands {
        let office = office(&["web-1"]);
        let log = office.stage.file("access.log");
        fs::write(&log, "").unwrap();
        let seen = office.send("web-1", &log);
        let mut expected = String::new();
        for night in 1..=3 {
            let lines = format!("night {night}: a line of the log\n").repeat(200 / night);
            add(&log, &lines);
            expected += &lines;
            office.wait_for("web-1", &log, &expected);
            while seen.recv_timeout(PATIENCE).unwrap() != lines.len() as u64 {}
            if night < 3 {
                fs::rename(&log, office.stage.file(&format!("access.log-2026122{night}"))).unwrap();
            }
        }
        let name = Log::at(&log).unwrap().name;
        hand(&office.stage.file("all-logs").join("web-1").join(name));
        add(&log, "the line of the morning\n");
        // The log of the present day comes again, whole, and once.
        let today = fs::read_to_string(&log).unwrap();
        office.wait_for("web-1", &log, &today);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(office.collected("web-1", &log), today);
    }
}

/// A collector whose disk forgets what it is given: whoever sends says so, and does not send the same lines for ever.
#[test]
fn breaking_a_collector_that_keeps_nothing_is_told() {
    let stage = Stage::with_keys_of(&["web-1"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (count_of_pieces, pieces) = channel();
    let keys = stage.keys();
    thread::spawn(move || {
        quiet().serve(&listener, &keys, move |_, link: &mut Link| {
            while let Some(message) = link.hear()? {
                if !message[3].is_empty() {
                    count_of_pieces.send(()).ok();
                }
                link.say(&[&0_u64.to_le_bytes()[..], b""])?;
            }
            Ok::<(), Box<dyn Error>>(())
        })
    });
    let log = stage.file("access.log");
    fs::write(&log, "a line\n").unwrap();
    let ended = sender::send(&quiet(), &address, &stage.key_of("web-1"), &mut at(&log), |_| ());
    let why = ended.unwrap_err().to_string();
    assert!(
        why.ends_with("the collector does not keep what it is given: look at its disk"),
        "{why}"
    );
    assert_eq!(pieces.try_iter().count(), 3);
}

#[test]
fn neutral_a_piece_that_does_not_follow_is_left_out() {
    let office = office(&["web-1"]);
    let mut link = office.call("web-1");
    let mut offer = |position, piece| offer(&mut link, b"same file", position, piece);
    assert_eq!(offer(0, b""), 0);
    assert!(!office.stage.file("all-logs/web-1").exists()); // who only asks leaves nothing
    assert_eq!(offer(0, b"one\n"), 4);
    assert_eq!(offer(0, b"one\n"), 4); // sent again: the answer was lost
    assert_eq!(offer(9, b"three\n"), 4);
    assert_eq!(offer(u64::MAX, b"three\n"), 4);
    assert_eq!(offer(4, b"two\n"), 8);
    let collected = office.stage.file("all-logs/web-1/access.log");
    assert_eq!(fs::read_to_string(collected).unwrap(), "one\ntwo\n");
}

/// The sender was off for two nights: it finds the file where it stopped, then those that came after.
#[test]
fn inverse_a_sender_that_starts_again_finds_where_it_was() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    let name = Log::at(&log).unwrap().name;
    let mut link = office.call("web-1");
    link.say(&[b"same file", name.as_bytes(), &[0; 8], b"monday 1\n"]).unwrap();
    link.hear().unwrap();
    link.hang_up().unwrap();
    for (name, text) in [
        ("access.log.2", "monday 1\nmonday 2\n"),
        ("access.log.1", "tuesday\n"),
        ("access.log", "wednesday\n"),
    ] {
        fs::write(office.stage.file(name), text).unwrap();
        thread::sleep(Duration::from_millis(20)); // the files are told apart by their time
    }
    fs::write(office.stage.file("access.log.3.gz"), "not to be read").unwrap();
    let _seen = office.send("web-1", &log);
    office.wait_for("web-1", &log, "monday 1\nmonday 2\ntuesday\nwednesday\n");
}

/// The power went between the note of a new file and its first line.
#[test]
fn inverse_a_new_file_without_a_line_did_not_begin() {
    let office = office(&["web-1"]);
    let mut link = office.call("web-1");
    let mut offer = |what: &[u8], position, piece: &[u8]| offer(&mut link, what, position, piece);
    offer(b"same file", 0, b"monday\n");
    let starts = office.stage.file("all-logs/.starts/web-1/access.log");
    assert_eq!(fs::read_to_string(&starts).unwrap(), "access.log\n0 0");
    fs::write(&starts, "access.log\n0 7").unwrap();
    assert_eq!(offer(b"same file", 0, b""), 7);
    assert_eq!(offer(b"next file", 7, b"tuesday\n"), 8);
    assert_eq!(fs::read_to_string(starts).unwrap(), "access.log\n0 7");
    assert_eq!(offer(b"next file", 8, b"wednesday\n"), 10);
    let collected = office.stage.file("all-logs/web-1/access.log");
    assert_eq!(fs::read_to_string(collected).unwrap(), "monday\ntuesday\nwednesday\n");
}

#[test]
fn derived_the_older_files_are_read_in_the_order_of_their_time() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let names = ["access.log-3", "access.log_1", "access.log.old", "access.log-2", "access.log"];
    let start = std::time::SystemTime::now();
    // `access.log.errors` is another log of the same program, and not an older one.
    let others = ["access.logic", "other.log", "access.log.errors", "access.log-ssl"];
    for (age, name) in (0..).zip(names).chain(others.map(|name| (9, name))) {
        let file = File::create(stage.file(name)).unwrap();
        file.set_modified(start + Duration::from_secs(age)).unwrap();
    }
    let versions = sender::versions(&stage.file("access.log")).unwrap();
    assert_eq!(versions, names.map(|name| stage.file(name)));
}

/// A copy of the logs gives the same time to all of them.
#[test]
fn derived_older_files_of_one_time_are_read_in_the_order_of_their_names() {
    for names in [
        ["access.log.10", "access.log.2", "access.log.1", "access.log"],
        ["access.log-20261209", "access.log-20261210", "access.log-20261211", "access.log"],
    ] {
        let stage = Stage::with_keys_of(&[]).unwrap();
        let now = std::time::SystemTime::now();
        for name in names {
            File::create(stage.file(name)).unwrap().set_modified(now).unwrap();
        }
        let versions = sender::versions(&stage.file("access.log")).unwrap();
        assert_eq!(versions, names.map(|name| stage.file(name)));
    }
}

/// Every log of some servers begins with the same line, that does not tell them apart: the number of the file does. Windows gives a new log
/// the moment when the one before was made, and that does not.
#[test]
fn derived_logs_that_begin_alike_are_not_taken_for_one_another() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let [path, one, two] =
        ["access.log", "access.log.1", "access.log.2"].map(|name| stage.file(name));
    let first_line = "#Fields: time path\n";
    add(&one, &format!("{first_line}sunday\n"));
    add(&path, first_line);
    let mut log = at(&path);
    let has = Has::beginning_of(&mut File::open(&path).unwrap()).unwrap();
    assert_eq!(Here::now(&mut log, &has).unwrap().rest_of_the_current(&has).unwrap(), b"");
    fs::rename(&one, &two).unwrap();
    add(&path, "monday\n");
    fs::rename(&path, &one).unwrap();
    add(&path, &format!("{first_line}tuesday\n"));
    assert_eq!(Here::now(&mut log, &has).unwrap().rest_of_the_current(&has).unwrap(), b"monday\n");
}

/// Sunday is all there, and monday comes next. The logs are renamed just after the look: `access.log` is that of tuesday now.
#[test]
fn derived_no_day_is_jumped_over_when_the_logs_are_renamed_under_our_eyes() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let [path, one, two] =
        ["access.log", "access.log.1", "access.log.2"].map(|name| stage.file(name));
    add(&path, "sunday\n");
    let mut log = at(&path);
    let has = Has::beginning_of(&mut File::open(&path).unwrap()).unwrap();
    fs::rename(&path, &one).unwrap();
    add(&path, "monday\n");
    let here = Here::now(&mut log, &has).unwrap();
    fs::rename(&one, &two).unwrap();
    fs::rename(&path, &one).unwrap();
    add(&path, "tuesday\n");
    assert_eq!(here.first_piece_of_the_next(&mut log, &has).unwrap(), None);
    let here = Here::now(&mut log, &has).unwrap();
    assert_eq!(here.first_piece_of_the_next(&mut log, &has).unwrap(), Some(b"monday\n".to_vec()));
}

/// The same long error is in the log of both days, at the same place: the end of what the collector has is the same, and the start is not.
#[test]
fn derived_logs_with_the_same_long_line_are_not_taken_for_one_another() {
    let office = office(&["web-1"]);
    let log = office.stage.file("access.log");
    let long = "x".repeat(2 * collector::LARGEST_PIECE_BYTES);
    let [monday, tuesday] = ["mon", "tue"].map(|day| format!("{day} starts\n{long}\n{day} ends\n"));
    add(&log, &monday);
    let seen = office.send("web-1", &log);
    seen.recv_timeout(PATIENCE).unwrap();
    fs::rename(&log, office.stage.file("access.log.1")).unwrap();
    add(&log, &tuesday);
    let started = Instant::now();
    while office.collected("web-1", &log).len() < monday.len() + tuesday.len() {
        assert!(started.elapsed() < PATIENCE);
        thread::sleep(Duration::from_millis(10));
    }
    thread::sleep(Duration::from_millis(200));
    assert!(office.collected("web-1", &log) == format!("{monday}{tuesday}"));
}

/// `access.log` of two sites, and the same path on two machines: four logs.
#[test]
fn derived_each_log_of_each_machine_has_a_file_of_its_own() {
    let office = office(&["web-1", "web-2"]);
    let logs = ["nginx/access.log", "apache 2/access.log"].map(|name| office.stage.file(name));
    for log in &logs {
        fs::create_dir(log.parent().unwrap()).unwrap();
        fs::write(log, format!("{}\n", log.display())).unwrap();
        for machine in ["web-1", "web-2"] {
            office.send(machine, log).recv_timeout(PATIENCE).unwrap();
        }
    }
    for log in &logs {
        for machine in ["web-1", "web-2"] {
            assert_eq!(office.collected(machine, log), format!("{}\n", log.display()));
        }
    }
}

#[test]
fn derived_the_name_of_a_log_is_its_whole_path() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    fs::create_dir(stage.file("nginx")).unwrap();
    let name = |path: PathBuf| Log::at(&path).unwrap().name;
    let plain = name(stage.file("access.log"));
    assert!(plain.ends_with("/access.log") && !plain.starts_with('/'), "{plain}");
    // The same place, said in another way.
    let back = name(stage.file("nginx/../access.log"));
    if cfg!(windows) {
        assert_eq!(back, plain);
    } else {
        // The folder may be behind a link, that `..` makes us follow.
        let folder = fs::canonicalize(&stage.folder).unwrap();
        assert_eq!(back, name(folder.join("access.log")));
        let odd = name(PathBuf::from("/var/log/50%: a\\b.log"));
        assert_eq!(odd, "var/log/50%25%3A a%5Cb.log");
    }
}
