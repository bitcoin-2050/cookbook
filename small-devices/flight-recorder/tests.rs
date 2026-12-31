use std::cell::RefCell;

use super::*;
use cut_flash::{CutFlash, FlashError, Wear};
use device::{HEADER_BYTES, LENGTH_BYTES, WORN_OUT, piece_length};
use reader::{CUT, Recording, STARTS_AGAIN, read as read_chip};

fn text_of(lines: &[String]) -> Vec<u8> {
    lines.iter().flat_map(|line| [line.as_bytes(), b"\n"].concat()).collect()
}

/// What a log holds between its holes, without the marks. No line of a flight starts with a bracket.
fn parts_of(recording: &Recording) -> Vec<String> {
    let text = String::from_utf8(recording.text.clone()).unwrap();
    let mut parts = vec![String::new()];
    let mut told = Vec::new();
    for (line, content) in (1..).zip(text.lines()) {
        let content = content.strip_prefix(CUT).unwrap_or(content);
        if let Some(reason) = content.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            told.push(Hole { line, reason: reason.to_owned() });
            parts.push(String::new());
            continue;
        }
        let part = parts.last_mut().unwrap();
        match content.strip_suffix(CUT) {
            Some(start) => part.push_str(start),
            None => part.extend([content, "\n"]),
        }
    }
    assert_eq!(told, recording.holes);
    parts
}

/// Each part of the log is a piece of what the machine said, as it said it, and they are in their order. Gives what is missing, in bytes, before each
/// of them and after the last one.
fn missing_of(said: &[u8], recording: &Recording) -> Vec<usize> {
    let said = str::from_utf8(said).unwrap();
    let mut end = 0;
    let mut missing = Vec::new();
    for part in parts_of(recording) {
        let place = said[end..].find(&part).unwrap_or_else(|| panic!("nobody said {part:.200}"));
        missing.push(place);
        end += place + part.len();
    }
    missing.push(said.len() - end);
    missing
}

/// A machine, whose key and numbers stay when the power goes.
struct Machine {
    chip: Chip,
    first: Saved,
    numbers: simulated::Flash,
}

impl Machine {
    fn new(sectors: usize) -> Self {
        let first = first(&simulated::pairing_key().unwrap()).unwrap();
        Self { chip: Chip::erased(sectors), numbers: simulated::Flash::new(first.clone()), first }
    }

    fn record(&mut self, lines: &[String]) {
        let sealer = Sealer::new(self.numbers.saved(), self.numbers.clone());
        let mut recorder = Recorder::new(&mut self.chip, sealer).unwrap();
        for line in lines {
            recorder.write_line(line).unwrap();
        }
        recorder.save().unwrap();
    }

    fn read(&self) -> Recording {
        read_chip(&self.chip.bytes, self.first.clone())
    }
}

#[test]
fn passing_the_log_comes_back_and_a_sector_holds_four_times_its_room() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines);
    let recording = machine.read();
    assert!(recording.text == text_of(&lines) && recording.damaged.is_empty());
    assert!(recording.text.len() > 4 * SECTOR_BYTES * (recording.sectors - 1));
}

#[test]
fn breaking_who_finds_the_chip_reads_nothing_and_writes_nothing() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines);
    let stranger = Machine::new(16);
    let recording = read_chip(&machine.chip.bytes, stranger.first);
    assert!(recording.text.is_empty() && recording.sectors == 0);
    assert!(recording.damaged.iter().all(|(_, reason)| reason.ends_with("this key did not write")));
    // With the keys that are in the machine, the pieces that were written do not open either.
    let recording = read_chip(&machine.chip.bytes, machine.numbers.saved());
    assert!(recording.text.is_empty());

    // They put a sector of another machine in the place of one of ours.
    let mut other = Machine::new(16);
    other.record(&lines);
    let place = 2 * SECTOR_BYTES..3 * SECTOR_BYTES;
    machine.chip.bytes[place.clone()].copy_from_slice(&other.chip.bytes[place]);
    let recording = machine.read();
    assert_eq!(recording.damaged.len(), 1);
    assert_eq!(recording.damaged[0].0, 2);
}

