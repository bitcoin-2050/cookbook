use std::cell::Cell;
use std::collections::HashMap;
use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::{fs, thread};

use bitcoin2050_p521_schnorr::PublicKey;
use bitcoin2050_p521_schnorr::derivation::ChildIndex;
use fleet::read_fleet;
use server::Came;

use super::*;

#[path = "listener_tests.rs"]
mod listener_tests;

const SENSOR_COUNT: u32 = 3;
const FALSE_SIGNATURE: &str = "this is not a signature of this message by this key";

/// All that `check` told.
#[derive(Debug, Default, PartialEq, Eq)]
struct Verdict {
    line_count: u64,
    /// The lines that are refused, counted from 1, and why.
    refused: Vec<(u64, String)>,
    /// The line, the sensor and the number.
    late: Vec<(u64, u32, u64)>,
    /// The sensor, the first number and the last.
    missing: Vec<(u32, u64, u64)>,
}

impl Verdict {
    fn add(&mut self, line: &Line<'_>) {
        self.line_count += 1;
        match line {
            Line::Good(reading) if reading.is_late => {
                self.late.push((self.line_count, reading.sensor, reading.number));
            }
            Line::Good(_) => {}
            Line::Refused(why) => self.refused.push((self.line_count, (*why).to_owned())),
        }
    }
}

/// A fleet of three sensors, removed at the end.
struct Fleet(PathBuf);

impl Fleet {
    fn new(name: &str) -> Self {
        let name = format!("signed-readings-{}-{name}", std::process::id());
        let fleet = Self(std::env::temp_dir().join(name));
        new_fleet(&fleet.0).unwrap();
        list_public_keys(&fleet.0, SENSOR_COUNT).unwrap();
        fleet
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn sensor(&self, sensor: u32) -> Sensor {
        let path = self.at(&format!("sensor-{sensor}.secret"));
        if !path.exists() {
            write_sensor_key(&self.0, sensor).unwrap();
        }
        let kept = self.at(&format!("next-{sensor}"));
        Sensor::start(sensor, read_secret_key(&path).unwrap(), &kept, Leaving::OneByOne).unwrap()
    }

    /// `count` lines, from the three sensors in turn.
    fn lines(&self, count: usize) -> Vec<String> {
        let mut sensors: Vec<Sensor> =
            (1..=SENSOR_COUNT).map(|sensor| self.sensor(sensor)).collect();
        let lines = (0..count).map(|second| {
            let reading = format!("at {second} s, 21.5 degrees");
            let sensor = &mut sensors[second % SENSOR_COUNT as usize];
            line_of(sensor, reading.as_bytes())
        });
        lines.collect()
    }

    fn check(&self, lines: &[String]) -> Verdict {
        self.check_after(lines, &mut LastNumbers::new())
    }

    fn check_after(&self, lines: &[String], last_numbers: &mut LastNumbers) -> Verdict {
        let known = last_numbers.clone();
        let mut verdict = Verdict::default();
        let add = |line: Line<'_>| {
            verdict.add(&line);
            Ok(())
        };
        check(lines.join("\n").as_bytes(), &self.keys(), last_numbers, add).unwrap();
        for (sensor, came) in &*last_numbers {
            let known = known.get(sensor).map_or(0, |known| known.last);
            let new = came.holes.iter().filter(|(first, _)| **first > known);
            verdict.missing.extend(new.map(|(first, last)| (*sensor, *first, *last)));
        }
        verdict
    }

    fn keys(&self) -> HashMap<u32, PublicKey> {
        read_public_keys(&self.at(SENSORS_FILE)).unwrap()
    }

    /// What the program answers for a file of these lines. The words after the file are other files of this folder.
    fn answer(&self, lines: &[String], others: &[&str]) -> Result<String, String> {
        fs::write(self.at("lines"), lines.join("\n")).unwrap();
        let files = [&[SENSORS_FILE, "lines"], others].concat();
        let files = files.iter().map(|name| self.at(name).into_os_string());
        let words: Vec<OsString> = std::iter::once("check".into()).chain(files).collect();
        run(&words).map_err(|error| error.to_string())
    }
}

fn lines_of(sensor: &mut Sensor, count: usize) -> Vec<String> {
    (0..count).map(|_| line_of(sensor, b"21.5")).collect()
}

/// The next line of a sensor, without its end.
fn line_of(sensor: &mut Sensor, reading: &[u8]) -> String {
    let line = String::from_utf8(sensor.sign(reading).unwrap()).unwrap();
    line.strip_suffix('\n').unwrap().to_owned()
}

