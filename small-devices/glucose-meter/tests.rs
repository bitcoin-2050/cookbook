use super::*;
use device::{SHOWN_DAYS, days};
use sealed::Archive;

/// A reader, its memory, and the key that the doctor has.
struct Worn {
    first: Saved,
    reader: Reader,
    memory: Vec<u8>,
}

impl Worn {
    fn new() -> Self {
        let first = first(&simulated::pairing_key().unwrap()).unwrap();
        Self { reader: Reader::new(&first), first, memory: vec![0xFF; MEMORY_BYTES] }
    }

    /// The reader starts, and is worn for these days.
    fn wear(&mut self, days: &[Day]) {
        let mut diary = self.reader.diary(&self.memory);
        for day in days {
            diary.add(day, |place, byte| self.memory[place] = byte).unwrap();
        }
    }

    fn read(&self) -> Vec<Day> {
        read(&self.memory, self.first.clone())
    }
}

#[test]
fn passing_five_months_fit_in_the_memory() {
    let days = worn(1, 150);
    let measures: usize = days.iter().map(|day| day.measures.len()).sum();
    let mut worn = Worn::new();
    worn.wear(&days);
    assert!(measures * 2 > 2 * MEMORY_BYTES);
    assert_eq!(worn.read(), days);
}

#[test]
fn passing_the_screen_shows_the_last_two_weeks() {
    let days = worn(1, 40);
    let mut worn = Worn::new();
    worn.wear(&days);
    let mut diary = worn.reader.diary(&worn.memory);
    assert!(diary.last_days(&worn.memory).eq(days[40 - SHOWN_DAYS..].iter().cloned()));
}

#[test]
fn breaking_who_finds_the_reader_reads_two_weeks_at_most() {
    let mut worn = Worn::new();
    worn.wear(&self::worn(1, 40));
    let opened = |saved: Saved| days(&worn.memory, &mut Archive::new(saved)).count();
    assert_eq!(opened(worn.reader.shown.saved()), SHOWN_DAYS);
    assert_eq!(opened(worn.reader.next.saved()), 0);
    // The chip alone, with the key of another reader.
    assert_eq!(opened(Worn::new().first), 0);
}

#[test]
fn breaking_a_damaged_day_is_left_out_and_the_others_stay() {
    let days = worn(1, 10);
    let mut worn = Worn::new();
    worn.wear(&days);
    worn.memory[400] ^= 1;
    let read = worn.read();
    assert_eq!(read.len(), 9);
    assert!(read.iter().all(|day| days.contains(day)));
}