#[test]
fn breaking_a_cut_of_power_costs_the_piece_being_written() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines);
    machine.chip.cut_the_power();
    let recording = machine.read();
    let text = recording.text.strip_suffix(format!("{CUT}\n").as_bytes()).unwrap();
    assert!(text_of(&lines).starts_with(text));
    assert!(text_of(&lines).len() - text.len() <= 4_000);
    assert_eq!(recording.damaged.len(), 1);
    assert_eq!(recording.damaged[0].0, recording.sectors - 1);
}

/// A chip of 1 MB that is read as one of 2 gives its bytes twice: the reader named sectors that no chip has, and holes between them.
#[test]
fn breaking_a_copy_longer_than_the_chip_names_each_sector_once() {
    let mut machine = Machine::new(16);
    machine.record(&lines_of_a_flight(1, 2_000).collect::<Vec<_>>());
    machine.chip.bytes[2 * SECTOR_BYTES + 1_500] ^= 1;
    let once = machine.read();
    assert_eq!(once.damaged.len(), 1);
    machine.chip.bytes = machine.chip.bytes.repeat(4);
    let longer = machine.read();
    assert!(longer.text == once.text);
    assert_eq!((longer.sectors, longer.damaged), (once.sectors, once.damaged));
}

#[test]
fn breaking_a_worn_sector_does_not_take_the_others_with_it() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines);
    let whole = machine.read();
    machine.chip.bytes[2 * SECTOR_BYTES + 1_500] ^= 1;
    let recording = machine.read();
    assert_eq!(recording.damaged.iter().map(|(place, _)| *place).collect::<Vec<_>>(), [2]);
    assert_eq!(recording.sectors, whole.sectors);
    assert!(whole.text.len() - recording.text.len() < 5 * SECTOR_BYTES);
    assert!(recording.text.ends_with(&whole.text[whole.text.len() - 4 * SECTOR_BYTES..]));
}

/// Somebody erases one sector, whichever it is. The line that ended there and the one that began there are not made into one that nobody said.
#[test]
fn breaking_an_erased_sector_is_told_where_it_was() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines);
    let chip = machine.chip.bytes.clone();
    let last = machine.read().sectors - 1;
    for sector in 0..=last {
        machine.chip.bytes.clone_from(&chip);
        machine.chip.bytes[sector * SECTOR_BYTES..][..SECTOR_BYTES].fill(0xFF);
        let recording = machine.read();
        let missing = missing_of(&text_of(&lines), &recording);
        assert_eq!(missing.iter().filter(|bytes| **bytes > 0).count(), 1, "{sector}: {missing:?}");
        let reasons: Vec<&str> = recording.holes.iter().map(|hole| hole.reason.as_str()).collect();
        // Nobody knows that there was something after the last sector: the last line is cut, and no more.
        let is_told = recording.damaged.iter().map(|(place, _)| *place).eq([sector]);
        assert!(is_told || sector == last);
        if sector == 0 || sector == last {
            assert!(reasons.is_empty(), "{sector}: {reasons:?}");
        } else {
            let (before, after) = (sector - 1, sector + 1);
            assert_eq!(
                reasons,
                [format!(
                    "a part of the log is missing here, between sector {before} and sector {after}"
                )]
            );
        }
        assert!(recording.text.starts_with(CUT.as_bytes()) == (sector == 0));
        assert!(recording.text.ends_with(format!("{CUT}\n").as_bytes()) == (sector == last));
    }
}

