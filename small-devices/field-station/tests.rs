use std::fs;
use std::path::PathBuf;
use std::process::Command;

use bitcoin2050_zstd::{EncoderOptions, compress};

use super::*;
use sealed::{ADDED_BYTES, NotSealed, Refusal, Saved};
use station::Hole;

fn both_ends() -> (FieldStation<Flash>, Field<Flash>) {
    paired(&pairing_key().unwrap()).unwrap()
}

/// Sends what waits to a server that hears everything, and gives the messages.
fn send(
    station: &mut FieldStation<Flash>,
    field: &mut Field<Flash>,
    largest: usize,
) -> Vec<Vec<u8>> {
    let mut messages = Vec::new();
    station
        .send_waiting(largest, |message| {
            messages.push(message.to_vec());
            field.receive(message).ok()
        })
        .unwrap();
    messages
}

/// The server starts again, from what it wrote.
fn restarted(field: &Field<Flash>) -> Field<Flash> {
    let kept = field.kept().clone();
    let readings = field.by_name().clone();
    Field::new(Saved::from_bytes(&kept.saved().to_bytes()).unwrap(), kept, readings)
}

fn add(station: &mut FieldStation<Flash>, readings: &[Reading]) {
    for reading in readings {
        station.add(*reading);
    }
}

fn refusal_of(field: &mut Field<Flash>, message: &[u8]) -> Refusal {
    *field.receive(message).unwrap_err().downcast().unwrap()
}

#[test]
fn passing_a_day_takes_one_message_an_hour() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    let mut messages = Vec::new();
    for hour in day.chunks(60) {
        add(&mut station, hour);
        messages.extend(send(&mut station, &mut field, LARGEST_MESSAGE_BYTES));
    }
    messages.extend(send(&mut station, &mut field, LARGEST_MESSAGE_BYTES));
    assert!(messages.len() <= 25, "{}", messages.len());
    assert!(messages.iter().all(|message| message.len() <= LARGEST_MESSAGE_BYTES));
    assert!(field.readings().eq(&day));
}

/// The batteries are changed between two days, and the station counts its minutes from zero again. The second day took the place of the first one, and
/// nothing was said to be missing. Its sensors may well say the same on both days.
#[test]
fn passing_a_station_without_the_time_keeps_both_days() {
    let key = pairing_key().unwrap();
    let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
    let (_, mut field) = paired(&key).unwrap();
    let still = |minute| [minute, 277, 1_523, 900, 600, 101_300, 3_300];
    let day: Vec<Reading> = (0..MINUTES).map(still).collect();
    for _ in 0..2 {
        let mut station = FieldStation::new(Sealer::new(flash.saved(), flash.clone()));
        for hour in day.chunks(60) {
            add(&mut station, hour);
            send(&mut station, &mut field, LARGEST_MESSAGE_BYTES);
            field = restarted(&field);
        }
    }
    assert!(field.readings().eq(day.iter().chain(&day)));
    assert_eq!(field.holes(1), [Hole::StartedAgain(MINUTES - 1, 0)]);
}

/// A calm night, and fresh batteries: the hour after says the same as the hour before, to the last digit, and is another hour. The server took it
/// for the first one said again, answered "received", and the station threw it away.
#[test]
fn breaking_an_hour_that_says_the_same_as_the_one_before_is_not_thrown_away() {
    let key = pairing_key().unwrap();
    let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
    let (_, mut field) = paired(&key).unwrap();
    let calm: Vec<Reading> =
        (0..60).map(|minute| [minute, 277, 1_523, 900, 600, 101_300, 3_300]).collect();
    for starts in 1..=3 {
        let mut station = FieldStation::new(Sealer::new(flash.saved(), flash.clone()));
        add(&mut station, &calm);
        while !send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).is_empty() {}
        assert_eq!(field.readings().count(), starts * calm.len());
    }
    assert_eq!(field.holes(1), [Hole::StartedAgain(59, 0); 2]);
}

/// The other side: a sensor that gives no minute says the same number again and again, and each time counts.
#[test]
fn derived_equal_readings_that_follow_each_other_all_count() {
    let (mut station, mut field) = both_ends();
    add(&mut station, &[[7; 7]; 90]);
    while !send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).is_empty() {}
    assert_eq!(field.readings().count(), 90);
    let names: Vec<_> = field.by_name().keys().copied().collect();
    assert_eq!((names[0], names[89]), ((0, 0), (0, 89)));
}