impl Drop for Fleet {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_every_line_of_every_sensor_is_good() {
    let fleet = Fleet::new("passing");
    let verdict = fleet.check(&fleet.lines(2_500));
    assert_eq!(verdict, Verdict { line_count: 2_500, ..Verdict::default() });
}

#[test]
fn breaking_each_false_line_is_found_and_no_other() {
    let fleet = Fleet::new("breaking");
    let mut lines = fleet.lines(1_500);
    lines[4] = lines[4].replace("21.5", "91.5");
    lines[5] = lines[5].replacen("3 2 at", "2 2 at", 1); // the sensor 3 speaks for the 2
    lines[299] = "2 cut".to_owned();
    lines[300] = lines[300].replacen("1 ", "9 ", 1);
    lines[1_490] = lines[1_490].replace("21.5", "91.5"); // after the last whole batch
    lines[1_499].pop();
    let expected = [
        (5, FALSE_SIGNATURE),
        (6, FALSE_SIGNATURE),
        (300, "this is not a signed reading"),
        (301, "this sensor is not in the list"),
        (1_491, FALSE_SIGNATURE),
        (1_500, "this is not a signed reading"),
    ];
    let expected = expected.map(|(line, refusal)| (line, refusal.to_owned()));
    let verdict = fleet.check(&lines);
    assert_eq!(verdict.refused, expected);
    // What was refused never came. After the last line nothing does, and nobody can know yet.
    assert_eq!(
        verdict.missing,
        [(1, 101, 101), (2, 2, 2), (3, 2, 2), (3, 100, 100), (3, 497, 497)]
    );
}

/// Yesterday was calm. Somebody records it, and sends it again on the day of the flood.
#[test]
fn breaking_a_reading_that_comes_twice_is_refused() {
    let fleet = Fleet::new("replay");
    let lines = fleet.lines(6);
    let mut last_numbers = LastNumbers::new();
    assert_eq!(fleet.check_after(&lines, &mut last_numbers).refused, []);
    let again = fleet.check_after(&lines, &mut last_numbers);
    let expected: Vec<(u64, String)> = (1..=6)
        .zip([(1, 1), (1, 2), (1, 3), (2, 1), (2, 2), (2, 3)])
        .map(|(line, (number, sensor))| {
            (line, format!("number {number} of sensor {sensor} came already"))
        })
        .collect();
    assert_eq!(again.refused, expected);
}

/// Somebody takes the alarming lines out of what goes to the server.
#[test]
fn breaking_readings_that_never_came_are_named() {
    let fleet = Fleet::new("missing");
    let mut lines = fleet.lines(30);
    lines.drain(9..18);
    let verdict = fleet.check(&lines);
    assert_eq!(verdict.missing, [(1, 4, 6), (2, 4, 6), (3, 4, 6)]);
    let told = "sensor 1: numbers 4 to 6 never came\nsensor 2: numbers 4 to 6 never came\n\
         sensor 3: numbers 4 to 6 never came\n21 readings: 0 refused, 9 missing";
    assert_eq!(fleet.answer(&lines, &[]), Err(told.to_owned()));
}

/// Even if two sensors were given one key by mistake, a line says which of them measured, and when.
#[test]
fn breaking_the_sensor_and_the_number_are_signed_too() {
    let fleet = Fleet::new("number");
    let line = line_of(&mut fleet.sensor(1), b"21.5");
    let list = read_public_keys(&fleet.at(SENSORS_FILE)).unwrap();
    let keys = HashMap::from([(1, list[&1]), (2, list[&1])]);
    for forged in [line.replacen("1 1", "2 1", 1), line.replacen("1 1", "1 9", 1)] {
        let mut last_numbers = LastNumbers::new();
        let mut verdict = Verdict::default();
        let add = |line: Line<'_>| {
            verdict.add(&line);
            Ok(())
        };
        check(forged.as_bytes(), &keys, &mut last_numbers, add).unwrap();
        assert_eq!(verdict.refused, [(1, FALSE_SIGNATURE.to_owned())]);
        // A number that nobody signed is not kept: it would refuse the true ones.
        assert!(last_numbers.is_empty());
    }
}

/// Whoever stole a sensor has its key: it is out of the list, and `list` does not bring it back.
#[test]
fn breaking_a_stolen_sensor_is_no_longer_heard() {
    let fleet = Fleet::new("stolen");
    let lines = fleet.lines(3);
    forget(&fleet.0, 2).unwrap();
    for _ in 0..2 {
        let verdict = fleet.check(&lines);
        assert_eq!(verdict.refused, [(2, "this sensor is not in the list".to_owned())]);
        assert_eq!(list_public_keys(&fleet.0, 5).unwrap(), 4);
    }
    fs::remove_file(fleet.at("sensor-2.secret")).unwrap();
    let error = write_sensor_key(&fleet.0, 2).unwrap_err().to_string();
    assert_eq!(error, "sensor 2 was forgotten: take a number that never served");
}

#[test]
fn breaking_a_seed_or_a_list_that_was_cut_is_refused() {
    let fleet = Fleet::new("cut");
    let seed = fleet.at(SEED_FILE);
    let bytes = fs::read(&seed).unwrap();
    fs::write(&seed, &bytes[..40]).unwrap();
    let refusal = read_fleet(&fleet.0).err().unwrap();
    assert_eq!(refusal, format!("{}: this seed is not whole", seed.display()));

    let sensors = fleet.at(SENSORS_FILE);
    let list = fs::read_to_string(&sensors).unwrap();
    for cut in [&list[..list.len() - 10], ""] {
        fs::write(&sensors, cut).unwrap();
        let refusal = read_public_keys(&sensors).unwrap_err();
        assert_eq!(refusal, format!("{}: this list was cut or changed", sensors.display()));
    }
    write_list(&sensors, "carpet lamp\n").unwrap();
    let refusal = read_public_keys(&sensors).unwrap_err();
    assert_eq!(refusal, format!("{}: this is not a list of sensors", sensors.display()));
}

/// One bit turned on the disk, or a disk that gives zeros: `key` made another key without a word, the gauge went to its river, and the server refused
/// all that it said. With zeros, anybody could make the whole fleet.
#[test]
fn breaking_a_secret_with_one_wrong_byte_makes_no_key() {
    let fleet = Fleet::new("wrong-byte");
    let folder = || fleet.0.clone().into_os_string();
    let key = |sensor: &str| run(&["key".into(), folder(), sensor.into()]);
    key("1").unwrap();
    let (seed, sensor) = (fleet.at(SEED_FILE), fleet.at("sensor-1.secret"));
    for (path, what) in [(&seed, "seed"), (&sensor, "key")] {
        let whole = fs::read(path).unwrap();
        let refused = Err(format!("{}: this {what} is not whole", path.display()));
        let told = || match what {
            "seed" => key("2").map(|_| ()).map_err(|error| error.to_string()),
            _ => read_secret_key(path).map(|_| ()),
        };
        for place in (7..whole.len() - 1).step_by(9) {
            let mut changed = whole.clone();
            changed[place] = if changed[place] == b'7' { b'8' } else { b'7' };
            fs::write(path, changed).unwrap();
            assert_eq!(told(), refused, "byte {place}");
        }
        for length in [7, 40, whole.len() - 2] {
            fs::write(path, &whole[..length]).unwrap();
            assert_eq!(told(), refused, "{length} bytes");
        }
        let no_key = "this is no secret key: the word `secret`, then 132 digits";
        let no_key = Err(format!("{}: {no_key}", path.display()));
        for zeros in [vec![0; whole.len()], vec![0; 64]] {
            fs::write(path, zeros).unwrap();
            assert_eq!(told(), if what == "key" { no_key.clone() } else { refused.clone() });
        }
        fs::write(path, whole).unwrap();
        assert_eq!(told(), Ok(()));
        fs::remove_file(fleet.at("sensor-2.secret")).ok();
    }
}

