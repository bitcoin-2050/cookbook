use super::*;
use std::path::PathBuf;

use office::Missing;
use sealed::Refusal;

fn both_ends() -> (Reporter<Flash>, Voyage<Flash>) {
    paired(&pairing_key().unwrap()).unwrap()
}

fn office_of(key: &PairingKey) -> Voyage<Flash> {
    paired(key).unwrap().1
}

/// The messages of these reports, that the satellite takes at once.
fn messages_of(reporter: &mut Reporter<Flash>, reports: &[Report]) -> Vec<Vec<u8>> {
    for report in reports {
        reporter.add(*report).unwrap();
    }
    reporter.close_message().unwrap();
    let mut messages = Vec::new();
    reporter.send(|message| {
        messages.push(message.to_vec());
        true
    });
    messages
}

fn refusal_of(voyage: &mut Voyage<Flash>, message: &[u8]) -> Refusal {
    *voyage.receive(message).unwrap_err().downcast().unwrap()
}

#[test]
fn passing_every_message_is_full_and_fits() {
    let reports = voyage(1, 600);
    let (mut reporter, mut voyage) = both_ends();
    let messages = messages_of(&mut reporter, &reports);
    let (_, full) = messages.split_last().unwrap();
    assert!(full.iter().all(|message| (320..=LARGEST_MESSAGE_BYTES).contains(&message.len())));
    assert!(messages.len() * 5 < 600 / (LARGEST_MESSAGE_BYTES / PLAIN_REPORT_BYTES) * 2);
    for message in &messages {
        voyage.receive(message).unwrap();
    }
    assert!(voyage.reports().eq(&reports));
}

#[test]
fn breaking_a_message_changed_cut_or_sent_again_is_refused() {
    let (mut reporter, mut voyage) = both_ends();
    let messages = messages_of(&mut reporter, &self::voyage(1, 200));
    for place in 0..messages[0].len() {
        let mut changed = messages[0].clone();
        changed[place] ^= 1;
        assert_eq!(refusal_of(&mut voyage, &changed), Refusal::WrongSeal, "byte {place}");
    }
    assert_eq!(refusal_of(&mut voyage, &messages[0][..100]), Refusal::WrongSeal);
    assert_eq!((voyage.reports().count(), voyage.position_at(1_000)), (0, None));
    for message in &messages {
        voyage.receive(message).unwrap();
    }
    for _ in 0..2 {
        for message in &messages {
            assert_eq!(refusal_of(&mut voyage, message), Refusal::AlreadySeen);
        }
        voyage = restarted(voyage).unwrap();
    }
}

#[test]
fn breaking_another_ship_does_not_speak_for_this_one() {
    let (_, mut voyage) = both_ends();
    let (mut other_ship, _) = both_ends();
    let message = messages_of(&mut other_ship, &self::voyage(1, 10)).remove(0);
    assert_eq!(refusal_of(&mut voyage, &message), Refusal::WrongSeal);
}

#[test]
fn neutral_the_order_of_the_messages_does_not_count() {
    let reports = voyage(1, 600);
    let (mut reporter, mut voyage) = both_ends();
    for message in messages_of(&mut reporter, &reports).iter().rev() {
        voyage.receive(message).unwrap();
    }
    assert!(voyage.reports().eq(&reports));
}

const USUAL: Report = [720, 3_870_000, -920_000, 120, 225, 140, 101_500];
const ALARM: Report = [720, 3_870_000, -920_000, 0, 225, 140, 101_500];

/// The usual report of noon, then, in the same minute, the one that says that water comes in. The office kept the second one alone, and missed none.
#[test]
fn passing_two_reports_of_one_minute_are_two_reports() {
    let (mut reporter, mut voyage) = both_ends();
    for message in messages_of(&mut reporter, &[USUAL, ALARM]) {
        voyage.receive(&message).unwrap();
    }
    let later = messages_of(&mut reporter, &[ALARM]);
    voyage.receive(&later[0]).unwrap();
    assert!(voyage.reports().eq(&[USUAL, ALARM, ALARM]));
    assert_eq!(voyage.missing(), Missing::default());
}

/// The battery is changed, and the box counts its minutes from zero: its new reports took the place of the first days of the voyage.
#[test]
fn neutral_a_box_without_the_time_writes_over_nothing_when_it_starts_again() {
    let key = pairing_key().unwrap();
    let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
    let mut voyage = office_of(&key);
    let reports = self::voyage(1, 100);
    for _ in 0..3 {
        let sealer = Sealer::new(flash.saved(), flash.clone());
        let mut reporter = Reporter::new(sealer, Waiting::default());
        for message in messages_of(&mut reporter, &reports) {
            voyage.receive(&message).unwrap();
        }
    }
    assert!(voyage.reports().eq(reports.iter().chain(&reports).chain(&reports)));
    assert!(voyage.clock_went_back().eq([&reports[0], &reports[0]]));
}