/// A frost comes in the minute of the usual reading: both are there.
#[test]
fn derived_two_readings_of_one_minute_are_two_readings() {
    let (mut station, mut field) = both_ends();
    let mut frost = day_of_readings(1)[3];
    frost[3] = -200;
    let readings = [day_of_readings(1)[3], frost];
    add(&mut station, &readings);
    send(&mut station, &mut field, LARGEST_MESSAGE_BYTES);
    assert!(field.readings().eq(&readings));
    assert_eq!(field.holes(1), []);
}

/// The server has a message, and the station never hears it: after three tries, the same readings leave in shorter messages, that have other numbers. The
/// first one comes again a day later. Each reading counts once, at its place.
#[test]
fn neutral_readings_that_are_said_again_in_other_messages_count_once() {
    let day = day_of_readings(1);
    for first_comes_last in [false, true] {
        let (mut station, mut field) = both_ends();
        add(&mut station, &day[..60]);
        let mut first = Vec::new();
        for _ in 0..3 {
            let hears_nothing = |message: &[u8]| {
                first = message.to_vec();
                None
            };
            station.send_waiting(LARGEST_MESSAGE_BYTES, hears_nothing).unwrap();
        }
        if !first_comes_last {
            field.receive(&first).unwrap();
        }
        let mut count = 0;
        for reading in &day[60..] {
            station.add(*reading);
            count += send(&mut station, &mut field, 115).len();
        }
        while !send(&mut station, &mut field, 115).is_empty() {}
        assert!(count > 24);
        if first_comes_last {
            field.receive(&first).unwrap();
        }
        assert!(field.readings().eq(&day), "{first_comes_last}");
        assert_eq!(field.holes(1), []);
    }
}

#[test]
fn derived_a_hole_says_the_minutes_that_never_came() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    add(&mut station, &[&day[..10], &day[15..20]].concat());
    send(&mut station, &mut field, LARGEST_MESSAGE_BYTES);
    assert_eq!(field.holes(1), [Hole::Between(9, 15)]);
    assert_eq!(field.holes(6), []);
}

/// The station has another line `Reading` than the server: its message is not lost, and opens once they agree.
#[test]
fn breaking_a_message_that_the_server_cannot_read_opens_later() {
    let key = pairing_key().unwrap();
    let (_, mut field) = paired(&key).unwrap();
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap();
    let mut sealer = Sealer::new(start.clone(), Flash::new(start));
    let of_six = [&[0, 0], numbers::to_bytes(&[[1, 2, 3, 4, 5, 6]]).as_slice()].concat();
    let message = sealer.seal(&of_six).unwrap();
    for _ in 0..2 {
        let error = field.receive(&message).unwrap_err();
        assert_eq!(error.to_string(), "a message with a part of a reading");
    }
}

#[test]
fn passing_far_from_the_gateway_an_hour_takes_more_messages() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    add(&mut station, &day[..60]);
    let mut count = 0;
    while field.readings().count() < 60 {
        let messages = send(&mut station, &mut field, 51);
        assert!(messages.iter().all(|message| message.len() <= 51));
        count += messages.len();
    }
    assert!(count > 1 && field.readings().eq(&day[..60]));
}

/// 51 bytes, and the 13 that LoRaWAN puts around them, in the calculator of The Things Network.
#[test]
fn passing_the_time_on_the_air_is_that_of_the_calculators() {
    for (spreading_factor, milliseconds) in [(7, 118), (10, 698), (12, 2_793)] {
        let seconds = air::seconds_on_the_air(spreading_factor, 51);
        assert_eq!((seconds * 1000.0).round(), f64::from(milliseconds), "SF{spreading_factor}");
    }
}

/// What the page says to who is far from the gateway.
#[test]
fn derived_far_from_the_gateway_five_minutes_between_two_readings_keep_the_law() {
    let too_much = |minutes| {
        let told = air::a_day(minutes).unwrap();
        told.iter().filter(|line| line.ends_with("more than the 36 of the law")).count()
    };
    assert_eq!(["1", "2", "5", "10"].map(too_much), [2, 0, 0, 0]);
    for minutes in ["0", "61", "-1", "often"] {
        let error = air::a_day(minutes).unwrap_err().to_string();
        assert_eq!(
            error,
            format!("{minutes}: give the minutes between two readings, from 1 to 60")
        );
    }
}