/// The two files that say no secret count as much: with one wrong digit in the list, a good gauge passes for a liar, and with one in its next number
/// it is silent until it has caught up.
#[test]
fn breaking_a_list_or_a_next_number_with_one_wrong_digit_is_refused() {
    let fleet = Fleet::new("wrong-digit");
    run(&["key".into(), fleet.0.clone().into_os_string(), "1".into(), "20101".into()]).unwrap();
    let next = with_ending(&fleet.at("sensor-1.secret"), NEXT);
    let sensors = fleet.at(SENSORS_FILE);
    for path in [&next, &sensors] {
        let whole = fs::read(path).unwrap();
        let mut changed = whole.clone();
        changed[3] = if changed[3] == b'1' { b'0' } else { b'1' };
        for bytes in [&changed[..], &whole[..whole.len() / 2]] {
            fs::write(path, bytes).unwrap();
            let refusal = if path == &next {
                next_number(path, 1).unwrap_err()
            } else {
                read_public_keys(path).unwrap_err()
            };
            assert_eq!(refusal, format!("{}: this list was cut or changed", path.display()));
        }
        fs::write(path, whole).unwrap();
    }
    assert_eq!(next_number(&next, 1), Ok(20101));
    assert_eq!(read_public_keys(&sensors).unwrap().len(), 3);
}

/// The network was down when the gauge broke: it had signed up to 350, and the server had 150 of them. The new one started a hundred further, and a line
/// that somebody had kept of the old one took the place of a true one.
#[test]
fn breaking_a_line_kept_from_a_broken_sensor_takes_the_place_of_no_new_one() {
    let fleet = Fleet::new("kept-back");
    let signed = lines_of(&mut fleet.sensor(1), 350);
    let mut last_numbers = LastNumbers::new();
    assert_eq!(fleet.check_after(&signed[..150], &mut last_numbers).refused, []);

    fs::remove_file(fleet.at("sensor-1.secret")).unwrap();
    let folder = fleet.0.clone().into_os_string();
    let told = run(&["replace".into(), folder, "1".into(), "150".into()]).unwrap();
    assert!(told.ends_with("for this sensor alone, from the number 1000000151"), "{told}");
    let (key, kept) = (fleet.at("sensor-1.secret"), fleet.at("sensor-1.secret.next"));
    let key = read_secret_key(&key).unwrap();
    let new = lines_of(&mut Sensor::start(1, key, &kept, Leaving::OneByOne).unwrap(), 200);
    let sent = [&new[..100], &signed[199..200], &new[100..]].concat();
    let verdict = fleet.check_after(&sent, &mut last_numbers);
    assert_eq!((verdict.refused, verdict.late), (vec![], vec![(101, 1, 200)]));
}

/// Anybody can speak on this network. One line of 65,536 characters stopped the check, and the 3,000 good readings around it were never read.
#[test]
fn breaking_a_line_that_is_too_long_is_refused_alone() {
    let fleet = Fleet::new("too-long");
    let mut lines = fleet.lines(30);
    let refused = |line| (line, "a line has 65536 bytes at most".to_owned());
    lines.insert(3, "7".repeat(1 << 16));
    lines.insert(9, "1 4 ".to_owned() + &"7".repeat(1 << 20));
    lines.push("7".repeat(1 << 17)); // and no end
    let verdict = fleet.check(&lines);
    assert_eq!(verdict.refused, [refused(4), refused(10), refused(33)]);
    assert_eq!((verdict.line_count, verdict.missing), (33, vec![]));

    // No sensor makes such a line, nor two at once.
    let mut sensor = fleet.sensor(1);
    let next = line_of(&mut sensor, "7".repeat(65_266).as_bytes());
    assert_eq!(next.len(), (1 << 16) - 1);
    for reading in [vec![b'7'; 65_267], b"21.5\n1 9 0".to_vec()] {
        let error = sensor.sign(&reading).unwrap_err().to_string();
        assert_eq!(error, "a reading is one line of 65266 bytes at most");
    }
    assert_eq!(fleet.check(&[next]).refused, []);
}

/// A signature has one way to be written: whoever counts the lines by their text is not deceived.
#[test]
fn breaking_a_signature_in_capital_letters_is_another_line() {
    let fleet = Fleet::new("capitals");
    let mut lines = fleet.lines(3);
    let start = lines[1].rfind(' ').unwrap();
    lines[1][start..].make_ascii_uppercase();
    assert_eq!(fleet.check(&lines).refused, [(2, "this is not a signed reading".to_owned())]);
}

