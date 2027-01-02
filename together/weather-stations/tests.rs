use std::fs;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bitcoin2050_private_line::CallError;

use super::*;
use crate::batch::{COLUMNS, batches_in, pack, path_of, unpack};
use crate::office::NotKept;
use crate::station::{Minute, Sent, keep_until_sent, measure_and_write, turn_after};

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

const NOON: i64 = 1_767_268_800_000;
const TIME_OF_A_BATCH_MS: i64 = 60_000;
const MEASURES_PER_BATCH: usize = 60;

/// A station that has measured, and an office that listens. The folder is removed at the end.
struct Valley {
    folder: PathBuf,
    station: Station,
}

impl Valley {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("weather-stations-{}-{test}", std::process::id()));
        for name in ["stations", "waiting", "measures"] {
            fs::create_dir_all(folder.join(name)).unwrap();
        }
        for name in ["office", "stations/hill-1", "stranger"] {
            new_key_files(folder.join(name)).unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let own_key = folder.join("office.secret");
        let stations = PeopleInFolder::new(folder.join("stations")).unwrap();
        let door =
            Arc::new(Door::new(PURPOSE, OwnKey::from_file(&own_key).unwrap(), stations).unwrap());
        let office = Office::in_folder(&folder.join("measures"));
        thread::spawn(move || {
            serve(&listener, &door, move |_, station| {
                let _ = station.and_then(|station| office.take_batches(station)); // the test looks at the files
            })
        });
        let station = Station {
            address,
            caller: Caller::new(
                PURPOSE,
                OwnKey::from_file(folder.join("stations/hill-1.secret")).unwrap(),
            ),
            office: read_person(folder.join("office.public")).unwrap(),
            folder: folder.join("waiting"),
        };
        Self { folder, station }
    }

    fn office_folder(&self) -> PathBuf {
        self.folder.join("measures/hill-1")
    }

    /// `count` batches, one after the other from noon on, which wait to be sent.
    fn measure(&self, count: i64) -> Vec<Measure> {
        let batches: Vec<Vec<Measure>> = (0..count).map(batch).collect();
        for batch in &batches {
            keep_until_sent(&self.station.folder, batch).unwrap();
        }
        batches.concat()
    }

    fn send(&self) -> Result<Sent, String> {
        self.station.send_waiting().map_err(|error| error.to_string())
    }

    fn waiting(&self) -> usize {
        batches_in(&self.station.folder).unwrap().len()
    }

    /// The table of the office, and the moments without a measure.
    fn table(&self) -> (String, Vec<String>) {
        let mut table = Vec::new();
        let missing = show(&self.office_folder(), &mut table).unwrap();
        assert_eq!(missing.damaged, Vec::<String>::new());
        (String::from_utf8(table).unwrap(), missing.holes)
    }
}