#[test]
fn breaking_a_false_answer_does_not_make_the_station_forget() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    let (mut other_station, mut other_field) = both_ends();
    add(&mut station, &day[..60]);
    add(&mut other_station, &day[..60]);
    let mut old_answer = None;
    let mut answers = Vec::new();
    // Nothing, zeros, the answer of another server, and that of the hour before.
    other_station
        .send_waiting(LARGEST_MESSAGE_BYTES, |message| {
            answers.push(other_field.receive(message).unwrap());
            None
        })
        .unwrap();
    station
        .send_waiting(LARGEST_MESSAGE_BYTES, |message| {
            old_answer = field.receive(message).ok();
            None
        })
        .unwrap();
    answers.extend([Vec::new(), vec![0; 16], old_answer.unwrap()]);
    for answer in answers {
        station.send_waiting(LARGEST_MESSAGE_BYTES, |_| Some(answer.clone())).unwrap();
    }
    // The server heard them, and started again since.
    let mut restarted = restarted(&field);
    for _ in 0..4 {
        send(&mut station, &mut restarted, LARGEST_MESSAGE_BYTES);
    }
    let count = restarted.readings().count();
    assert!(count >= 58 && restarted.readings().eq(&day[..count]));
}

/// The power of the server goes just after it wrote that a message came, and before its answer left. The station sends the same message, and
/// gets its answer at once.
#[test]
fn inverse_a_server_that_starts_again_gives_its_last_answer() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    let mut messages = Vec::new();
    for hour in day.chunks(60) {
        add(&mut station, hour);
        station
            .send_waiting(LARGEST_MESSAGE_BYTES, |message| {
                let _lost = field.receive(message).unwrap();
                None
            })
            .unwrap();
        let mut restarted = restarted(&field);
        messages.push(send(&mut station, &mut restarted, LARGEST_MESSAGE_BYTES).len());
        field = restarted;
    }
    assert!(messages.iter().all(|count| *count == 1), "{messages:?}");
}

/// The power of the server goes just after a message came, before its database has it. The station was told that the hour was there, and threw it away:
/// no hole was seen either.
#[test]
fn breaking_a_server_that_stops_before_its_database_loses_no_hour() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    let mut database = Readings::new();
    for (hour, readings) in day.chunks(60).enumerate() {
        add(&mut station, readings);
        let has_power = hour % 2 == 0;
        station
            .send_waiting(LARGEST_MESSAGE_BYTES, |message| {
                let answer = field.receive_in_database(message, |new| {
                    if !has_power {
                        return Err("no power".into());
                    }
                    database.extend(new);
                    Ok(())
                });
                answer.ok()
            })
            .unwrap();
        if !has_power {
            field = Field::new(field.kept.saved(), field.kept.clone(), database.clone());
        }
    }
    while !send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).is_empty() {}
    assert!(field.readings().eq(&day));
    assert_eq!(field.holes(1), []);
}

/// The power goes once the database has the readings, and before the file of the key says so: the message comes again, and nothing is written twice.
#[test]
fn neutral_readings_that_are_in_the_database_already_are_not_written_again() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    let mut database = Vec::new();
    for hour in day.chunks(60) {
        add(&mut station, hour);
        station
            .send_waiting(LARGEST_MESSAGE_BYTES, |message| {
                let before = field.kept.saved();
                let mut write = |new: &Readings| {
                    database.extend(new.values().copied());
                    Ok(())
                };
                field.receive_in_database(message, &mut write).unwrap();
                let readings = field.by_name().clone();
                field = Field::new(before.clone(), Flash::new(before), readings);
                field.receive_in_database(message, &mut write).ok()
            })
            .unwrap();
    }
    assert!(database.len() > 1_380 && database == day[..database.len()]);
}

/// The disk of the server is full in the morning, and the server goes on in the meantime.
#[test]
fn breaking_a_database_that_refuses_keeps_the_readings_in_the_station() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    add(&mut station, &day[..60]);
    for _ in 0..3 {
        let send = |message: &[u8]| {
            let refused = field.receive_in_database(message, |_| Err("no room".into()));
            assert_eq!(refused.unwrap_err().to_string(), "no room");
            None
        };
        station.send_waiting(LARGEST_MESSAGE_BYTES, send).unwrap();
        assert_eq!(field.readings().count(), 0);
    }
    while field.readings().count() < 60 {
        assert!(!send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).is_empty());
    }
    assert!(field.readings().eq(&day[..60]));
}