/// Somebody lets the reading 21 go before ten others: they were refused, and lost. They are good, and told apart from those of the moment.
#[test]
fn passing_a_reading_that_comes_late_fills_its_hole() {
    let fleet = Fleet::new("late");
    let mut sensor = fleet.sensor(1);
    let mut lines: Vec<String> = (0..30).map(|_| line_of(&mut sensor, b"21.5")).collect();
    let ahead = lines.remove(20);
    lines.insert(10, ahead);
    let mut last_numbers = LastNumbers::new();
    let verdict = fleet.check_after(&lines, &mut last_numbers);
    assert_eq!((&verdict.refused, &verdict.missing), (&vec![], &vec![]));
    let late: Vec<(u64, u32, u64)> = (12..22).map(|line| (line, 1, line - 1)).collect();
    assert_eq!(verdict.late, late);
    let told = fleet.answer(&lines, &[]).unwrap();
    assert!(told.starts_with("line 12: number 11 of sensor 1 comes late\n"), "{told}");
    assert!(told.ends_with("\n30 readings, all good, 10 late"), "{told}");
    // All of them have come: none comes a second time.
    assert_eq!(fleet.check_after(&lines, &mut last_numbers).refused.len(), 30);
}

/// The line was down for three readings, that come the next day, and somebody sends one of them twice.
#[test]
fn breaking_a_late_reading_comes_once_even_after_a_stop() {
    let fleet = Fleet::new("late-twice");
    let mut sensor = fleet.sensor(1);
    let lines: Vec<String> = (0..9).map(|_| line_of(&mut sensor, b"21.5")).collect();
    let last = fleet.at("last");
    let check = |places: &[usize]| {
        let lines: Vec<String> = places.iter().map(|place| lines[place - 1].clone()).collect();
        let mut last_numbers = read_last_numbers(&last).unwrap();
        let verdict = fleet.check_after(&lines, &mut last_numbers);
        write_last_numbers(&last, &last_numbers).unwrap();
        let refused: Vec<u64> = verdict.refused.iter().map(|(line, _)| *line).collect();
        (refused, verdict.late.len(), verdict.missing)
    };
    assert_eq!(check(&[1, 2, 3, 7]), (vec![], 0, vec![(1, 4, 6)]));
    assert_eq!(check(&[5, 8]), (vec![], 1, vec![]));
    assert_eq!(check(&[5, 4, 3]), (vec![1, 3], 1, vec![]));
    assert_eq!(check(&[6, 9, 6]), (vec![3], 1, vec![]));
    assert_eq!(fs::read_to_string(&last).unwrap().lines().next(), Some("1 9"));
}

/// Every second reading was lost, for days. The insurer read "1000 missing", and when the others came, eight thousand of them were refused.
#[test]
fn breaking_whoever_loses_thousands_of_readings_is_told_how_many() {
    let fleet = Fleet::new("holes");
    let lines = lines_of(&mut fleet.sensor(1), 5_000);
    let every_second = |first| lines.iter().skip(first).step_by(2).cloned().collect::<Vec<_>>();
    let (odd, even) = (every_second(0), every_second(1));
    let refusal = fleet.answer(&even, &["last"]).unwrap_err();
    assert!(refusal.starts_with("sensor 1: number 1 never came\nsensor 1: number 3 "), "{refusal}");
    let expected =
        "\nsensor 1: number 39 never came\nand 2480 more\n2500 readings: 0 refused, 2500 missing";
    assert!(refusal.ends_with(expected), "{refusal}");
    let told = fleet.answer(&odd, &["last"]).unwrap();
    assert!(told.ends_with("and 2480 more\n2500 readings, all good, 2500 late"), "{told}");
    assert!(read_last_numbers(&fleet.at("last")).unwrap()[&1].holes.is_empty());
}

/// The line `007 +01 …` says the same as `7 1 …`, and has another text: two copies of the journal differed, and both were good.
#[test]
fn breaking_a_line_written_in_another_way_is_refused() {
    let fleet = Fleet::new("written");
    let line = fleet.lines(1).remove(0);
    let not_signed = "this is not a signed reading";
    for (changed, why) in [
        (line.replacen("1 1 ", "01 1 ", 1), not_signed),
        (line.replacen("1 1 ", "1 +1 ", 1), not_signed),
        (line.replacen("1 1 ", "1  1 ", 1), not_signed),
        (format!(" {line}"), not_signed),
        (format!("{line}\r"), "this line ends as on Windows: check the file as the sensor made it"),
        (format!("{line} "), "a signature has 131 bytes, not 0"),
    ] {
        let refused = fleet.check(std::slice::from_ref(&changed)).refused;
        assert_eq!(refused, [(1, why.to_owned())], "{changed}");
    }
    assert_eq!(fleet.check(&[line]).refused, []);
}

/// What came over a connection: `piece_bytes` at a time, then the line is cut.
struct Connection<'bytes> {
    left: &'bytes [u8],
    piece_bytes: usize,
    /// How many bytes have come.
    came: &'bytes Cell<usize>,
}

impl Read for Connection<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.left.is_empty() {
            return Err(ErrorKind::ConnectionReset.into());
        }
        let most = self.piece_bytes.min(self.left.len());
        let count = self.left.read(&mut buffer[..most])?;
        self.came.set(self.came.get() + count);
        Ok(count)
    }
}

/// 2,048 good readings were given to nobody, and refused when the sensor sent them again.
#[test]
fn breaking_a_connection_that_is_cut_loses_no_reading() {
    let fleet = Fleet::new("connection");
    let lines = fleet.lines(3_000);
    let text = lines.join("\n") + "\n";
    let mut last_numbers = LastNumbers::new();
    let mut kept = Vec::new();
    let mut keep = |line: Line<'_>| {
        if let Line::Good(reading) = line {
            kept.push(String::from_utf8(reading.line.to_vec()).unwrap());
        }
        Ok(())
    };
    // Cut in the middle of the line 1,900 or so.
    let (came, cut) = (Cell::new(0), &text.as_bytes()[..555_555]);
    let connection = Connection { left: cut, piece_bytes: 1_400, came: &came };
    let error = check(connection, &fleet.keys(), &mut last_numbers, &mut keep).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ConnectionReset);
    // The sensor sends everything again: what was kept is refused, and the rest is good.
    check(text.as_bytes(), &fleet.keys(), &mut last_numbers, &mut keep).unwrap();
    assert!(kept == lines);
}