/// The box leaves out up to fifteen numbers each time that it starts: they were told as messages to ask for, and nobody ever had them.
#[test]
fn derived_the_numbers_that_a_box_leaves_out_are_not_told_as_lost() {
    let key = pairing_key().unwrap();
    let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
    let mut voyage = office_of(&key);
    let mut messages = Vec::new();
    for _ in 0..3 {
        let sealer = Sealer::new(flash.saved(), flash.clone());
        let mut reporter = Reporter::new(sealer, Waiting::default());
        messages.push([USUAL, ALARM, USUAL].map(|report| messages_of(&mut reporter, &[report])));
    }
    let lost = messages[1][1].remove(0);
    for message in messages.iter().flatten().flatten() {
        voyage.receive(message).unwrap();
    }
    assert_eq!(voyage.missing(), Missing { messages: 1, at_most_more: 2 * 13 });
    let came = voyage.receive(&lost).unwrap();
    assert_eq!((came.number, came.is_late, came.message.since_start), (17, true, 1));
    assert_eq!(voyage.missing(), Missing { messages: 0, at_most_more: 2 * 13 });
}

/// More than 255 messages since the box started: a hole just before one of them is still a message that was sealed.
#[test]
fn derived_after_a_year_at_sea_a_lost_message_is_still_told() {
    let (mut reporter, mut voyage) = both_ends();
    for place in 0..600 {
        let message = messages_of(&mut reporter, &[USUAL]).remove(0);
        if ![255, 500].contains(&place) {
            voyage.receive(&message).unwrap();
        }
    }
    assert_eq!(voyage.missing(), Missing { messages: 2, at_most_more: 0 });
}

/// The office has not the same line `Report` as the ship yet: its messages were lost for good. They wait, and open once it has.
#[test]
fn breaking_a_message_that_the_office_cannot_read_opens_later() {
    let key = pairing_key().unwrap();
    let mut voyage = office_of(&key);
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap();
    let mut sealer = Sealer::new(start.clone(), Flash::new(start));
    let message = sealer.seal(&[0, 1, 2, 3]).unwrap();
    for _ in 0..2 {
        let error = voyage.receive(&message).unwrap_err();
        assert!(error.downcast_ref::<Refusal>().is_none(), "{error}");
    }
    assert_eq!(
        (voyage.reports().count(), restarted(voyage).unwrap().kept().saved().next_number()),
        (0, 0)
    );
}

/// The first message is held up for a month at the satellite company, and the office starts again in between. It is taken, once, and until then
/// the office knows that it is missing.
#[test]
fn inverse_a_message_a_month_late_finds_its_place_after_a_restart() {
    let reports = voyage(1, 100);
    let (mut reporter, mut voyage) = both_ends();
    let messages: Vec<Vec<u8>> =
        reports.iter().flat_map(|report| messages_of(&mut reporter, &[*report])).collect();
    let (first, others) = messages.split_first().unwrap();
    for message in others {
        voyage.receive(message).unwrap();
        assert_eq!(voyage.missing().messages, 1);
        voyage = restarted(voyage).unwrap();
    }
    voyage.receive(first).unwrap();
    assert!(voyage.reports().eq(&reports) && voyage.missing().messages == 0);
    assert_eq!(refusal_of(&mut restarted(voyage).unwrap(), first), Refusal::AlreadySeen);
}

/// Forty of them each second, 800 bytes, took a whole processor of the office.
#[test]
fn breaking_a_false_message_costs_little() {
    let (_, mut voyage) = both_ends();
    let begins = std::time::Instant::now();
    for number in 65_000..66_000_u32 {
        let false_message = [&number.to_be_bytes()[..], &[0; 16]].concat();
        assert_eq!(refusal_of(&mut voyage, &false_message), Refusal::WrongSeal);
    }
    // Without optimisation, it takes twenty times longer.
    let most_seconds = if cfg!(debug_assertions) { 60 } else { 1 };
    assert!(begins.elapsed().as_secs() < most_seconds, "{:?}", begins.elapsed());
}