#[test]
fn breaking_a_message_changed_sent_again_or_of_another_station_is_refused() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    add(&mut station, &day[..60]);
    let message = send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).remove(0);
    // The last one again: its answer again, and nothing more.
    let count = field.readings().count();
    assert_eq!(field.receive(&message).unwrap().len(), 16);
    assert_eq!(field.readings().count(), count);
    add(&mut station, &day[60..120]);
    send(&mut station, &mut field, LARGEST_MESSAGE_BYTES);
    assert_eq!(refusal_of(&mut field, &message), Refusal::AlreadySeen);
    let mut restarted = restarted(&field);
    assert_eq!(refusal_of(&mut restarted, &message), Refusal::AlreadySeen);

    let (_, mut other_field) = both_ends();
    assert_eq!(refusal_of(&mut other_field, &message), Refusal::WrongSeal);
    let mut changed = message;
    changed[3] = 9;
    changed[30] ^= 1;
    assert_eq!(refusal_of(&mut field, &changed), Refusal::WrongSeal);
}

#[test]
fn breaking_a_message_that_holds_something_else_is_not_answered() {
    let key = pairing_key().unwrap();
    let (_, mut field) = paired(&key).unwrap();
    let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
    let mut sealer = Sealer::new(flash.saved(), flash);
    let packed = compress(b"hello", &EncoderOptions::default());
    let compressed = [&[1, 0], &packed[4..]].concat();
    for (content, reason) in [
        (compressed.as_slice(), "a message with a part of a reading"),
        (&[0, 0, 1], "a message with a part of a reading"),
        (&[], "a message without a start"),
        (&[0x80, 0x80], "a message without a start"),
        (&[0], "a message without a place"),
        (&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F], "a message without a place"),
        (&[2 * 100, 1, 0], "a start after the message"),
    ] {
        let error = field.receive(&sealer.seal(content).unwrap()).unwrap_err();
        assert_eq!(error.to_string(), reason, "{content:?}");
    }
    assert_eq!(field.readings().count(), 0);
}

#[test]
fn neutral_when_the_gateway_is_silent_one_message_leaves_each_hour() {
    let day = day_of_readings(1);
    let (mut station, mut field) = both_ends();
    for hour in day[..600].chunks(60) {
        add(&mut station, hour);
        let mut tries = 0;
        station
            .send_waiting(LARGEST_MESSAGE_BYTES, |_| {
                tries += 1;
                None
            })
            .unwrap();
        assert_eq!(tries, 1);
    }
    while field.readings().count() < 600 {
        send(&mut station, &mut field, LARGEST_MESSAGE_BYTES);
    }
    assert!(field.readings().eq(&day[..600]));
}

#[test]
fn inverse_after_a_cut_of_power_the_station_is_still_understood() {
    let day = day_of_readings(1);
    let key = pairing_key().unwrap();
    let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
    let (_, mut field) = paired(&key).unwrap();
    for hour in day.chunks(60) {
        let mut station = FieldStation::new(Sealer::new(flash.saved(), flash.clone()));
        add(&mut station, &hour[..50]);
        assert_eq!(send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).len(), 1);
    }
    assert_eq!(field.readings().count(), 24 * 50);
}

#[test]
fn derived_a_stolen_station_says_nothing_of_what_it_sent() {
    let (mut station, mut field) = both_ends();
    let mut messages = Vec::new();
    for hour in day_of_readings(1).chunks(60) {
        add(&mut station, hour);
        messages.extend(send(&mut station, &mut field, LARGEST_MESSAGE_BYTES));
    }
    let mut thief = sealed::Archive::new(station.memory().clone());
    assert!(messages.iter().all(|message| thief.open(message).is_err()));
}