/// The gauge speaks once a minute: the alarm would have waited for a thousand other lines.
#[test]
fn passing_a_line_is_told_before_the_next_one_comes() {
    let fleet = Fleet::new("minute");
    let text = fleet.lines(5).join("\n") + "\n";
    let came = Cell::new(0);
    for piece_bytes in [text.find('\n').unwrap() + 1, 100, 7] {
        came.set(0);
        let mut told_bytes = 0;
        let connection = Connection { left: text.as_bytes(), piece_bytes, came: &came };
        let tell = |line: Line<'_>| {
            let Line::Good(reading) = line else { panic!("a good line is refused") };
            told_bytes += reading.line.len() + 1;
            assert!(came.get() < told_bytes + piece_bytes, "{piece_bytes}");
            Ok(())
        };
        check(connection, &fleet.keys(), &mut LastNumbers::new(), tell).unwrap_err();
        assert_eq!(told_bytes, text.len());
    }
}

/// The database of the server is full: the reading has not come, and is taken when the sensor sends it again.
#[test]
fn breaking_a_reading_that_nobody_could_keep_comes_again() {
    let fleet = Fleet::new("full");
    let lines = fleet.lines(6);
    let mut last_numbers = LastNumbers::new();
    let mut room = 4;
    let keep = |_: Line<'_>| {
        room -= 1;
        if room == 0 { Err(ErrorKind::StorageFull.into()) } else { Ok(()) }
    };
    let error = check(lines.join("\n").as_bytes(), &fleet.keys(), &mut last_numbers, keep);
    assert_eq!(error.unwrap_err().kind(), ErrorKind::StorageFull);
    let refused = fleet.check_after(&lines, &mut last_numbers).refused;
    let refused: Vec<u64> = refused.into_iter().map(|(line, _)| line).collect();
    assert_eq!(refused, [1, 2, 3]);
}

/// The insurer wants the good lines alone: in their file, they are good again.
#[test]
fn inverse_the_good_lines_are_kept_as_they_came() {
    let fleet = Fleet::new("good-lines");
    let mut lines = fleet.lines(9);
    let whole = lines.clone();
    lines[4] = lines[4].replace("21.5", "91.5");
    let refusal = fleet.answer(&lines, &["last", "good"]).unwrap_err();
    assert_eq!(
        refusal,
        format!(
            "line 5: {FALSE_SIGNATURE}\nsensor 2: number 2 never came\n9 readings: 1 refused, 1 missing"
        )
    );
    let good = fs::read_to_string(fleet.at("good")).unwrap();
    let expected = [&whole[..4], &whole[5..]].concat();
    assert!(good.lines().eq(&expected) && good.ends_with('\n'));
    // Nothing is written over it, and then nothing has come.
    let before = fs::read(fleet.at("last")).unwrap();
    let refusal = fleet.answer(&whole, &["last", "good"]).unwrap_err();
    assert!(refusal.ends_with("good: there is a file of this name already: take another name"));
    assert_eq!(fs::read(fleet.at("last")).unwrap(), before);
}

/// A task of every minute lasts longer than a minute. The server refused thousands of good readings, that had the numbers of others.
#[test]
fn breaking_programs_that_sign_at_once_give_no_number_twice() {
    let fleet = Fleet::new("two-signers");
    let key = write_sensor_key(&fleet.0, 1).unwrap();
    fs::write(fleet.at("readings"), "21.5\n".repeat(150)).unwrap();
    let outputs = ["a", "b", "c", "d"].map(|name| fleet.at(name));
    thread::scope(|scope| {
        let readings = fleet.at("readings").into_os_string();
        for output in &outputs {
            let (key, readings) = (&key, readings.clone());
            scope.spawn(move || sign_file(key, 1, &readings, output.as_os_str()).unwrap());
        }
    });
    let read = |path: &PathBuf| fs::read_to_string(path).unwrap();
    let mut lines: Vec<String> = outputs
        .iter()
        .flat_map(|path| read(path).lines().map(str::to_owned).collect::<Vec<_>>())
        .collect();
    lines.sort_by_key(|line| line.split(' ').nth(1).unwrap().parse::<u64>().unwrap());
    assert_eq!(fleet.check(&lines), Verdict { line_count: 600, ..Verdict::default() });
}

/// The insurer knows of the hole of yesterday: the readings of today are all there.
#[test]
fn neutral_a_hole_is_told_once() {
    let fleet = Fleet::new("told-once");
    let mut lines = lines_of(&mut fleet.sensor(1), 9);
    lines.remove(3);
    let told = "sensor 1: number 4 never came\n5 readings: 0 refused, 1 missing";
    assert_eq!(fleet.answer(&lines[..5], &["last"]), Err(told.to_owned()));
    assert_eq!(fleet.answer(&lines[5..], &["last"]), Ok("3 readings, all good".to_owned()));
}

