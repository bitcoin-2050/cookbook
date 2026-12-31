use bitcoin2050_zstd::DecodeError;

use super::*;
use listener::{Heard, Incomplete};
use sealed::Refusal;

/// One radio that speaks, and another one that listens to it.
fn pair(who: u8) -> (Speaker<Flash>, Listener) {
    let first = first_key().unwrap();
    let mut listener = Listener::new(WORDS);
    listener.add(who, first.clone());
    (speaker(who, &first, WORDS), listener)
}

fn report_of(who: u8, report: &str) -> Heard {
    Heard { who, report: report.to_owned(), is_late: false }
}

fn long_report() -> String {
    let mut chance = Simulated::new(1);
    let mut line = |number| {
        format!("Person {number}: pulse {}, É, {} m. ", chance.below(200), chance.below(9_000))
    };
    (0..60).map(&mut line).collect()
}

#[test]
fn passing_each_report_of_the_morning_takes_one_message() {
    let (mut speaker, mut listener) = pair(2);
    for (_, report) in REPORTS {
        let messages = speaker.say(report).unwrap();
        assert_eq!(messages.len(), 1, "{report}");
        assert!(messages[0].len() * 3 < report.len() * 2);
        assert!(messages[0].len() <= LARGEST_MESSAGE_BYTES);
        let heard = listener.receive(&messages[0]).unwrap();
        assert_eq!(heard, Some(report_of(2, report)));
    }
}

#[test]
fn breaking_a_message_changed_anywhere_shows_nothing() {
    let (mut speaker, mut listener) = pair(2);
    let message = speaker.say(REPORTS[2].1).unwrap().remove(0);
    for place in 0..message.len() {
        let mut changed = message.clone();
        changed[place] ^= 1;
        let reason = listener.receive(&changed).unwrap_err();
        let is_expected = match place {
            0 => reason == NotShown::Unknown,
            _ => reason == NotShown::Refused(Refusal::WrongSeal),
        };
        assert!(is_expected, "byte {place}: {reason:?}");
    }
    assert!(listener.receive(&message).unwrap().is_some());
}

#[test]
fn breaking_one_of_the_team_does_not_speak_for_another() {
    let (mut speaker, _) = pair(2);
    let (_, mut listener) = pair(2);
    listener.add(3, first_key().unwrap());
    let mut message = speaker.say("everyone home").unwrap().remove(0);
    for who in [2, 3] {
        message[0] = who;
        assert_eq!(listener.receive(&message), Err(NotShown::Refused(Refusal::WrongSeal)));
    }
    assert_eq!(listener.receive(&[]), Err(NotShown::Unknown));
}

#[test]
fn breaking_a_radio_with_other_words_does_not_read_another_report() {
    let first = first_key().unwrap();
    let message = speaker(2, &first, WORDS).say(REPORTS[2].1).unwrap().remove(0);
    let mut listener = Listener::new(&WORDS.replace("knows name", "gives name"));
    listener.add(2, first);
    let reason = listener.receive(&message).unwrap_err();
    let expected = matches!(reason, NotShown::OtherWords(DecodeError::ChecksumMismatch { .. }));
    assert!(expected, "{reason:?}");
}

#[test]
fn breaking_a_lost_radio_opens_nothing_of_the_past_and_is_forgotten() {
    let (mut speaker, mut listener) = pair(2);
    let messages: Vec<Vec<u8>> =
        (0..100).flat_map(|_| speaker.say("at the hut").unwrap()).collect();
    for message in &messages {
        listener.receive(message).unwrap();
    }
    let mut thief = Archive::new(listener.saved(2).unwrap().clone());
    assert!(messages.iter().all(|message| thief.open(&message[1..]) == Err(Refusal::WrongSeal)));
    listener.forget(2);
    let message = speaker.say("at the hut").unwrap().remove(0);
    assert_eq!(listener.receive(&message), Err(NotShown::Unknown));
}

#[test]
fn neutral_a_message_that_comes_by_three_ways_is_read_once() {
    let (mut speaker, mut listener) = pair(2);
    let messages = speaker.say(REPORTS[0].1).unwrap();
    assert!(listener.receive(&messages[0]).unwrap().is_some());
    assert_eq!(listener.receive(&messages[0]).unwrap(), None);
    assert_eq!(listener.receive(&messages[0]).unwrap(), None);
    // And after a new battery.
    let mut restarted = Listener::new(WORDS);
    restarted.add(2, listener.saved(2).unwrap().clone());
    assert_eq!(restarted.receive(&messages[0]).unwrap(), None);
}

#[test]
fn inverse_a_long_report_comes_back_from_its_parts_in_any_order() {
    let report = long_report();
    let (mut speaker, mut listener) = pair(3);
    speaker.say("at the hut").unwrap();
    let messages = speaker.say(&report).unwrap();
    assert!(messages.len() > 1);
    assert!(messages.iter().all(|message| message.len() <= LARGEST_MESSAGE_BYTES));
    let (first, others) = messages.split_first().unwrap();
    for message in others.iter().rev() {
        assert_eq!(listener.receive(message).unwrap(), None);
    }
    let incomplete: Vec<Incomplete> = listener.incomplete().collect();
    let [Incomplete { who: 3, report: came }] = incomplete.as_slice() else {
        panic!("{incomplete:?}")
    };
    assert!(came.starts_with("[…]") && report.ends_with(came.trim_start_matches("[…]")));
    // Another report does not mix with the one that waits.
    let other = speaker.say("at the road").unwrap().remove(0);
    assert_eq!(listener.receive(&other).unwrap().unwrap().report, "at the road");
    assert_eq!(listener.receive(first).unwrap(), Some(Heard { who: 3, report, is_late: true }));
    assert_eq!(listener.incomplete().count(), 0);
}