/// What the page shows, from file to file.
#[test]
fn derived_a_hole_is_told_on_the_screen_and_in_the_file() {
    let folder = std::env::temp_dir().join(format!("flight-recorder-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let (chip, hole, log) = (path("crash.bin"), path("hole.bin"), path("hole.log"));
    let key = simulated::pairing_key().unwrap();
    fly(&key, &chip).unwrap();
    erase(&chip, "100", &hole).unwrap();
    let told = super::read(&key, &hole, &log).unwrap();
    let missing = "a part of the log is missing here, between sector 99 and sector 101";
    let text = fs::read_to_string(&log).unwrap();
    let line = text.lines().position(|line| line == format!("[{missing}]")).unwrap() + 1;
    assert!(told.contains(&format!("{log}, line {line}: {missing}")), "{told:?}");
    assert_eq!(told[0], "sector 40: worn out: the recorder went past it");
    assert!(told[1].starts_with("sector 100: nothing is there any more"), "{told:?}");
    for sector in ["256", "-1", "all"] {
        let error = erase(&chip, sector, &hole).unwrap_err().to_string();
        assert_eq!(error, format!("{chip}: it has no sector {sector}"));
    }
    fs::remove_dir_all(&folder).unwrap();
}

/// Somebody erases the end of a flight, and the machine flew again since: this is no cut of power.
#[test]
fn breaking_the_end_of_a_flight_that_was_erased_is_told_before_the_next_one() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines[..1_000]);
    let last = machine.read().sectors - 1;
    machine.record(&lines[1_000..]);
    machine.chip.bytes[last * SECTOR_BYTES..][..SECTOR_BYTES].fill(0xFF);
    let recording = machine.read();
    let reasons: Vec<&str> = recording.holes.iter().map(|hole| hole.reason.as_str()).collect();
    let (before, after) = (last - 1, last + 1);
    let missing =
        format!("a part of the log is missing here, between sector {before} and sector {after}");
    assert_eq!(reasons, [&missing, STARTS_AGAIN]);
}

/// One bit of a flash that wears out. The pieces behind it, in the same sector, are whole.
#[test]
fn breaking_one_worn_piece_costs_no_other() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines);
    machine.chip.bytes[2 * SECTOR_BYTES + 1_500] ^= 1;
    let recording = machine.read();
    let hole = "a part of the log is missing here, in sector 2";
    assert_eq!(recording.holes.iter().map(|hole| &hole.reason).collect::<Vec<_>>(), [hole]);
    let missing = missing_of(&text_of(&lines), &recording);
    assert!(missing[0] == 0 && missing[1] <= 4_000 && missing[2] == 0, "{missing:?}");
}

/// One bit in the length of a piece: the rest of the sector was lost, up to 773 lines.
#[test]
fn breaking_a_length_that_wears_out_costs_one_piece() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines);
    for bit in 0..8 * LENGTH_BYTES {
        let start = 3 * SECTOR_BYTES + HEADER_BYTES;
        machine.chip.bytes[start + bit / 8] ^= 1 << (bit % 8);
        let recording = machine.read();
        machine.chip.bytes[start + bit / 8] ^= 1 << (bit % 8);
        let missing = missing_of(&text_of(&lines), &recording);
        assert!(missing[0] == 0 && missing[1] <= 4_000 && missing[2] == 0, "{bit}: {missing:?}");
        assert_eq!((recording.damaged.len(), recording.damaged[0].0), (1, 3));
    }
}

/// The recorder of a machine on this flash, that has nothing else.
fn recorder_on<'flash>(
    flash: &'flash RefCell<CutFlash>,
    machine: &Machine,
) -> Result<Recorder<firmware::Log<'flash, CutFlash>, simulated::Flash>, FlashError> {
    let sectors = (flash.borrow().bytes.len() / SECTOR_BYTES) as u32;
    let sealer = Sealer::new(machine.numbers.saved(), machine.numbers.clone());
    Recorder::new(firmware::Log { flash, start: 0, sectors }, sealer)
}

/// Five sectors were written, then nothing any more, not even after three restarts: 250 good ones were left.
#[test]
fn breaking_a_worn_sector_is_left_for_the_next_one() {
    let lines: Vec<String> = lines_of_a_flight(1, 6_000).collect();
    for wear in Wear::ALL {
        for flights in [1, 4] {
            let machine = Machine::new(1);
            let flash = RefCell::new(CutFlash::new(60));
            // One alone, a row of them, and the last one.
            flash.borrow_mut().wear = [5, 9, 10, 11, 12, 13, 14, 59].map(|n| (n, wear)).into();
            for flight in lines.chunks(lines.len() / flights) {
                let mut recorder = recorder_on(&flash, &machine).unwrap();
                // Six worn sectors one after the other take two lines: the first one says so, and waits.
                let refused = flight.iter().filter_map(|line| recorder.write_line(line).err());
                assert!(refused.count() <= 1);
                recorder.save().unwrap();
            }
            let recording = read_chip(&flash.borrow().bytes, machine.first);
            let missing = missing_of(&text_of(&lines), &recording);
            assert!(missing.iter().all(|bytes| *bytes == 0), "{wear:?}: {missing:?}");
            assert!(recording.holes.iter().all(|hole| hole.reason == STARTS_AGAIN), "{wear:?}");
            assert_eq!(recording.holes.len(), flights - 1);
        }
    }
}