/// A doctor who reads "166 days" does not make the subtraction.
#[test]
fn breaking_the_days_that_are_missing_are_told_with_their_numbers() {
    let folder = std::env::temp_dir().join(format!("glucose-meter-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("reader.bin");
    let key = simulated::pairing_key().unwrap();
    let mut days = worn(1, 60);
    let told = |days: &[Day]| {
        let mut memory = vec![0xFF; MEMORY_BYTES];
        let mut diary = Reader::new(&first(&key).unwrap()).diary(&memory);
        for day in days {
            diary.add(day, |place, byte| memory[place] = byte).unwrap();
        }
        fs::write(&path, &memory).unwrap();
        show(&key, path.to_str().unwrap()).unwrap()
    };
    let whole = told(&days);
    assert_eq!(whole[0], "days 1 to 60: 60 days");
    assert!(whole[1].starts_with("30 days from day 1: ") && whole.len() == 3, "{whole:?}");
    days.retain(|day| ![12, 40, 41, 42].contains(&day.number));
    let told = told(&days);
    assert_eq!(told[..2], ["days 1 to 60: 56 days", "missing: 12, 40 to 42"]);
    // A month is thirty days of the calendar, whatever is missing in it.
    assert!(told[2].starts_with("29 days from day 1: "), "{told:?}");
    assert!(told[3].starts_with("27 days from day 31: ") && told.len() == 4, "{told:?}");
    fs::remove_dir_all(&folder).unwrap();
}

/// A flat battery sets the clock back, and the reader counts from day 1 again: the averages mixed days of two months that had the same numbers.
#[test]
fn derived_a_reader_whose_clock_went_back_is_told_in_two_parts() {
    let folder = std::env::temp_dir().join(format!("glucose-meter-{}-back", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("reader.bin");
    let key = simulated::pairing_key().unwrap();
    let mut worn = Worn {
        first: first(&key).unwrap(),
        reader: Reader::new(&first(&key).unwrap()),
        ..Worn::new()
    };
    let low = |number| Day { number, measures: vec![60; MEASURES_PER_DAY] };
    let high = |number| Day { number, measures: vec![200; MEASURES_PER_DAY] };
    let days: Vec<Day> = (1..=20).map(low).chain((1..=5).map(high)).collect();
    worn.wear(&days);
    assert_eq!(worn.read(), days);
    fs::write(&path, &worn.memory).unwrap();
    let told = show(&key, path.to_str().unwrap()).unwrap();
    let expected = [
        "days 1 to 20: 20 days",
        "20 days from day 1: average 60 mg/dL; below 70: 100.0 %, in target: 0.0 %, above 180: 0.0 %",
        "then the reader counted again, from day 1",
        "days 1 to 5: 5 days",
        "5 days from day 1: average 200 mg/dL; below 70: 0.0 %, in target: 0.0 %, above 180: 100.0 %",
    ];
    assert_eq!(told, expected, "{told:?}");
    fs::remove_dir_all(&folder).unwrap();
}

/// The last day is damaged, in a memory that is new, then in one that went around for a year. Whole, neither says anything.
#[test]
fn breaking_a_last_day_that_does_not_open_is_told() {
    for count in [10, 365] {
        let mut worn = Worn::new();
        worn.wear(&self::worn(1, count));
        let is_told = |worn: &Worn| doctor::is_cut_after_the_last(&worn.memory, worn.first.clone());
        assert!(!is_told(&worn), "{count}");
        let mut archive = Archive::new(worn.first.clone());
        let last = days(&worn.memory, &mut archive).max_by_key(|found| found.seal_number).unwrap();
        worn.memory[(last.end + MEMORY_BYTES - 50) % MEMORY_BYTES] ^= 1;
        assert!(is_told(&worn), "{count}");
        assert_eq!(worn.read().last().unwrap().number, count - 1);
    }
    assert!(!doctor::is_cut_after_the_last(&[0xDA; 100], Worn::new().first));

    // The start of an old day stands there: the memory went around, and it is the next one to go.
    let mut worn = Worn::new();
    worn.wear(&self::worn(1, 10));
    let mut archive = Archive::new(worn.first.clone());
    let ends: Vec<usize> = days(&worn.memory, &mut archive).map(|found| found.end).collect();
    worn.memory.copy_within(ends[0]..ends[0] + 20, ends[9]);
    assert!(!doctor::is_cut_after_the_last(&worn.memory, worn.first));
}

#[test]
fn breaking_a_day_cut_by_the_battery_is_left_out_and_written_again() {
    let days = worn(1, 6);
    let mut worn = Worn::new();
    worn.wear(&days[..5]);
    let mut written = 0;
    let mut diary = worn.reader.diary(&worn.memory);
    let cut = |place: usize, byte| {
        written += 1;
        if written < 60 {
            worn.memory[place] = byte;
        }
    };
    diary.add(&days[5], cut).unwrap();
    assert_eq!(worn.read(), &days[..5]);
    worn.wear(&days[5..]);
    assert_eq!(worn.read(), days);
}

#[test]
fn neutral_an_empty_memory_holds_no_day() {
    for memory in [vec![0xFF; MEMORY_BYTES], vec![0; MEMORY_BYTES], vec![0xDA; 100], Vec::new()] {
        let days = read(&memory, Worn::new().first);
        assert_eq!(days, []);
        assert!(summary(&days).is_none());
    }
}

#[test]
fn inverse_after_a_restart_the_diary_goes_on_where_it_was() {
    let days = worn(1, 40);
    let mut worn = Worn::new();
    for days in days.chunks(7) {
        worn.wear(days);
    }
    assert_eq!(worn.read(), days);
}

#[test]
fn derived_after_a_year_the_last_days_are_there_without_a_hole() {
    let days = worn(1, 365);
    let mut worn = Worn::new();
    worn.wear(&days);
    let read = worn.read();
    assert!(read.len() >= 150, "{}", read.len());
    assert_eq!(read, days[365 - read.len()..]);
}

#[test]
fn derived_what_the_sensor_did_not_say_does_not_count() {
    let days = [Day { number: 1, measures: vec![60, 100, 100, 200, NO_MEASURE, NO_MEASURE] }];
    let summary = summary(&days).unwrap();
    assert_eq!((summary.average, summary.measures), (115, 4));
    let percents = [summary.below, summary.in_target, summary.above].map(|n| summary.percent(n));
    assert_eq!(percents, ["25.0", "50.0", "25.0"]);
}

/// Nine minutes too low out of a thousand were told as none, and the target took them.
#[test]
fn derived_a_little_time_too_low_is_not_hidden() {
    let told = |below: usize, of: usize| {
        let mut measures = vec![100; of - below];
        measures.extend(vec![60; below]);
        let summary = summary(&[Day { number: 1, measures }]).unwrap();
        [summary.below, summary.in_target, summary.above].map(|count| summary.percent(count))
    };
    assert_eq!(told(9, 1_000), ["0.9", "99.1", "0.0"]);
    assert_eq!(told(184, 10_000), ["1.8", "98.2", "0.0"]);
    assert_eq!(told(1, 8_640), ["less than 0.1", "more than 99.9", "0.0"]);
    assert_eq!(told(0, 8_640), ["0.0", "100.0", "0.0"]);
}

/// The battery is changed each evening: the screen still shows two weeks, and the keys of those before are gone.
#[test]
fn inverse_a_reader_that_starts_again_each_day_shows_two_weeks() {
    let days = worn(1, 60);
    let mut worn = Worn::new();
    for day in &days {
        worn.wear(std::slice::from_ref(day));
    }
    let mut diary = worn.reader.diary(&worn.memory);
    assert!(diary.last_days(&worn.memory).eq(days[60 - SHOWN_DAYS..].iter().cloned()));
    assert_eq!(worn.read(), days);
    let opened = self::days(&worn.memory, &mut Archive::new(worn.reader.shown.saved())).count();
    assert_eq!(opened, SHOWN_DAYS);
}

/// A sensor that measures every second fills more than a day may take: it was written, and nobody found it again.
#[test]
fn breaking_a_day_too_long_is_refused_and_the_others_stay() {
    let days = worn(1, 3);
    let mut worn = Worn::new();
    worn.wear(&days);
    let before = worn.memory.clone();
    let mut noise = Simulated::new(1);
    let measures = (0..3_000).map(|_| 60 + noise.below(200)).collect();
    let mut diary = worn.reader.diary(&worn.memory);
    let refused = diary.add(&Day { number: 4, measures }, |place, byte| worn.memory[place] = byte);
    assert_eq!(refused, Err(NotWritten::TooLong));
    assert!(worn.memory == before);
}

/// A measure every twenty seconds, or three sensors every minute: `add` took the day, and neither the screen nor the doctor ever found it again.
#[test]
fn breaking_a_day_that_is_taken_is_always_read_again() {
    let mut taken = Vec::new();
    for count in [288, 1_440, 4_000, 4_094, 4_320, 7_000, 12_000, 16_384, 40_000] {
        for step in [0, 1] {
            let measures = (0..count).map(|place| 100 + place / 40 % 9 * step).collect();
            let day = Day { number: 1, measures };
            let mut worn = Worn::new();
            let before = worn.memory.clone();
            let mut diary = worn.reader.diary(&worn.memory);
            match diary.add(&day, |place, byte| worn.memory[place] = byte) {
                Ok(()) => {
                    assert!(diary.last_days(&worn.memory).eq([day.clone()]), "{count}, the screen");
                    assert_eq!(worn.read(), [day], "{count}, the doctor");
                    taken.push(count);
                }
                Err(refused) => {
                    assert_eq!(refused, NotWritten::TooLong, "{count}");
                    assert!(worn.memory == before, "{count}");
                }
            }
        }
    }
    assert!(taken.contains(&4_320) && !taken.contains(&40_000), "{taken:?}");
}

/// The doctor reads a chip of 32 KB as one of 64: it gives the same bytes twice, and "days 34 to 200" were "334 days".
#[test]
fn breaking_a_copy_longer_than_the_chip_counts_each_day_once() {
    let key = simulated::pairing_key().unwrap();
    let mut memory = vec![0xFF; MEMORY_BYTES];
    let mut diary = Reader::new(&first(&key).unwrap()).diary(&memory);
    for day in worn(1, 200) {
        diary.add(&day, |place, byte| memory[place] = byte).unwrap();
    }
    let path = std::env::temp_dir().join(format!("glucose-meter-twice-{}", std::process::id()));
    let told = |memory: &[u8]| {
        fs::write(&path, memory).unwrap();
        show(&key, path.to_str().unwrap()).unwrap()
    };
    let once = told(&memory);
    assert_eq!(told(&memory.repeat(2)), once);
    assert_eq!(told(&memory.repeat(4)), once);
    // Half of the chip is another matter: what is not in the copy is told.
    let half = &told(&memory[..MEMORY_BYTES / 2])[0];
    assert_eq!(
        half,
        "this copy has 16384 bytes, and the memory of the reader 32768: read it whole"
    );
    fs::remove_file(&path).unwrap();
}

/// The EEPROM at the end of two wires. It says nothing for a while after each byte.
struct Wires {
    memory: Vec<u8>,
    place: usize,
    silences: u32,
}

#[derive(Debug)]
struct NoAnswer;

impl embedded_hal::i2c::Error for NoAnswer {
    fn kind(&self) -> embedded_hal::i2c::ErrorKind {
        embedded_hal::i2c::ErrorKind::Other
    }
}

impl embedded_hal::i2c::ErrorType for Wires {
    type Error = NoAnswer;
}

impl embedded_hal::i2c::I2c for Wires {
    fn transaction(
        &mut self,
        _: u8,
        operations: &mut [embedded_hal::i2c::Operation<'_>],
    ) -> Result<(), NoAnswer> {
        if self.silences > 0 {
            self.silences -= 1;
            return Err(NoAnswer);
        }
        for operation in operations {
            match operation {
                embedded_hal::i2c::Operation::Write([high, low, byte @ ..]) => {
                    self.place = usize::from(u16::from_be_bytes([*high, *low]));
                    if let [byte] = byte {
                        self.memory[self.place] = *byte;
                        self.silences = 2;
                    }
                }
                embedded_hal::i2c::Operation::Read(bytes) => {
                    bytes.copy_from_slice(&self.memory[self.place..self.place + bytes.len()]);
                }
                embedded_hal::i2c::Operation::Write(_) => return Err(NoAnswer),
            }
        }
        Ok(())
    }
}

const EXPECTED_OF_A_BOARD: [&str; 4] = [
    "180 days went through the board",
    "the screen shows the last 14",
    "the doctor sees the last 166",
    "a reader on the computer writes the same, to the last byte",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(4, None, |cable, flash| {
        let wires = Wires { memory: vec![0xFF; MEMORY_BYTES], place: 0, silences: 0 };
        firmware::run(cable, flash, 0, firmware::Eeprom(wires))
    });
    let told = on_a_board::half_a_year(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}