/// No satellite for a month: the memory of the box does not fill up, and the office knows how much it did not get.
#[test]
fn neutral_a_month_without_a_satellite_keeps_the_last_week() {
    let reports = voyage(1, 2_500);
    let (mut reporter, mut voyage) = both_ends();
    for report in &reports {
        reporter.add(*report).unwrap();
        reporter.send(|_| false);
    }
    let mut messages = messages_of(&mut reporter, &[]);
    assert_eq!(messages.len(), 24);
    for message in messages.drain(..) {
        voyage.receive(&message).unwrap();
    }
    let kept = voyage.reports().count();
    assert!(kept > 1_000 && voyage.reports().eq(&reports[2_500 - kept..]));
    assert!(voyage.missing().messages > 20, "{}", voyage.missing().messages);
}

/// Four weeks at the quay: nothing moves, and reports that say the same thing never fill a message. The office heard nothing for days, as from a box that is
/// dead, and the reports filled the memory of the box.
#[test]
fn breaking_a_ship_that_does_not_move_still_speaks_each_day() {
    for minutes in [10, 1] {
        let count = 28 * 24 * 60 / minutes;
        let reports: Vec<Report> = (0..count)
            .map(|place| {
                [place * minutes, 3_870_000, -920_000, 0, 225, 0, 101_500 + place / 50 % 3]
            })
            .collect();
        let (mut reporter, mut voyage) = both_ends();
        let mut last_heard = 0;
        let mut messages = 0;
        for report in &reports {
            reporter.add(*report).unwrap();
            reporter.send(|message| {
                voyage.receive(message).unwrap();
                last_heard = report[0];
                messages += 1;
                true
            });
            let silence = report[0] - last_heard;
            assert!(silence <= 24 * 60, "nothing for {silence} minutes, at {}", report[0]);
            assert!(
                reporter.waiting().gathered.len() < 144,
                "{} reports gather",
                reporter.waiting().gathered.len()
            );
        }
        // One a day: silence costs no more than that.
        assert!(minutes < 10 || messages <= 28, "{messages} messages");
        reporter.close_message().unwrap();
        reporter.send(|message| voyage.receive(message).is_ok());
        assert!(voyage.reports().eq(&reports));
    }
}

/// A box that measures each hour, after a month at the quay: its battery is changed, and what gathered before is still in its file. The next message left once the
/// new clock had passed the old one, a month later.
#[test]
fn breaking_a_clock_that_goes_back_makes_nobody_wait() {
    let key = pairing_key().unwrap();
    let flash = Flash::new(key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap());
    let before = Waiting { gathered: vec![[30 * 24 * 60, 0, 0, 0, 0, 0, 0]], ..Waiting::default() };
    let mut reporter = Reporter::new(Sealer::new(flash.saved(), flash), before);
    let mut left_at = Vec::new();
    for hour in 0..48 {
        reporter.add([hour * 60, 0, 0, 0, 0, 0, 0]).unwrap();
        reporter.send(|_| {
            left_at.push(hour);
            true
        });
    }
    assert_eq!(left_at, [0, 25]);
}

#[test]
fn inverse_what_the_satellite_refuses_is_sent_first_the_next_time() {
    let reports = voyage(1, 600);
    let (mut reporter, _) = both_ends();
    for report in &reports {
        reporter.add(*report).unwrap();
    }
    let mut tried = Vec::new();
    let left = reporter.send(|message| {
        tried.push(message.to_vec());
        false
    });
    assert!(left > 1);
    reporter.send(|message| {
        tried.push(message.to_vec());
        true
    });
    assert_eq!((tried.len(), &tried[0]), (left + 1, &tried[1]));
    assert_eq!(reporter.send(|_| panic!("every message went")), 0);
}

#[test]
fn derived_the_position_is_that_of_the_last_report_before() {
    let (mut reporter, mut voyage) = both_ends();
    let reports = [[0, 100_000, 0, 0, 0, 0, 0], [10, 200_000, -50_000, 0, 0, 0, 0]];
    voyage.receive(&messages_of(&mut reporter, &reports)[0]).unwrap();
    assert_eq!(voyage.position_at(9), Some((1.0, 0.0)));
    assert_eq!(voyage.position_at(25), Some((2.0, -0.5)));
    // The clock went back: the ship was there at the minute 10, and nowhere yet at the minute 11 of the second count.
    voyage.receive(&messages_of(&mut reporter, &[[0, 300_000, 0, 0, 0, 0, 0]])[0]).unwrap();
    assert_eq!(voyage.position_at(11), Some((2.0, -0.5)));
}

#[test]
fn derived_the_box_on_the_ship_says_nothing_of_what_it_sent() {
    let (mut reporter, _) = both_ends();
    let messages = messages_of(&mut reporter, &voyage(1, 600));
    let mut thief = Archive::new(reporter.memory().clone());
    assert!(messages.iter().all(|message| thief.open(message).is_err()));
}