/// The chip is a ring: the worn sector comes back at each turn, and after each restart. Its mark stays, and whoever reads the chip sees it.
#[test]
fn derived_a_sector_that_is_worn_is_tried_once_and_told() {
    let lines: Vec<String> = lines_of_a_flight(1, 9_000).collect();
    for wear in [Wear::NotErased, Wear::BitsStay] {
        let machine = Machine::new(1);
        let flash = RefCell::new(CutFlash::new(8));
        flash.borrow_mut().wear.insert(3, wear);
        for flight in lines.chunks(1_500) {
            let mut recorder = recorder_on(&flash, &machine).unwrap();
            for line in flight {
                recorder.write_line(line).unwrap();
            }
            recorder.save().unwrap();
        }
        let flash = flash.borrow();
        assert!(flash.erases[&3] == 1 && flash.erases[&4] > 3, "{:?}", flash.erases);
        let recording = read_chip(&flash.bytes, machine.first);
        assert_eq!(recording.damaged, [(3, "worn out: the recorder went past it")]);
        let end = recording.text.len() - 4 * SECTOR_BYTES;
        assert!(text_of(&lines).ends_with(&recording.text[end..]));
    }
}

/// A chip that was too cold for an hour refused each erase, and took the marks: it is not lost for that.
#[test]
fn neutral_a_chip_whose_sectors_are_all_marked_is_used_again() {
    let mut machine = Machine::new(16);
    for sector in machine.chip.bytes.chunks_mut(SECTOR_BYTES) {
        sector[..HEADER_BYTES].copy_from_slice(&WORN_OUT);
    }
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    machine.record(&lines);
    let recording = machine.read();
    assert!(recording.text == text_of(&lines) && recording.holes.is_empty());
}

/// The program went on with a chip that took nothing: fifteen seconds of flight filled 120 KB of memory. The last lines stay, the log says how many
/// bytes are gone, and the minutes before are still there: trying one sector after the other does not go around the ring.
#[test]
fn breaking_a_chip_that_takes_nothing_for_a_while_does_not_fill_the_memory() {
    let lines: Vec<String> = lines_of_a_flight(1, 6_000).collect();
    let ([before, during], after) = ([&lines[..1_000], &lines[1_000..4_000]], &lines[4_000..]);
    let machine = Machine::new(1);
    let flash = RefCell::new(CutFlash::new(64));
    let mut recorder = recorder_on(&flash, &machine).unwrap();
    for line in before {
        recorder.write_line(line).unwrap();
    }
    flash.borrow_mut().wear = (0..64).map(|sector| (sector, Wear::Dead)).collect();
    let refused: Vec<_> =
        during.iter().filter_map(|line| recorder.write_line(line).err()).collect();
    assert!(refused.len() > 2_900);
    assert!(refused.iter().all(|reason| *reason == NotWritten::Flash(FlashError::WornOut)));
    flash.borrow_mut().wear.clear();
    for line in after {
        recorder.write_line(line).unwrap();
    }
    recorder.save().unwrap();

    let recording = read_chip(&flash.borrow().bytes, machine.first);
    let missing = missing_of(&text_of(&lines), &recording);
    let in_memory = text_of(during).len() - missing[1];
    assert!(missing[0] == 0 && missing[2] == 0 && in_memory < 3 * 4_000, "{missing:?}");
    let told = format!("{} bytes of the log are lost here: the chip refused them", missing[1]);
    assert_eq!(recording.holes.iter().map(|hole| &hole.reason).collect::<Vec<_>>(), [&told]);
}

/// Nobody knows where the log ends on a chip that does not answer: one that started again from its first sector would erase the last flight.
#[test]
fn breaking_a_chip_that_does_not_answer_starts_no_log() {
    let flash = RefCell::new(CutFlash::new(4));
    flash.borrow_mut().wear = (0..4).map(|sector| (sector, Wear::NotRead)).collect();
    assert_eq!(recorder_on(&flash, &Machine::new(1)).err(), Some(FlashError::WornOut));
}