/// What came already is on the disk. With the end of this file gone, `1 30` would read `1 3`, and yesterday would come in again.
#[test]
fn breaking_last_numbers_that_were_cut_are_refused() {
    let fleet = Fleet::new("cut-numbers");
    let (last, forgotten) = (fleet.at("last"), fleet.at("forgotten"));
    let holes = BTreeMap::from([(2, 2), (4, 12)]);
    let last_numbers = LastNumbers::from([(1, Came { last: 30, holes }), (2, Came::default())]);
    write_last_numbers(&last, &last_numbers).unwrap();
    assert_eq!(read_last_numbers(&last), Ok(last_numbers));
    forget(&fleet.0, 21).unwrap();
    for path in [&last, &forgotten] {
        let whole = fs::read(path).unwrap();
        for length in 0..whole.len() - 1 {
            fs::write(path, &whole[..length]).unwrap();
            let refusal = if path == &last {
                read_last_numbers(path).unwrap_err()
            } else {
                list_public_keys(&fleet.0, 3).unwrap_err().to_string()
            };
            let expected = format!("{}: this list was cut or changed", path.display());
            assert_eq!(refusal, expected, "{length} bytes");
        }
        fs::write(path, whole).unwrap();
    }
}

/// Two servers check one file at the same time, with the same last numbers: the readings come in once.
#[test]
fn breaking_two_checks_at_once_let_no_reading_in_twice() {
    let fleet = Fleet::new("at-once");
    fs::write(fleet.at("signed"), fleet.lines(300).join("\n")).unwrap();
    let words = [
        "check".into(),
        fleet.at(SENSORS_FILE).into(),
        fleet.at("signed").into(),
        fleet.at("last").into(),
    ];
    let mut answers: Vec<String> = thread::scope(|scope| {
        let check = || run(&words).unwrap_or_else(|refusal| refusal.to_string());
        let checks: Vec<_> = (0..4).map(|_| scope.spawn(check)).collect();
        checks.into_iter().map(|check| check.join().unwrap()).collect()
    });
    answers.sort_unstable_by_key(String::len);
    assert_eq!(answers.remove(0), "300 readings, all good");
    for answer in answers {
        assert!(answer.ends_with("\n300 readings: 300 refused, 0 missing"), "{answer}");
    }
}

#[test]
fn neutral_more_sensors_change_no_key_of_the_others() {
    let fleet = Fleet::new("neutral");
    let before = read_list(&fleet.at(SENSORS_FILE)).unwrap();
    list_public_keys(&fleet.0, 5).unwrap();
    let after = read_list(&fleet.at(SENSORS_FILE)).unwrap();
    assert!(after.starts_with(&before));
    assert_eq!((before.lines().count(), after.lines().count()), (3, 5));
}

/// One line of the file was too long, or the disk was full. Nothing of the file was left, and the server read "numbers 1 to 200 never came".
#[test]
fn neutral_a_file_that_could_not_be_signed_takes_no_number() {
    let fleet = Fleet::new("not-signed");
    let key = write_sensor_key(&fleet.0, 1).unwrap();
    let sign = |readings: &[u8], signed: &str| {
        fs::write(fleet.at("readings"), readings).unwrap();
        let (from, to) = (fleet.at("readings"), fleet.at(signed));
        sign_file(&key, 1, from.as_os_str(), to.as_os_str()).map_err(|error| error.to_string())
    };
    assert_eq!(sign(&b"21.5\n".repeat(150), "first"), Ok(150));
    let too_long = [&b"21.5\n".repeat(150)[..], &vec![b'7'; 70_000]].concat();
    let refused =
        format!("{}: line 151: a reading is one line of ", fleet.at("readings").display());
    assert!(sign(&too_long, "second").unwrap_err().starts_with(&refused));
    assert!(!fleet.at("second").exists());

    // Or the power goes off once a hundred lines are signed.
    let kept = with_ending(&key, NEXT);
    let mut sensor =
        Sensor::start(1, read_secret_key(&key).unwrap(), &kept, Leaving::Together).unwrap();
    lines_of(&mut sensor, 120);
    drop(sensor);

    assert_eq!(sign(b"21.5\n21.6", "second"), Ok(2));
    let read = |name: &str| fs::read_to_string(fleet.at(name)).unwrap();
    let lines: Vec<String> =
        [read("first"), read("second")].concat().lines().map(str::to_owned).collect();
    assert_eq!(fleet.check(&lines), Verdict { line_count: 152, ..Verdict::default() });
}

/// The power goes off: the sensor never gives a number twice, and skips a hundred at most.
#[test]
fn neutral_a_power_cut_gives_no_number_twice() {
    let fleet = Fleet::new("power-cut");
    let mut lines = Vec::new();
    for _ in 0..3 {
        let mut sensor = fleet.sensor(1);
        for _ in 0..7 {
            lines.push(line_of(&mut sensor, b"21.5"));
        } // and it is gone, without `stop`
    }
    let verdict = fleet.check(&lines);
    assert_eq!((verdict.line_count, verdict.refused.len()), (21, 0));
    assert_eq!(verdict.missing, [(1, 8, 100), (1, 108, 200)]);
}

#[test]
fn inverse_the_key_of_a_broken_sensor_is_made_again() {
    let fleet = Fleet::new("inverse");
    let path = write_sensor_key(&fleet.0, 2).unwrap();
    let first = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(fs::read(write_sensor_key(&fleet.0, 2).unwrap()).unwrap(), first);
}