impl Drop for Valley {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// The clock of a station is late by a millisecond or two, now and then.
fn batch(number: i64) -> Vec<Measure> {
    let first = NOON + number * TIME_OF_A_BATCH_MS;
    let times = (first..first + TIME_OF_A_BATCH_MS).step_by(1_000);
    times.map(|time| measure(time + (time - NOON) / 1_000 % 7 % 3)).collect()
}

fn table_of(measures: &[Measure]) -> String {
    let lines = measures.iter().map(|measure| measure.map(|value| value.to_string()).join(","));
    [COLUMNS.join(",")].into_iter().chain(lines).map(|line| line + "\n").collect()
}

#[test]
fn passing_what_waited_arrives_in_order_and_leaves_the_station() {
    let valley = Valley::new("passing");
    let measures = valley.measure(12);
    assert_eq!(valley.send(), Ok(Sent { kept: 12, refused: 0 }));
    assert_eq!(valley.table(), (table_of(&measures), Vec::new()));
    assert_eq!(fs::read_dir(&valley.station.folder).unwrap().count(), 0);
}

#[test]
fn breaking_without_an_office_everything_stays_at_the_station() {
    let mut valley = Valley::new("alone");
    valley.measure(3);
    // An address that was free a moment ago: nobody listens there.
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    valley.station.address = nobody.to_string();
    let refusal = valley.send().unwrap_err();
    assert_eq!(refusal, format!("{nobody}: connection refused"));
    assert_eq!(valley.waiting(), 3);
}

/// Somebody makes up measures, with a key of their own. A station that was stolen is struck off the same way.
#[test]
fn breaking_measures_from_a_stranger_or_a_stolen_station_are_refused() {
    let mut valley = Valley::new("stranger");
    valley.measure(2);
    let caller =
        Caller::new(PURPOSE, OwnKey::from_file(valley.folder.join("stranger.secret")).unwrap());
    let hill = std::mem::replace(&mut valley.station.caller, caller);
    assert_eq!(valley.send(), Err(CallError::Refused.to_string()));
    valley.station.caller = hill;
    fs::remove_file(valley.folder.join("stations/hill-1.public")).unwrap();
    assert_eq!(valley.send(), Err(CallError::Refused.to_string()));
    assert_eq!(valley.waiting(), 2);
    assert!(!valley.office_folder().exists());
}

/// Another program answers at the address of the office: it gets no measure.
#[test]
fn breaking_a_false_office_gets_nothing() {
    let mut valley = Valley::new("false");
    valley.measure(1);
    valley.station.office.key = read_person(valley.folder.join("stranger.public")).unwrap().key;
    let refusal = valley.send().unwrap_err();
    assert!(refusal.starts_with("another key answers, "), "{refusal}");
    assert_eq!(valley.waiting(), 1);
}

#[test]
fn breaking_a_damaged_batch_is_put_aside_and_the_others_go_on() {
    let valley = Valley::new("damaged");
    let measures = valley.measure(3);
    let damaged = path_of(&valley.station.folder, NOON, &pack(&batch(0)));
    let mut bytes = fs::read(&damaged).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&damaged, bytes).unwrap();
    assert_eq!(valley.send(), Ok(Sent { kept: 2, refused: 1 }));
    assert_eq!(valley.table().0, table_of(&measures[MEASURES_PER_BATCH..]));
    assert!(damaged.with_extension("refused").exists());
    // It waits for somebody to look at it, and is not sent again.
    assert_eq!(valley.send(), Ok(Sent { kept: 0, refused: 0 }));
}

/// One bit of an old batch, on the disk of the office: nothing at all was shown any more.
#[test]
fn breaking_a_batch_damaged_at_the_office_hides_no_other() {
    let valley = Valley::new("damaged-later");
    let measures = valley.measure(3);
    valley.send().unwrap();
    let (_, second) = batches_in(&valley.office_folder()).unwrap().remove(1);
    let mut bytes = fs::read(&second).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&second, bytes).unwrap();
    let mut table = Vec::new();
    let missing = show(&valley.office_folder(), &mut table).unwrap();
    let size = measures.len() / 3;
    let others = [&measures[..size], &measures[2 * size..]].concat();
    assert!(String::from_utf8(table).unwrap() == table_of(&others));
    assert_eq!((missing.holes.len(), missing.damaged.len()), (1, 1));
    let words = format!(
        "{}: this batch cannot be read: put a copy back, or move it away (",
        second.display()
    );
    assert!(missing.damaged[0].starts_with(&words), "{}", missing.damaged[0]);
}

/// The disk of the office is full for a night. The station keeps every batch, and sends them in the morning.
#[cfg(unix)]
#[test]
fn breaking_an_office_that_cannot_write_costs_no_measure() {
    use std::os::unix::fs::PermissionsExt;
    let valley = Valley::new("full");
    let measures = valley.measure(3);
    let folder = valley.folder.join("measures");
    let mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let refusal = valley.send().unwrap_err();
    mode(0o755);
    assert!(refusal.starts_with("the office cannot keep them now: "), "{refusal}");
    assert_eq!(valley.waiting(), 3);
    assert_eq!(valley.send(), Ok(Sent { kept: 3, refused: 0 }));
    assert_eq!(valley.table(), (table_of(&measures), Vec::new()));
}

#[test]
fn breaking_the_office_says_why_it_refuses() {
    let valley = Valley::new("refusals");
    let office = Office::in_folder(&valley.folder.join("measures"));
    let packed = pack(&batch(0));
    let message = |time: i64, batch: &[u8]| [&time.to_le_bytes()[..], batch].concat();
    let refusal = |message: &[u8]| match office.keep("hill-1", message).unwrap_err() {
        NotKept::NotGood(reason) => reason,
        NotKept::NotNow(reason) => panic!("{reason}"),
    };
    assert_eq!(refusal(b"short"), "this is no batch");
    let wrong_time = "this batch does not start at the time that it says";
    assert_eq!(refusal(&message(12, &packed)), wrong_time);
    assert_eq!(refusal(&message(NOON, &pack(&[]))), wrong_time);

    office.keep("hill-1", &message(NOON, &packed)).unwrap();
    assert_eq!(valley.table().0, table_of(&batch(0)));
}