#[test]
fn derived_a_radio_with_a_new_battery_goes_on() {
    let first = first_key().unwrap();
    let flash = Flash::new(first.clone());
    let mut listener = Listener::new(WORDS);
    listener.add(1, first);
    for report in ["at the hut", "at the road", "at the car park"] {
        let sealer = Sealer::new(flash.saved(), flash.clone());
        let message = Speaker::new(1, sealer, WORDS).say(report).unwrap().remove(0);
        let heard = listener.receive(&message).unwrap();
        assert_eq!(heard, Some(report_of(1, report)));
    }
}

/// A radio is behind a ridge while the team says three hundred things, or three thousand: it hears the next one, and says how many it missed.
#[test]
fn passing_a_radio_that_was_away_hears_the_next_message() {
    for missed in [1, 257, 3_000] {
        let first = first_key().unwrap();
        let mut speaker = speaker(2, &first, WORDS);
        let mut listeners = [Listener::new(WORDS), Listener::at_home(WORDS)];
        for _ in 0..missed {
            speaker.say("still searching").unwrap();
        }
        let found = speaker.say("we found them").unwrap().remove(0);
        for (listener, unheard) in listeners.iter_mut().zip([missed.min(63), missed]) {
            listener.add(2, first.clone());
            assert_eq!(listener.receive(&found).unwrap().unwrap().report, "we found them");
            assert_eq!(listener.unheard(2), unheard);
        }
    }
}

/// A part is lost, and the report is said again: it is shown once, and nothing lacks a part any more. Another report that lacks one stays, until
/// somebody sets it aside.
#[test]
fn inverse_a_report_said_again_is_not_waited_for_any_more() {
    let (mut speaker, mut listener) = pair(2);
    let (report, other) = (long_report(), long_report().replace("pulse", "oxygen"));
    for report in [&report, &other] {
        let parts = speaker.say(report).unwrap();
        for part in &parts[1..] {
            assert_eq!(listener.receive(part).unwrap(), None);
        }
    }
    assert_eq!(listener.incomplete().count(), 2);
    let again = speaker.say(&report).unwrap();
    let shown: Vec<Heard> =
        again.iter().filter_map(|part| listener.receive(part).unwrap()).collect();
    assert_eq!(shown, [report_of(2, &report)]);
    let left: Vec<Incomplete> = listener.incomplete().collect();
    assert!(left.len() == 1 && left[0].report.contains("oxygen"));
    listener.set_aside(2);
    assert_eq!(listener.incomplete().count(), 0);
}

#[test]
fn neutral_the_reports_that_lack_a_part_do_not_fill_the_memory() {
    let (mut speaker, mut listener) = pair(2);
    for number in 0..100 {
        let parts = speaker.say(&format!("{number} {}", long_report())).unwrap();
        assert_eq!(listener.receive(&parts[0]).unwrap(), None);
    }
    let incomplete: Vec<Incomplete> = listener.incomplete().collect();
    assert_eq!(incomplete.len(), 8);
    assert!(incomplete[7].report.starts_with("99 "), "{}", incomplete[7].report);
}

/// It said nothing, without an error: 256 parts are 0 on one byte.
#[test]
fn breaking_a_report_too_long_is_refused_and_a_long_one_is_whole() {
    let mut chance = Simulated::new(3);
    let mut digits = || char::from(b'!' + chance.below(90).cast_unsigned() as u8);
    let noise: String = (0..80_000).map(|_| digits()).collect();
    let (mut speaker, mut listener) = pair(2);
    assert_eq!(speaker.say(&noise), Err(NotSaid::TooLong));
    // One letter twenty thousand times fits in one message, and nobody would open so much at once.
    for report in [&noise[..30_000], &"a".repeat(20_000), ""] {
        let messages = speaker.say(report).unwrap();
        let shown: Vec<Heard> =
            messages.iter().filter_map(|part| listener.receive(part).unwrap()).collect();
        assert_eq!(shown, [report_of(2, report)]);
    }
}

/// The post writes each message that comes in a file. It starts again: from this file and the first keys, it finds the same.
#[test]
fn derived_the_post_finds_everything_again_in_its_log() {
    let first = first_key().unwrap();
    let mut speaker = speaker(2, &first, WORDS);
    let mut log = speaker.say("at the hut").unwrap();
    let parts = speaker.say(&long_report()).unwrap();
    log.push(parts[1].clone());
    log.extend(speaker.say("at the road").unwrap());
    let read = |log: &[Vec<u8>]| {
        let mut post = Listener::at_home(WORDS);
        post.add(2, first.clone());
        let shown: Vec<Heard> =
            log.iter().filter_map(|message| post.receive(message).unwrap()).collect();
        (post, shown)
    };
    let (mut post, shown) = read(&log);
    assert_eq!((shown.len(), post.incomplete().count()), (2, 1));
    // The other parts come after the restart.
    let shown: Vec<Heard> = parts.iter().filter_map(|part| post.receive(part).unwrap()).collect();
    assert_eq!(shown, [Heard { is_late: true, ..report_of(2, &long_report()) }]);
}

const EXPECTED_OF_A_BOARD: [&str; 4] = [
    "the board said 3 reports, 108 bytes each, sealed, twice",
    "a radio on the computer says the same, to the last byte",
    "the board showed 2 reports of the others, once each",
    "a stranger changes one: nothing is shown: changed on the way, or not from the other end",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(9, None, |cable, flash| {
        firmware::run(cable, on_board::ByCable, flash, 0)
    });
    let told = on_a_board::morning(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}