/// An empty folder, removed at the end.
struct Desk(PathBuf);

impl Desk {
    fn new(name: &str) -> Self {
        let desk = std::env::temp_dir().join(format!("ship-report-{}-{name}", std::process::id()));
        make_folder(&desk).unwrap();
        Self(desk)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The power goes after each thing that the box does, and the satellite takes one message out of three. No report was ever lost, and none is there twice.
#[test]
fn inverse_a_computer_that_is_cut_all_the_time_loses_no_report() {
    let desk = Desk::new("cut");
    let key_file = desk.0.join("box.key");
    let mut voyage = office_of(&new_key(&key_file).unwrap());
    let reports = self::voyage(1, 110);
    let mut tries = 0;
    let mut takes = |message: &[u8]| {
        tries += 1;
        let is_taken = tries % 3 == 0;
        if is_taken {
            voyage.receive(message).unwrap();
        }
        is_taken
    };
    for report in &reports {
        Aboard::start(&key_file).unwrap().add(*report).unwrap();
        Aboard::start(&key_file).unwrap().send(&mut takes).unwrap();
    }
    Aboard::start(&key_file).unwrap().close_message().unwrap();
    while Aboard::start(&key_file).unwrap().send(&mut takes).unwrap() > 0 {}
    assert!(voyage.reports().eq(&reports));
    assert_eq!(voyage.missing().messages, 0);
}

/// The message went, and the power goes before the box wrote it: it leaves again, and counts once.
#[test]
fn neutral_a_message_that_leaves_twice_counts_once() {
    let desk = Desk::new("twice");
    let key_file = desk.0.join("box.key");
    let waiting = desk.0.join("box.key.waiting");
    let mut voyage = office_of(&new_key(&key_file).unwrap());
    let mut aboard = Aboard::start(&key_file).unwrap();
    aboard.add(USUAL).unwrap();
    aboard.close_message().unwrap();
    let before = fs::read(&waiting).unwrap();
    assert_eq!(aboard.send(|message| voyage.receive(message).is_ok()).unwrap(), 0);
    drop(aboard);
    fs::write(&waiting, before).unwrap();
    let mut refusals = Vec::new();
    let left = Aboard::start(&key_file).unwrap().send(|message| {
        refusals.push(refusal_of(&mut voyage, message));
        true
    });
    assert_eq!((left.unwrap(), refusals), (0, vec![Refusal::AlreadySeen]));
    assert!(voyage.reports().eq(&[USUAL]));
}

/// The disk of the ship lost a bit, or the box got another key: it goes on, and what waited under another key is not sent under this one.
#[test]
fn breaking_what_waited_and_is_damaged_goes_aside_and_the_box_goes_on() {
    let desk = Desk::new("damaged");
    let key_file = desk.0.join("box.key");
    let waiting = desk.0.join("box.key.waiting");
    new_key(&key_file).unwrap();
    Aboard::start(&key_file).unwrap().add(USUAL).unwrap();
    let whole = fs::read(&waiting).unwrap();
    for place in 0..whole.len() {
        let mut damaged = whole.clone();
        damaged[place] ^= 1;
        fs::write(&waiting, &damaged).unwrap();
        assert_eq!(Aboard::start(&key_file).unwrap().waiting(), &Waiting::default());
        assert_eq!(fs::read(desk.0.join("box.key.waiting.damaged")).unwrap(), damaged);
        assert!(!waiting.exists());
    }
    fs::write(&waiting, &whole).unwrap();
    assert_eq!(Aboard::start(&key_file).unwrap().waiting().gathered, [USUAL]);
    key_files::forget_key(&key_file).unwrap();
    new_key(&key_file).unwrap();
    assert_eq!(Aboard::start(&key_file).unwrap().waiting(), &Waiting::default());
}

/// What the page shows.
#[test]
fn passing_a_day_in_files_is_whole_in_the_office() {
    let desk = Desk::new("day");
    let folder = desk.0.join("at-sea");
    let told = a_day_in_files(&folder).unwrap();
    assert_eq!(told[0], "144 reports in a day, and the computer started 13 times");
    assert_eq!(told[2], "missing in the office: 0");
    let error = a_day_in_files(&folder).unwrap_err().to_string();
    assert!(error.ends_with("there is a file of this name already: take another name"), "{error}");
}

const EXPECTED_OF_A_BOARD: [&str; 4] = [
    "1008 reports in 7 days went through the board",
    "messages to pay for: 21, 328 bytes each",
    "tries that the satellite did not take: 10",
    "a box on the computer says the same, to the last byte",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(2, None, |cable, flash| firmware::run(cable, flash, 0));
    let told = on_a_board::one_week(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}