/// A Raspberry Pi has no clock of its own: after each power cut, its time starts again from the same moment. Two minutes of two different days
/// then have one time, and the second one was written over the first.
#[test]
fn breaking_two_batches_of_one_time_are_both_kept() {
    let valley = Valley::new("one-time");
    let days =
        [100, 900].map(|wind| vec![[NOON, wind, 850, 101_325], [NOON + 1_000, wind, 850, 101_325]]);
    for day in &days {
        keep_until_sent(&valley.station.folder, day).unwrap();
        keep_until_sent(&valley.station.folder, day).unwrap(); // stopped in between, it writes the same one again
    }
    assert_eq!(valley.waiting(), 2);
    assert_eq!(valley.send(), Ok(Sent { kept: 2, refused: 0 }));
    let (table, _) = valley.table();
    for day in &days {
        for line in table_of(day).lines() {
            assert!(table.contains(line), "{line}: {table}");
        }
    }
    assert_eq!(table.lines().count(), 5);
}

/// Whoever may write in the folder of a station leads what it writes over a file of ours.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_folder_is_not_followed() {
    use std::os::unix::fs::symlink;
    let valley = Valley::new("links");
    let (letter, folder) = (valley.folder.join("letter"), &valley.station.folder);
    fs::write(&letter, "of ours").unwrap();
    symlink(&letter, folder.join("minute")).unwrap();
    let path = path_of(folder, NOON, &pack(&batch(0)));
    let mut unfinished = path.clone().into_os_string();
    unfinished.push(format!(".{}.unfinished", std::process::id()));
    symlink(&letter, unfinished).unwrap();
    let mut minute = Minute::open(folder).unwrap();
    for measure in batch(0) {
        minute.add(measure).unwrap();
    }
    assert_eq!(fs::read_to_string(&letter).unwrap(), "of ours");
    assert!(!path.is_symlink());
    assert_eq!(unpack(&fs::read(path).unwrap()).unwrap(), batch(0));
}

#[test]
fn breaking_two_programs_do_not_share_a_folder() {
    let valley = Valley::new("lock");
    let held = folder_for_us_alone(&valley.station.folder).unwrap();
    let refusal = folder_for_us_alone(&valley.station.folder).unwrap_err();
    assert!(refusal.ends_with("waiting: another program is using this folder"), "{refusal}");
    drop(held);
    folder_for_us_alone(&valley.station.folder).unwrap();
}

/// The office wrote the batch, and its answer was lost: the station sends it again.
#[test]
fn neutral_a_batch_sent_twice_is_kept_once() {
    let valley = Valley::new("neutral");
    let measures = valley.measure(2);
    valley.send().unwrap();
    valley.measure(2);
    assert_eq!(valley.send(), Ok(Sent { kept: 2, refused: 0 }));
    assert_eq!(valley.table().0, table_of(&measures));
    assert_eq!(valley.send(), Ok(Sent { kept: 0, refused: 0 }));
}

#[test]
fn inverse_every_number_comes_back() {
    let extremes = [[i64::MIN; 4], [i64::MAX; 4], [0, -1, 1, 0], [-1, i64::MAX, i64::MIN, 7]];
    assert_eq!(unpack(&pack(&extremes)).unwrap(), extremes);
    assert_eq!(unpack(&pack(&batch(3))).unwrap(), batch(3));
}

/// What the page of this recipe says. A computer wakes the program up to ten milliseconds late, each time another: these times cost the most.
#[test]
fn derived_a_day_of_measures_takes_little_room() {
    let day: Vec<Measure> = (0..24 * 3_600)
        .map(|second| NOON + second * 1_000)
        .map(|time| measure(time + trembling(time, 5) + 5))
        .collect();
    let packed: usize = day.chunks(MEASURES_PER_BATCH).map(|batch| pack(batch).len()).sum();
    let table = table_of(&day).len();
    println!("{packed} bytes instead of {table}");
    assert!((400_000..430_000).contains(&packed), "{packed} bytes");
    assert!((2_450_000..2_550_000).contains(&table), "{table} bytes");
}