#[test]
fn derived_after_a_day_without_a_gateway_the_oldest_readings_go() {
    let (mut station, mut field) = both_ends();
    let mut readings = day_of_readings(1);
    readings.extend(day_of_readings(2).into_iter().map(|mut reading| {
        reading[0] += MINUTES;
        reading
    }));
    add(&mut station, &readings[..MINUTES as usize + 60]);
    while !send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).is_empty() {}
    assert!(field.readings().eq(&readings[60..MINUTES as usize + 60]));
}

/// The oldest readings go while they are in a message that waits: once it is answered, the station forgets those of this message alone.
#[test]
fn derived_readings_that_go_while_their_message_waits_are_not_counted_twice() {
    let (mut station, mut field) = both_ends();
    let mut readings = day_of_readings(1);
    readings.extend(day_of_readings(2).into_iter().map(|mut reading| {
        reading[0] += MINUTES;
        reading
    }));
    add(&mut station, &readings[..MINUTES as usize]);
    station.send_waiting(LARGEST_MESSAGE_BYTES, |_| None).unwrap();
    add(&mut station, &readings[MINUTES as usize..MINUTES as usize + 10]);
    while !send(&mut station, &mut field, LARGEST_MESSAGE_BYTES).is_empty() {}
    assert!(field.readings().eq(&readings[..MINUTES as usize + 10]));
}

#[test]
fn derived_a_message_too_short_for_a_seal_is_the_radio_s_fault_and_breaks_nothing() {
    let (mut station, mut field) = both_ends();
    station.add(day_of_readings(1)[0]);
    // One reading does not fit in 10 bytes: it leaves as it is, and the radio refuses it.
    let mut lengths = Vec::new();
    let sent: Result<(), NotSealed<_>> = station.send_waiting(10, |message| {
        lengths.push(message.len());
        None
    });
    assert_eq!((sent, lengths.len()), (Ok(()), 1));
    assert!(lengths[0] > ADDED_BYTES);
    send(&mut station, &mut field, LARGEST_MESSAGE_BYTES);
    assert_eq!(field.readings().count(), 1);
}

impl Field<Flash> {
    fn kept(&self) -> &Flash {
        &self.kept
    }
}

fn board(steps_between_cuts: Option<u32>) -> String {
    board_in_a_thread::board(2, steps_between_cuts, |cable, flash| firmware::run(cable, flash, 0))
}

const EXPECTED_OF_A_BOARD: [&str; 4] = [
    "2880 readings went through the board",
    "76 messages, 220 bytes each, sealed",
    "a station on the computer says the same, to the last byte",
    "holes on the server: 0",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let told = on_a_board::two_days(&board(None)).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}

#[test]
fn passing_a_board_whose_power_is_cut_never_uses_a_number_twice() {
    let told = on_a_board::cuts(&board(Some(600)), 200).unwrap();
    assert!(told[0].contains("the power was cut"), "{}", told[0]);
}

#[test]
fn breaking_a_board_that_has_a_key_takes_no_other_one() {
    let port = board(None);
    let mut board = board::Board::plug(&port).unwrap();
    assert!(!board.has_a_key);
    board.pair(&pairing_key().unwrap()).unwrap();
    board.greet().unwrap();
    assert!(board.has_a_key);
    let refused = board.pair(&pairing_key().unwrap()).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "this board has a key already: erase its flash to pair it again"
    );
}

/// `station.py`, on the Python of this computer, with a folder for its files. What this Python lacks is played by `for_the_tests.py`.
struct Python {
    program: String,
    folder: PathBuf,
}