/// The new sensor starts again from 1, with the same key: all that it said was refused as something that came already.
#[test]
fn passing_a_sensor_put_in_the_place_of_a_broken_one_is_heard() {
    let fleet = Fleet::new("replaced");
    let mut last_numbers = LastNumbers::new();
    let mut signed = |lines: &[u8], count| {
        fs::write(fleet.at("readings"), lines).unwrap();
        let (key, out) = (fleet.at("sensor-1.secret"), fleet.at(&format!("signed-{count}")));
        sign_file(&key, 1, fleet.at("readings").as_os_str(), out.as_os_str()).unwrap();
        let lines: Vec<String> =
            fs::read_to_string(out).unwrap().lines().map(str::to_owned).collect();
        fleet.check_after(&lines, &mut last_numbers)
    };
    let key = |words: &[&str]| {
        let words: Vec<OsString> = [&["key", fleet.0.to_str().unwrap(), "1"], words]
            .concat()
            .iter()
            .map(OsString::from)
            .collect();
        run(&words).map_err(|error| error.to_string())
    };
    key(&[]).unwrap();
    assert_eq!(signed(b"one\ntwo\nthree", 1).refused, []);

    // It fell in the river. The computer that made its key still has a copy, or not.
    fs::remove_file(fleet.at("sensor-1.secret.next")).unwrap();
    let told = key(&["104"]).unwrap();
    assert!(
        told.ends_with("sensor-1.secret: for this sensor alone, from the number 104"),
        "{told}"
    );
    let verdict = signed(b"four\nfive", 2);
    assert_eq!((verdict.refused, verdict.missing), (vec![], vec![(1, 4, 103)]));
    assert_eq!(key(&["0"]), Err("0: the numbers are counted from 1".to_owned()));

    fs::remove_file(fleet.at("sensor-1.secret")).unwrap();
    assert!(key(&["300"]).unwrap().ends_with(", from the number 300"));
    assert!(key(&[]).unwrap().ends_with(", from the number 300"));
}

/// Every number that a sensor gave is known by the server: with a lower one, all that it says would be refused.
#[test]
fn breaking_the_numbers_of_a_sensor_never_go_back() {
    let fleet = Fleet::new("back");
    let key = write_sensor_key(&fleet.0, 1).unwrap();
    let next = with_ending(&key, NEXT);
    start_from(&next, 1, 500).unwrap();
    let refused = format!("{}: the numbers before 500 are taken", next.display());
    assert_eq!(start_from(&next, 1, 499), Err(refused));
    assert_eq!(next_number(&next, 1), Ok(500));

    // Nor do they start again once they are all taken.
    start_from(&next, 1, u64::MAX - 1).unwrap();
    let mut sensor =
        Sensor::start(1, read_secret_key(&key).unwrap(), &next, Leaving::OneByOne).unwrap();
    sensor.sign(b"21.5").unwrap();
    assert_eq!(sensor.sign(b"21.5").unwrap_err().to_string(), "this sensor has no number left");
}

/// The file has the name of this sensor, and somebody put another key in it.
#[test]
fn breaking_a_key_of_another_sensor_is_not_taken_for_this_one() {
    let fleet = Fleet::new("other-key");
    let one = write_sensor_key(&fleet.0, 1).unwrap();
    fs::rename(one, fleet.at("sensor-2.secret")).unwrap();
    let refusal = write_sensor_key(&fleet.0, 2).unwrap_err().to_string();
    assert!(refusal.ends_with("sensor-2.secret: this is not the key of this sensor"), "{refusal}");
}

/// The key of the sensor 2, and the number 1: "1 readings signed", and the server refused all of them.
#[test]
fn breaking_the_number_of_another_sensor_signs_nothing() {
    let fleet = Fleet::new("other-number");
    let folder = || fleet.0.clone().into_os_string();
    run(&["key".into(), folder(), "2".into()]).unwrap();
    let (key, signed) = (fleet.at("sensor-2.secret"), fleet.at("signed"));
    fs::write(fleet.at("readings"), "21.5\n").unwrap();
    let sign = |sensor| {
        let signed = sign_file(&key, sensor, fleet.at("readings").as_os_str(), signed.as_os_str());
        signed.map_err(|error| error.to_string())
    };
    let next = with_ending(&key, NEXT);
    let refused =
        format!("{}: the key beside it is that of the sensor 2, and not 1", next.display());
    assert_eq!(sign(1), Err(refused));
    assert!(!signed.exists());
    assert_eq!(sign(2), Ok(1));
    assert_eq!(read_list(&next).unwrap(), "2 2\n");
    // A number alone does not say whose it is.
    write_list(&next, "12\n").unwrap();
    let refused = "this is not the number of a sensor, then that of its next reading";
    assert_eq!(next_number(&next, 2), Err(format!("{}: {refused}", next.display())));
}

/// Somebody emptied the log on its way: "0 readings, all good".
#[test]
fn breaking_a_log_without_a_reading_is_not_good() {
    let fleet = Fleet::new("emptied");
    let nothing =
        "0 readings: there is nothing in this file. What the sensors sent was lost, or taken away";
    assert_eq!(fleet.answer(&[], &[]), Err(nothing.to_owned()));
    assert_eq!(fleet.answer(&[], &["last", "good"]), Err(nothing.to_owned()));
    assert_eq!(fleet.answer(&fleet.lines(1), &[]), Ok("1 reading, all good".to_owned()));
}

/// Each reading leaves at once, on a line of its own: they were sent one behind the other, and the server refused them all.
#[test]
fn passing_a_sensor_that_runs_gives_each_line_at_once() {
    /// What the server has at each time that the sensor lets it go.
    #[derive(Default)]
    struct Server {
        came: Vec<u8>,
        sent: Vec<usize>,
    }
    impl Write for Server {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.came.write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.sent.push(self.came.split(|byte| *byte == b'\n').count() - 1);
            Ok(())
        }
    }
    let fleet = Fleet::new("live");
    let key = write_sensor_key(&fleet.0, 1).unwrap();
    let mut server = Server::default();
    let live = |sensor, readings: &[u8], server: &mut Server| {
        live(sensor, read_secret_key(&key).unwrap(), &with_ending(&key, NEXT), readings, server)
    };
    for readings in ["2.31 m\n2.33 m\n", "2.32 m\r\n2.35 m"] {
        live(1, readings.as_bytes(), &mut server).unwrap();
    }
    assert_eq!(server.sent, [1, 2, 3, 4]);
    let mut measured = Vec::new();
    let keep = |line: Line<'_>| {
        if let Line::Good(reading) = line {
            measured.push((reading.number, String::from_utf8(reading.measured.to_vec()).unwrap()));
        }
        Ok(())
    };
    check(&server.came[..], &fleet.keys(), &mut LastNumbers::new(), keep).unwrap();
    let expected = [(1, "2.31 m"), (2, "2.33 m"), (3, "2.32 m"), (4, "2.35 m")];
    assert_eq!(measured, expected.map(|(number, reading)| (number, reading.to_owned())));
    let refusal = live(2, b"2.31 m", &mut server).unwrap_err();
    assert!(refusal.to_string().ends_with("the sensor 1, and not 2"), "{refusal}");
}