/// The power goes in the middle of a flight: half a line is written, and the other half was in the memory. Then the machine flies again.
#[test]
fn breaking_two_flights_do_not_share_a_line() {
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut machine = Machine::new(16);
    let sealer = Sealer::new(machine.numbers.saved(), machine.numbers.clone());
    let mut recorder = Recorder::new(&mut machine.chip, sealer).unwrap();
    for line in &lines[..1_000] {
        recorder.write_line(line).unwrap();
    }
    machine.record(&lines[1_000..]);
    let recording = machine.read();
    let reasons = recording.holes.iter().map(|hole| hole.reason.as_str());
    assert!(reasons.eq([STARTS_AGAIN]));
    let missing = missing_of(&text_of(&lines), &recording);
    assert!(missing[0] == 0 && (1..4_000).contains(&missing[1]) && missing[2] == 0, "{missing:?}");
}

/// Flights, cuts of power, a ring that is full, then a thief and time that erase, change and move sectors: whatever is left, the log holds nothing
/// that the machine did not say, and each hole is told.
#[test]
fn derived_no_damage_makes_a_line_that_nobody_said() {
    for seed in 0..60 {
        let mut chance = Simulated::new(seed);
        let mut below = |limit: usize| chance.below(limit as u32).unsigned_abs() as usize;
        let sectors = 4 + below(8);
        let mut machine = Machine::new(sectors);
        let lines: Vec<String> = lines_of_a_flight(seed, 600 * (1 + below(8))).collect();
        for flight in lines.chunks(100 + below(900)) {
            let sealer = Sealer::new(machine.numbers.saved(), machine.numbers.clone());
            let mut recorder = Recorder::new(&mut machine.chip, sealer).unwrap();
            for line in flight {
                recorder.write_line(line).unwrap();
            }
            match below(3) {
                0 => recorder.save().unwrap(),
                1 => machine.chip.cut_the_power(),
                _ => {}
            }
        }
        let whole = machine.read();
        missing_of(&text_of(&lines), &whole);
        for _ in 0..below(4) {
            let start = below(sectors) * SECTOR_BYTES;
            let sector = start..start + SECTOR_BYTES;
            match below(3) {
                0 => machine.chip.bytes[sector].fill(0xFF),
                1 => machine.chip.bytes[start + below(SECTOR_BYTES)] ^= 1 << below(8),
                _ => machine.chip.bytes.copy_within(sector, below(sectors) * SECTOR_BYTES),
            }
        }
        let recording = machine.read();
        let missing = missing_of(&text_of(&lines), &recording);
        // One place more than before where something is missing: it is told, unless it is at one end of the log.
        let count = |missing: &[usize]| {
            missing[1..missing.len() - 1].iter().filter(|bytes| **bytes > 0).count()
        };
        assert!(count(&missing) <= recording.holes.len(), "{seed}: {missing:?}");
    }
}

/// Sectors that wear out one after the other, a chip that is silent for a while, and the power that goes at any moment: the log holds nothing that the
/// machine did not say, each hole is told, and what was saved last is there.
#[test]
fn derived_no_wear_nor_cut_makes_a_line_that_nobody_said() {
    for seed in 0..60 {
        let mut chance = Simulated::new(seed);
        let mut below = |limit: usize| chance.below(limit as u32).unsigned_abs() as usize;
        let sectors = 8 + below(16);
        let machine = Machine::new(1);
        let flash = RefCell::new(CutFlash::new(sectors));
        let lines: Vec<String> = lines_of_a_flight(seed, 6_000).collect();
        let mut last_flight: &[String] = &[];
        for flight in lines.chunks(300 + below(1_000)) {
            // Never half of the chip: that one is at its end.
            if flash.borrow().wear.len() < sectors / 3 {
                let wear = Wear::ALL[below(Wear::ALL.len())];
                flash.borrow_mut().wear.insert(below(sectors), wear);
            }
            let mut recorder = recorder_on(&flash, &machine).unwrap();
            let is_cut = below(2) == 0;
            let steps = is_cut.then(|| 1 + below(20_000) as u32);
            flash.borrow_mut().steps_before_the_cut = steps;
            for line in flight {
                recorder.write_line(line).ok();
            }
            let is_saved = (0..sectors).any(|_| recorder.save().is_ok());
            assert!(is_saved || is_cut, "{seed}");
            flash.borrow_mut().steps_before_the_cut = None;
            last_flight = if is_cut { &[] } else { flight };
        }
        let recording = read_chip(&flash.borrow().bytes, machine.first);
        let missing = missing_of(&text_of(&lines), &recording);
        let holes = missing[1..missing.len() - 1].iter().filter(|bytes| **bytes > 0).count();
        assert!(holes <= recording.holes.len(), "{seed}: {missing:?}");
        let end = &last_flight[last_flight.len().saturating_sub(100)..];
        assert!(recording.text.ends_with(&text_of(end)), "{seed}: the last lines are not there");
    }
}