impl Python {
    /// None when there is no Python here: `PYTHON` may say where it is.
    fn new(name: &str) -> Option<Self> {
        let said = std::env::var("PYTHON");
        let program =
            said.into_iter().chain(["python3", "python"].map(str::to_owned)).find(|name| {
                let version = "import sys; sys.exit(sys.version_info < (3, 9))";
                Command::new(name)
                    .args(["-c", version])
                    .output()
                    .is_ok_and(|end| end.status.success())
            });
        if program.is_none() {
            eprintln!("no Python 3.9 here: station.py was not tried");
        }
        let folder =
            std::env::temp_dir().join(format!("field-station-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Some(Self { program: program?, folder })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// What it prints, and its errors.
    fn play(&self, words: &[&str], input: &str) -> [String; 2] {
        fs::write(self.path("input"), input).unwrap();
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/field-station/for_the_tests.py");
        let end = Command::new(&self.program)
            .current_dir(&self.folder)
            .args([script, "opened"])
            .args(words)
            .stdin(fs::File::open(self.path("input")).unwrap())
            .output()
            .unwrap();
        [end.stdout, end.stderr]
            .map(|bytes| String::from_utf8(bytes).unwrap().replace("\r\n", "\n"))
    }
}

impl Drop for Python {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// What sensors that fail say, and what they say between two failures.
fn any_number(chance: &mut Simulated) -> i32 {
    const EDGES: [i32; 8] = [i32::MIN, i32::MAX, i32::MIN + 1, i32::MAX - 1, 0, -1, 1, 63];
    match chance.below(4) {
        0 => EDGES[chance.below(8).unsigned_abs() as usize],
        1 => (chance.below(1 << 16) << 16) | chance.below(1 << 16),
        _ => 2_000 + chance.below(9),
    }
}

fn any_readings(chance: &mut Simulated, most: u32) -> Vec<Reading> {
    let count = chance.below(1 + most);
    (0..count).map(|_| std::array::from_fn(|_| any_number(chance))).collect()
}

fn csv_of(readings: &[Reading], between: &str) -> String {
    let rows = readings.iter().map(|reading| reading.map(|number| number.to_string()).join(","));
    rows.collect::<Vec<String>>().join(between)
}

/// The numbers that go around past the greatest one, those of too many bytes, half a number, half a reading.
#[test]
fn inverse_the_server_in_python_reads_the_same_numbers() {
    let Some(python) = Python::new("numbers") else {
        return;
    };
    fs::write(python.path("opened"), "").unwrap();
    let mut chance = Simulated::new(20_261_227);
    let extreme = [[0, i32::MAX, i32::MIN, 0, -1, 1, i32::MIN], [3, -40, -4_000, -1, 0, 0, 0]];
    let mut cases = vec![Vec::new(), numbers::to_bytes(&extreme)];
    for place in 0..3_000 {
        let mut bytes = numbers::to_bytes(&any_readings(&mut chance, 6));
        let mut noise = |most: u32| -> Vec<u8> {
            let count = chance.below(most);
            (0..count).map(|_| chance.below(256).cast_unsigned() as u8).collect()
        };
        match place % 4 {
            0 => bytes.truncate(bytes.len().saturating_sub(1)),
            1 => bytes.extend(noise(9)),
            2 => bytes = noise(80),
            _ => {}
        }
        cases.push(bytes);
    }
    let input: String = cases.iter().map(|bytes| hexadecimal(bytes) + "\n").collect();
    let [said, errors] = python.play(&["rows"], &input);
    assert_eq!(errors, "");
    let mut refused = 0;
    for (bytes, said) in cases.iter().zip(said.lines()) {
        let expected = numbers::from_bytes(bytes).map(|readings| csv_of(&readings, " "));
        refused += usize::from(expected.is_none());
        assert_eq!(said, expected.unwrap_or("refused".to_owned()), "{}", hexadecimal(bytes));
    }
    assert!(said.lines().count() == cases.len() && (500..2_500).contains(&refused), "{refused}");
}

/// Messages that are lost, late, changed, cut and sent again, to two servers that both start again now and then: they print the same readings, refuse
/// the same messages for the same reasons, and keep the same line, to the last byte.
#[test]
fn inverse_the_server_in_python_does_the_same_as_this_one() {
    let Some(python) = Python::new("servers") else {
        return;
    };
    for seed in 0..3 {
        let mut chance = Simulated::new(seed);
        for name in ["ours.key", "ours.key.from-device", "theirs.key", "theirs.key.from-device"] {
            fs::remove_file(python.path(name)).ok();
        }
        let key = new_key(&python.path("ours.key")).unwrap();
        fs::write(python.path("theirs.key"), key.bytes()).unwrap();

        let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
        let mut sealer = Sealer::new(flash.saved(), flash.clone());
        let mut opened = String::new();
        let mut on_the_air = Vec::new();
        for _ in 0..40 {
            let rows = numbers::to_bytes(&any_readings(&mut chance, 5));
            let frame = compress(&rows, &EncoderOptions::default());
            let _ = writeln!(opened, "{} {}", hexadecimal(&frame), hexadecimal(&rows));
            // Its start is before it, or, for a station that lies, after it. Its readings are compressed, or not.
            let is_compressed = chance.below(2).unsigned_abs();
            let mut content = Vec::new();
            numbers::push(&mut content, chance.below(60).unsigned_abs() << 1 | is_compressed);
            numbers::push(&mut content, chance.below(70_000).unsigned_abs());
            content.extend(if is_compressed == 1 { &frame[4..] } else { &rows });
            let message = sealer.seal(&content).unwrap();
            if chance.below(10) == 0 {
                sealer = Sealer::new(flash.saved(), flash.clone()); // it leaves some numbers out
            }
            for _ in 0..chance.below(3) {
                let late = chance.below(6).unsigned_abs() as usize;
                let place = on_the_air.len() - late.min(on_the_air.len());
                on_the_air.insert(place, message.clone());
            }
            let mut changed = message;
            match chance.below(6) {
                0 => changed[chance.below(24).unsigned_abs() as usize] ^= 1 << chance.below(8),
                1 => changed.truncate(chance.below(30).unsigned_abs() as usize),
                _ => continue,
            }
            on_the_air.push(changed);
        }
        fs::write(python.path("opened"), &opened).unwrap();

        for heard in on_the_air.chunks(1 + chance.below(30).unsigned_abs() as usize) {
            let lines: Vec<String> = heard.iter().map(|message| hexadecimal(message)).collect();
            fs::write(python.path("messages"), lines.join("\n") + "\n").unwrap();
            let said = python.play(&["station", "theirs.key", "messages"], "");
            assert_eq!(said, served(&python.path("ours.key"), heard), "seed {seed}");
            let kept = ["ours", "theirs"]
                .map(|name| fs::read(python.path(&format!("{name}.key.from-device"))).ok());
            assert!(kept[0] == kept[1], "seed {seed}");
        }
    }
}

/// Somebody who may write in the folder of the keys knows the name of the file that comes next, and puts a link there: the server in Python wrote the
/// line over the file that this link shows.
#[cfg(unix)]
#[test]
fn breaking_the_server_in_python_follows_no_link() {
    let Some(python) = Python::new("links") else {
        return;
    };
    let key = new_key(&python.path("gate.key")).unwrap();
    let first = key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap();
    let mut sealer = Sealer::new(first, sealed::Nowhere);
    let content = [&[0, 9], numbers::to_bytes(&[[1, 2, 3, 4, 5, 6, 7]]).as_slice()].concat();
    fs::write(python.path("opened"), "").unwrap();
    fs::write(python.path("mine"), "what I wrote for a year").unwrap();
    for (start, shown) in ["mine", "nothing"].into_iter().enumerate() {
        let next = python.path("gate.key.from-device.unfinished");
        std::os::unix::fs::symlink(python.path(shown), next).unwrap();
        let message = hexadecimal(&sealer.seal(&content).unwrap());
        fs::write(python.path("messages"), message + "\n").unwrap();
        let said = python.play(&["station", "gate.key", "messages"], "");
        assert_eq!(said, [format!("{start},9,1,2,3,4,5,6,7\n"), String::new()], "{shown}");
        assert_eq!(fs::read(python.path("mine")).unwrap(), b"what I wrote for a year");
        assert!(!python.path("nothing").exists());
    }
}

/// What this server says of these messages, in the words of `station.py`, when it starts and has only the key and what it kept.
fn served(key_file: &Path, messages: &[Vec<u8>]) -> [String; 2] {
    let mut archive = Archive::new(
        key_files::read_key(key_file)
            .unwrap()
            .start(Direction::FromDevice, MESSAGES_PER_KEY)
            .unwrap(),
    );
    let mut field = Field::beside(key_file, Readings::new()).unwrap();
    let (mut readings, mut refusals) = (String::new(), String::new());
    let line = || fs::read(key_file.with_extension("key.from-device")).ok();
    for (place, message) in (1..).zip(messages) {
        let before = line();
        match field.receive(message) {
            Ok(_) if line() == before => {} // the last one again
            Ok(_) => {
                let (number, content) = archive.open(message).unwrap();
                for ((start, place), row) in station::unpack(number, &content).unwrap() {
                    let _ = writeln!(readings, "{start},{place},{}", csv_of(&[row], ""));
                }
            }
            Err(refusal) => {
                let _ = writeln!(refusals, "message {place}: refused, {refusal}");
            }
        }
    }
    [readings, refusals]
}