/// A new version is installed at the thirty-fifth second, then the power fails in the middle of a measure.
#[test]
fn passing_a_station_that_starts_again_has_lost_no_measure() {
    let valley = Valley::new("again");
    let folder = &valley.station.folder;
    let measures = [batch(0), batch(1), batch(2)].concat();
    let mut minute = Minute::open(folder).unwrap();
    measures[..35].iter().for_each(|measure| minute.add(*measure).unwrap());
    drop(minute);
    let mut minute = Minute::open(folder).unwrap();
    assert_eq!(valley.waiting(), 1);
    measures[35..].iter().for_each(|measure| minute.add(*measure).unwrap());
    drop(minute);
    let mut left = fs::read(folder.join("minute")).unwrap();
    left.extend(b"half a measure");
    fs::write(folder.join("minute"), left).unwrap();
    drop(Minute::open(folder).unwrap());
    // 35 of the first time, twice 60, and the 25 that were left.
    assert_eq!(valley.send(), Ok(Sent { kept: 4, refused: 0 }));
    assert_eq!(valley.table(), (table_of(&measures), Vec::new()));
}

/// Stopped just after it had written a batch, that the office has already: the same one is written again, and kept once.
/// A memory card takes four seconds for a batch now and then: nothing was measured meanwhile, and the table had a hole.
#[test]
fn breaking_a_slow_disk_makes_no_hole_in_the_measures() {
    const TIME_OF_THE_DISK: Duration = Duration::from_secs(60);
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    let measure = |_time_ms: i64| {
        TAKEN.fetch_add(1, Ordering::Relaxed);
        batch(0).remove(0)
    };
    thread::spawn(move || measure_and_write(measure, |_| thread::sleep(TIME_OF_THE_DISK)));
    let started = Instant::now();
    while TAKEN.load(Ordering::Relaxed) < 2 {
        assert!(started.elapsed() < TIME_OF_THE_DISK / 3, "the second measure waits for the disk");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn neutral_a_station_that_stopped_after_a_batch_sends_it_again_as_it_was() {
    let valley = Valley::new("between");
    let folder = &valley.station.folder;
    let mut minute = Minute::open(folder).unwrap();
    batch(0)[..59].iter().for_each(|measure| minute.add(*measure).unwrap());
    let left = fs::read(folder.join("minute")).unwrap();
    minute.add(batch(0)[59]).unwrap();
    drop(minute);
    valley.send().unwrap();
    let last = batch(0)[59].map(i64::to_le_bytes).concat();
    fs::write(folder.join("minute"), [left, last].concat()).unwrap();
    drop(Minute::open(folder).unwrap());
    assert_eq!(valley.send(), Ok(Sent { kept: 1, refused: 0 }));
    assert_eq!(valley.table().0, table_of(&batch(0)));
}

/// The computer of the station sleeps for an hour: that is a hole of an hour, and not 3,600 measures of the same instant.
#[test]
fn derived_a_station_that_was_frozen_goes_on_from_now() {
    let start = Instant::now();
    let second = Duration::from_secs(1);
    assert_eq!(turn_after(start, start), start + second);
    let after_an_hour = start + 3_600 * second;
    let next = turn_after(start, after_an_hour);
    assert_eq!(next, after_an_hour);
    assert_eq!(turn_after(next, after_an_hour), after_an_hour + second);
}

#[test]
fn derived_a_moment_without_a_measure_is_told() {
    let valley = Valley::new("hole");
    for number in [0, 1, 4] {
        keep_until_sent(&valley.station.folder, &batch(number)).unwrap();
    }
    valley.send().unwrap();
    let (_, holes) = valley.table();
    let last = batch(1).last().unwrap()[0];
    let expected = format!("nothing for 121 s, from {last} to {}", batch(4)[0][0]);
    assert_eq!(holes, [expected]);
}

/// The next start finds what the power cut left, at the station and at the office, and leaves the good ones and the files of others.
#[test]
fn neutral_the_halves_that_a_power_cut_left_go_away_at_the_next_start() {
    let valley = Valley::new("halves");
    valley.measure(1);
    valley.send().unwrap();
    valley.measure(2);
    let names = |folder: &Path| -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    let (waiting, kept) = (&valley.station.folder, &valley.office_folder());
    for name in ["my.unfinished", "my.letter.unfinished"] {
        fs::write(waiting.join(name), "Dear Ben").unwrap();
    }
    let before = (names(waiting), names(kept));
    for folder in [waiting, kept] {
        fs::write(folder.join(format!("{NOON}-0f.batch.0f3c5a7e9b1d2468.unfinished")), "half")
            .unwrap();
    }
    let _held = folder_for_us_alone(waiting).unwrap();
    Office::in_folder(&valley.folder.join("measures")).remove_leftovers().unwrap();
    fs::remove_file(waiting.join("lock")).unwrap();
    assert_eq!((names(waiting), names(kept)), before);
}

/// Somebody put a link in the place of the lock, to a file that they would like to see empty.
#[cfg(unix)]
#[test]
fn breaking_a_lock_that_is_a_link_empties_no_file() {
    let valley = Valley::new("link");
    let accounts = valley.folder.join("accounts");
    fs::write(&accounts, "42").unwrap();
    std::os::unix::fs::symlink(&accounts, valley.station.folder.join("lock")).unwrap();
    let refusal = folder_for_us_alone(&valley.station.folder).unwrap_err();
    let words = "a link is in the place of this file";
    assert_eq!(refusal, format!("{}: {words}", valley.station.folder.display()));
    assert_eq!(fs::read_to_string(&accounts).unwrap(), "42");
}

/// A power cut left half a file beside the good ones.
#[test]
fn derived_half_a_batch_is_never_sent() {
    let valley = Valley::new("half");
    valley.measure(1);
    fs::write(valley.station.folder.join("5.batch.unfinished"), "half").unwrap();
    assert_eq!(valley.send(), Ok(Sent { kept: 1, refused: 0 }));
}

/// What a power cut leaves: the new size of the file, and zeros where the disk had no time to write. They left as 0.00 °C, with a good signature: for a cold
/// room, meat that has thawed.
#[test]
fn breaking_the_zeros_that_a_power_cut_left_are_no_measures() {
    let valley = Valley::new("zeros");
    let folder = &valley.station.folder;
    let minute_file = folder.join("minute");
    fs::write(&minute_file, [0; 96]).unwrap();
    drop(Minute::open(folder).unwrap());
    assert_eq!((valley.waiting(), fs::metadata(&minute_file).unwrap().len()), (0, 0));

    // A sector that was lost, between two that were written, and the end.
    let bytes_of = |measures: &[Measure]| -> Vec<u8> {
        measures.iter().flat_map(|measure| measure.map(i64::to_le_bytes).concat()).collect()
    };
    let measures = batch(0);
    let (first, last) = (&measures[..16], &measures[32..40]);
    let left = [bytes_of(first), vec![0; 512], bytes_of(last), vec![0; 100]].concat();
    fs::write(&minute_file, left).unwrap();
    let mut minute = Minute::open(folder).unwrap();
    for measure in batch(1) {
        minute.add(measure).unwrap();
    }
    assert_eq!(valley.send(), Ok(Sent { kept: 2, refused: 0 }));
    assert_eq!(valley.table().0, table_of(&[first, last, &batch(1)].concat()));
}

/// One file that a worn memory card no longer gives, and nothing left the station any more.
#[test]
fn breaking_a_batch_that_cannot_be_read_keeps_no_other_waiting() {
    let mut valley = Valley::new("unreadable");
    let measures = valley.measure(3);
    // A folder stands for it: it has the name of a batch, the oldest, and gives an error when it is read.
    let bad = valley.station.folder.join("0-aaaaaaaaaaaaaaaa.batch");
    fs::create_dir(&bad).unwrap();
    let refusal = valley.send().unwrap_err();
    let start = format!(
        "sent: 3, refused: 0, and this disk does not give all of them: {}: ",
        bad.display()
    );
    assert!(refusal.starts_with(&start), "{refusal}");
    assert_eq!(valley.table(), (table_of(&measures), Vec::new()));
    assert_eq!(valley.waiting(), 1);

    // Alone, it is worth no call: this one would fail.
    valley.station.address = "127.0.0.1:1".to_owned();
    let refusal = valley.send().unwrap_err();
    assert!(refusal.starts_with("sent: 0, refused: 0, and this disk"), "{refusal}");
    // The disk gives it again: it leaves as the others.
    fs::remove_dir(&bad).unwrap();
    assert_eq!(valley.send(), Ok(Sent { kept: 0, refused: 0 }));
}

/// Another thread starts programs, as the call does on a Mac to look at the rights of a key. For an instant, each of them has a copy of our files, the lock
/// too: the folder that we had just let go was said to be used by another program.
#[cfg(unix)]
#[test]
fn neutral_a_folder_that_was_let_go_is_free_while_programs_start() {
    let valley = Valley::new("starting");
    let refusals: Vec<String> = starting::while_programs_start(|| {
        (0..1_000).filter_map(|_| folder_for_us_alone(&valley.station.folder).err()).collect()
    });
    assert_eq!(refusals, Vec::<String>::new());
}