/// Somebody writes any number in front of each piece: reading 1 MB took a minute and a half.
#[test]
fn breaking_changed_numbers_cost_little() {
    let lines: Vec<String> = lines_of_a_flight(1, 60_000).collect();
    let mut machine = Machine::new(SECTORS);
    machine.record(&lines);
    let whole = machine.read();
    for sector in machine.chip.bytes.chunks_mut(SECTOR_BYTES) {
        let mut place = HEADER_BYTES;
        while let Some(length) = sector.get(place..).and_then(<[u8]>::first_chunk)
            && let Some(length) = piece_length(*length)
        {
            let number = place + LENGTH_BYTES;
            sector[number..number + 4].copy_from_slice(&(1_u32 << 27).to_be_bytes());
            place = number + length;
        }
    }
    let begins = std::time::Instant::now();
    let recording = machine.read();
    // Without optimisation, it takes twenty times longer.
    let most_seconds = if cfg!(debug_assertions) { 60 } else { 2 };
    assert!(begins.elapsed().as_secs() < most_seconds, "{:?}", begins.elapsed());
    assert!(recording.sectors == 0 && recording.damaged.len() == whole.sectors);
}

/// The last numbers that there are, in front of a sector. The next one would be the first one again, and the log would be read upside down.
#[test]
fn breaking_the_last_number_of_all_stops_nothing() {
    for last in [u32::MAX, u32::MAX - 1, u32::MAX / 2 + 1] {
        let mut machine = Machine::new(4);
        machine.chip.bytes[..4].copy_from_slice(&last.to_le_bytes());
        machine.chip.bytes[4..8].copy_from_slice(&(!last).to_le_bytes());
        let lines: Vec<String> = lines_of_a_flight(1, 100).collect();
        machine.record(&lines);
        assert!(machine.read().text == text_of(&lines), "{last}");
    }
}

#[test]
fn neutral_an_empty_chip_and_a_stranger_file_hold_nothing() {
    let first = Machine::new(1).first;
    for bytes in [vec![0xFF; 8 * SECTOR_BYTES], vec![0; 8 * SECTOR_BYTES], b"short".to_vec()] {
        let Recording { text, sectors, holes, damaged } = read_chip(&bytes, first.clone());
        assert!(text.is_empty() && sectors == 0 && holes.is_empty() && damaged.is_empty());
    }
}

#[test]
fn inverse_after_a_restart_the_log_goes_on() {
    let lines: Vec<String> = lines_of_a_flight(1, 1_000).collect();
    let mut machine = Machine::new(16);
    machine.record(&lines[..400]);
    machine.record(&lines[400..]);
    let recording = machine.read();
    assert_eq!(recording.holes, [Hole { line: 401, reason: STARTS_AGAIN.to_owned() }]);
    assert_eq!(missing_of(&text_of(&lines), &recording), [0, 0, 0]);
}

#[test]
fn derived_a_full_chip_keeps_the_end_of_the_log() {
    // The log ends in another sector each time: its start is not at the start of the chip.
    for count in [6_000, 6_300, 6_600, 6_900] {
        let lines: Vec<String> = lines_of_a_flight(1, count).collect();
        let mut machine = Machine::new(4);
        machine.record(&lines);
        let recording = machine.read();
        assert_eq!(recording.sectors, 4);
        let text = recording.text.strip_prefix(CUT.as_bytes()).unwrap();
        assert!(text_of(&lines).ends_with(text), "{count} lines");
        assert!(text.len() > 8 * SECTOR_BYTES);
        assert!(recording.holes.is_empty() && recording.damaged.is_empty());
    }
}