/// A folder in the place of the file: the error named the one that was being written.
#[test]
fn breaking_the_file_that_cannot_be_read_is_the_one_that_is_told() {
    let fleet = Fleet::new("not-read");
    let key = write_sensor_key(&fleet.0, 1).unwrap();
    let folder = fleet.at("folder");
    fs::create_dir(&folder).unwrap();
    let refusal = sign_file(&key, 1, folder.as_os_str(), fleet.at("signed").as_os_str());
    let refusal = refusal.unwrap_err().to_string();
    assert!(refusal.starts_with(&format!("{}: ", folder.display())), "{refusal}");
    let good = fleet.at("good");
    let refusal = check_and_keep(
        fleet.at(SENSORS_FILE).as_os_str(),
        folder.as_os_str(),
        &mut LastNumbers::new(),
        Some(&good),
    );
    let refusal = refusal.err().unwrap().to_string();
    assert!(refusal.starts_with(&format!("{}: ", folder.display())), "{refusal}");
    assert!(!good.exists() && !fleet.at("signed").exists());
}

/// The seed of a fleet that serves is never replaced.
#[test]
fn neutral_a_fleet_that_is_there_stays_as_it_is() {
    let fleet = Fleet::new("again");
    let before = fs::read(fleet.at(SEED_FILE)).unwrap();
    let taken = "there is a file of this name already: take another name";
    let refusal = new_fleet(&fleet.0).unwrap_err().to_string();
    assert_eq!(refusal, format!("{}: {taken}", fleet.0.display()));
    assert_eq!(fs::read(fleet.at(SEED_FILE)).unwrap(), before);
}

/// The key of a sensor in the hands of a thief, with the list of the server, signs for this sensor alone.
#[test]
fn derived_each_sensor_has_a_key_of_its_own() {
    let fleet = Fleet::new("derived");
    let keys = read_public_keys(&fleet.at(SENSORS_FILE)).unwrap();
    assert!(keys[&1] != keys[&2] && keys[&2] != keys[&3]);
    // Not a child that the public side of the fleet finds: with it, one secret would give all the others.
    let public = read_fleet(&fleet.0).unwrap().to_public();
    let found = public.derive(&[ChildIndex::normal(1).unwrap()]).unwrap();
    assert!(keys[&1] != *found.public_key());
}

/// An old log, with a byte that is no UTF-8: it stopped there, with a third of the lines signed.
#[test]
fn derived_a_file_is_signed_line_by_line_whatever_its_bytes() {
    let fleet = Fleet::new("file");
    let text = |name: &str| fleet.at(name).into_os_string();
    write_sensor_key(&fleet.0, 1).unwrap();
    fs::write(fleet.at("readings"), b"one\r\ntemp\xe9rature 21\n\nfour").unwrap();
    let sign = |signed: &str| {
        run(&["sign".into(), text("sensor-1.secret"), "1".into(), text("readings"), text(signed)])
    };
    let check =
        |signed: &str| run(&["check".into(), text(SENSORS_FILE), text(signed), text("last")]);
    assert!(sign("first").unwrap().ends_with("first: 4 readings signed"));
    assert!(sign("second").unwrap().ends_with("second: 4 readings signed"));
    assert_eq!(check("first").unwrap(), "4 readings, all good");
    assert_eq!(check("second").unwrap(), "4 readings, all good");
    let refusal = check("first").unwrap_err().to_string();
    assert!(refusal.ends_with("4 readings: 4 refused, 0 missing"), "{refusal}");
    let refusal = sign("first").unwrap_err().to_string();
    assert!(refusal.ends_with("there is a file of this name already: take another name"));
}

#[cfg(unix)]
#[test]
fn derived_nobody_else_reads_the_secrets() {
    use std::os::unix::fs::PermissionsExt;
    let fleet = Fleet::new("private");
    write_sensor_key(&fleet.0, 1).unwrap();
    for name in [SEED_FILE, "sensor-1.secret"] {
        let mode = fs::metadata(fleet.at(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
}

/// Somebody copied the key into the new sensor, and not the file beside it: the server refused all that it said, "came already", and nobody knew why.
#[test]
fn derived_a_key_that_was_copied_alone_says_that_its_numbers_start_again() {
    let fleet = Fleet::new("copied-alone");
    let (key, kept) = (fleet.at("sensor-1.secret"), fleet.at("sensor-1.secret.next"));
    run(&["key".into(), fleet.0.clone().into(), "1".into()]).unwrap();
    assert_eq!(numbers_are_missing(&kept, 1), None);
    fs::remove_file(&kept).unwrap();
    let told = numbers_are_missing(&kept, 1).unwrap();
    let expected = "this file goes with the key, and is not there: the numbers of this sensor start at 1. The server refuses those that it has already. If sensor 1 has spoken before, stop here, and take `replace`";
    assert_eq!(told, format!("{}: {expected}", kept.display()));
    // Once it has spoken, the file is there again.
    let sensor = read_secret_key(&key).unwrap();
    live(1, sensor, &kept, &b"21.5 degrees\n"[..], &mut Vec::new()).unwrap();
    assert_eq!(numbers_are_missing(&kept, 1), None);
}