#[test]
fn derived_a_line_longer_than_a_sector_is_kept_whole() {
    let mut noise = Simulated::new(9);
    let mut letter = || char::from(b'!' + noise.below(90).unsigned_abs() as u8);
    let line: String = (0..30_000).map(|_| letter()).collect();
    let mut machine = Machine::new(16);
    machine.record(std::slice::from_ref(&line));
    assert!(machine.read().text == text_of(&[line]));
}

const EXPECTED_OF_A_BOARD: [&str; 3] = [
    "24000 lines went through the board: 1595065 bytes",
    "1595065 bytes of them come back, from 94 sectors",
    "a recorder on the computer writes the same, to the last byte",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(114, None, |cable, flash| {
        let places = firmware::Places { keys_start: 0, log_start: 2 * 4096, log_sectors: 112 };
        firmware::run(cable, flash, &places)
    });
    let told = on_a_board::fly(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}

/// The chip refuses once, in the middle of a piece, and works again: the machine did not stop, and no line is lost.
#[test]
fn inverse_a_write_that_fails_once_loses_no_line() {
    let first = first(&simulated::pairing_key().unwrap()).unwrap();
    let flash = RefCell::new(CutFlash::new(30));
    let log = firmware::Log { flash: &flash, start: 0, sectors: 30 };
    let numbers = simulated::Flash::new(first.clone());
    let mut recorder = Recorder::new(log, Sealer::new(numbers.saved(), numbers)).unwrap();
    let lines: Vec<String> = lines_of_a_flight(1, 2_000).collect();
    let mut refused = 0;
    for (number, line) in lines.iter().enumerate() {
        if number % 500 == 250 {
            flash.borrow_mut().steps_before_the_cut = Some(100);
        }
        if recorder.write_line(line).is_err() {
            flash.borrow_mut().steps_before_the_cut = None;
            refused += 1;
        }
    }
    recorder.save().unwrap();
    let recording = read_chip(&flash.borrow().bytes, first);
    assert_eq!((refused, recording.damaged.len()), (4, 4));
    assert!(recording.text == text_of(&lines));
}

/// The power goes in the middle of a piece: what was written before stays, and the log goes on after it.
#[test]
fn passing_a_recorder_whose_power_is_cut_keeps_what_was_written() {
    let first = first(&simulated::pairing_key().unwrap()).unwrap();
    let flash = RefCell::new(CutFlash::new(2 + 30));
    let mut chance = Simulated::new(6);
    let mut lines = lines_of_a_flight(1, 20_000);
    let mut kept = Vec::new();
    for _ in 0..40 {
        flash.borrow_mut().steps_before_the_cut = None;
        let (keys, present) = key_sectors::KeySectors::open(&flash, 0).unwrap();
        let log = firmware::Log { flash: &flash, start: 2 * 4096, sectors: 30 };
        let sealer = Sealer::new(present.unwrap_or(first.clone()), keys);
        let mut recorder = Recorder::new(log, sealer).unwrap();
        flash.borrow_mut().steps_before_the_cut = Some(1 + chance.below(1_200).cast_unsigned());
        let mut written = Vec::new();
        while let Some(line) = lines.next()
            && recorder.write_line(&line).is_ok()
        {
            written.push(line);
        }
        // The text that waited in the memory went with the power, less than two pieces of it.
        let lost_lines = 2 * 4_000 / 70;
        kept.extend(written.into_iter().rev().skip(lost_lines).rev());
    }
    let recording = read_chip(&flash.borrow().bytes[2 * 4096..], first.clone());
    let text = String::from_utf8(recording.text).unwrap();
    let start = kept.iter().position(|line| text.contains(line.as_str())).unwrap();
    assert!(kept.len() - start > 500, "{} of {}", kept.len() - start, kept.len());
    for line in &kept[start..] {
        assert!(text.contains(line.as_str()), "{line}");
    }
}
