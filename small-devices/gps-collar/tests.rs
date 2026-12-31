use std::path::PathBuf;

use super::*;
use sealed::Refusal;

fn both_ends() -> (Collar<Flash>, Track) {
    paired(&pairing_key().unwrap()).unwrap()
}

fn add(collar: &mut Collar<Flash>, fixes: &[Fix]) {
    for fix in fixes {
        collar.add(*fix).unwrap();
    }
}

fn walk(collar: &mut Collar<Flash>, track: &mut Track, radio_bytes: usize) -> usize {
    walk_near(collar, track, 100, radio_bytes).unwrap()
}

#[test]
fn passing_one_walk_brings_everything_four_times_smaller() {
    let fixes = weeks_of_an_ibex(1);
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &fixes);
    let bytes = walk(&mut collar, &mut track, usize::MAX);
    assert!(track.fixes().eq(&fixes));
    assert!(bytes * 4 < fixes.len() * PLAIN_FIX_BYTES, "{bytes}");
}

#[test]
fn breaking_who_is_no_ranger_gets_no_answer() {
    let (mut collar, mut track) = both_ends();
    let (_, mut poacher) = both_ends();
    let call = poacher.call(100, random().unwrap()).unwrap();
    let silent = collar.hear(&call, 100, &random().unwrap());
    assert_eq!(silent, Err(Silent::Refused(Refusal::WrongSeal)));
    assert_eq!(
        collar.hear(b"where", 100, &random().unwrap()),
        Err(Silent::Refused(Refusal::TooShort))
    );

    // The true call of a ranger is good for two minutes.
    let call = track.call(100, random().unwrap()).unwrap();
    for (minute, is_answered) in [(97, false), (98, true), (102, true), (103, false)] {
        let answer = collar.hear(&call, minute, &random().unwrap());
        assert_eq!(answer.is_ok(), is_answered, "{minute}");
        assert!(is_answered || answer == Err(Silent::OldCall));
    }
}

#[test]
fn breaking_a_changed_or_repeated_day_is_refused_and_the_track_stays() {
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &weeks_of_an_ibex(1));
    walk(&mut collar, &mut track, 2_000);
    let known = track.fixes().count();
    let call = track.call(100, random().unwrap()).unwrap();
    let answer = collar.hear(&call, 100, &random().unwrap()).unwrap();
    let ask = track.hear(&answer).unwrap();
    let day = collar.hear(&ask, 100, &random().unwrap()).unwrap();
    let mut changed = day.clone();
    *changed.last_mut().unwrap() ^= 1;
    let refusal_of = |track: &mut Track, day: &[u8]| {
        *track.hear(day).unwrap_err().downcast::<Refusal>().unwrap()
    };
    assert_eq!(refusal_of(&mut track, &changed), Refusal::WrongSeal);
    assert_eq!(track.fixes().count(), known);
    track.hear(&day).unwrap();
    assert_eq!(refusal_of(&mut track, &day), Refusal::AlreadySeen);
}

/// The days are sealed in the collar, and the keys that it still has open none of them.
#[test]
fn breaking_a_collar_in_the_snow_does_not_say_where_the_herd_lives() {
    let (mut collar, _) = both_ends();
    add(&mut collar, &weeks_of_an_ibex(1));
    let (days, saved, for_sessions) = collar.memory();
    assert_eq!(days.len(), 20);
    let from_the_other_key = for_sessions.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap();
    for saved in [saved.clone(), from_the_other_key] {
        let mut thief = Archive::new(saved);
        assert!(days.iter().all(|day| thief.open(day) == Err(Refusal::WrongSeal)));
    }
}

#[test]
fn neutral_a_second_walk_on_the_same_day_changes_nothing() {
    let fixes = weeks_of_an_ibex(1);
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &fixes);
    walk(&mut collar, &mut track, usize::MAX);
    walk(&mut collar, &mut track, usize::MAX);
    assert!(track.fixes().eq(&fixes));
}

#[test]
fn inverse_a_day_seen_in_its_middle_is_completed_on_the_next_walk() {
    let fixes = weeks_of_an_ibex(1);
    let noon = fixes.iter().position(|fix| fix[0] >= 3 * MINUTES_PER_DAY + 720).unwrap();
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &fixes[..noon]);
    walk(&mut collar, &mut track, usize::MAX);
    assert!(track.fixes().eq(&fixes[..noon]));
    add(&mut collar, &fixes[noon..]);
    walk(&mut collar, &mut track, usize::MAX);
    assert!(track.fixes().eq(&fixes));
}

/// Two winters without a position, or a GPS that counts from 1970 or gives a wrong year for a moment: nothing is sealed for the days between.
/// Two positions in one minute, of an animal that runs: the second one took the place of the first.
#[test]
fn derived_two_positions_of_one_minute_are_both_on_the_map() {
    let fixes = [[0, 4_512_345, 612_345], [5, 4_512_350, 612_350], [5, 4_512_390, 612_390]];
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &fixes);
    walk(&mut collar, &mut track, usize::MAX);
    assert!(track.fixes().eq(&fixes));
    let known = Known::from_bytes(&track.known().to_bytes()).unwrap();
    assert_eq!((&known, track.to_gpx().matches("<trkpt").count()), (track.known(), 3));
}

#[test]
fn derived_days_without_a_position_take_no_room() {
    let fixes = [[10, 1, 2], [4 * MINUTES_PER_DAY, 3, 4], [29_800_000, 5, 6], [29_800_005, 7, 8]];
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &fixes);
    assert_eq!(collar.memory().0.len(), 2);
    walk(&mut collar, &mut track, usize::MAX);
    assert_eq!(days_of(&track), 3);
    assert!(track.fixes().eq(&fixes));
    let gpx = track.to_gpx();
    assert!(gpx.contains("<trkpt lat=\"0.00001\" lon=\"0.00002\"/>"), "{gpx}");
    assert!(gpx.ends_with("</gpx>\n"));
}

/// The poacher drowns in noise what the ranger asks, records it, and lets it go once the ranger is gone: an answer would say that the animal is
/// here. The ranger who is still there calls again.
#[test]
fn breaking_a_question_kept_back_gets_no_answer_after_the_meeting() {
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &weeks_of_an_ibex(1));
    for (minute, is_answered) in [(110, true), (111, false)] {
        let call = track.call(100, random().unwrap()).unwrap();
        let answer = collar.hear(&call, 100, &random().unwrap()).unwrap();
        let kept_back = track.hear(&answer).unwrap();
        let answer = collar.hear(&kept_back, minute, &random().unwrap());
        assert_eq!(answer.is_ok(), is_answered, "{minute}");
        assert!(is_answered || answer == Err(Silent::HungUp));
    }
    let call = track.call(111, random().unwrap()).unwrap();
    assert!(collar.hear(&call, 111, &random().unwrap()).is_ok());
}

/// Nobody comes for half a year: the memory of the collar does not fill up, and the ranger gets the last three months.
#[test]
fn neutral_half_a_year_without_a_ranger_keeps_three_months() {
    let days = 180;
    let fixes: Vec<Fix> = (0..days).map(|day| [day * MINUTES_PER_DAY, day, -day]).collect();
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &fixes);
    walk(&mut collar, &mut track, usize::MAX);
    assert_eq!(days_of(&track), 93); // and today
    assert!(track.fixes().eq(&fixes[180 - 93..]));
}

/// The battery of the collar is changed, and what was in its memory is gone. The ranger gets each new day, and keeps what he has.
#[test]
fn inverse_a_collar_that_started_again_gives_its_new_days() {
    let fixes = weeks_of_an_ibex(1);
    let key = pairing_key().unwrap();
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap();
    let (flash, for_sessions) = (Flash::new(start), key.for_sessions().unwrap());
    let collar = || Collar::new(Sealer::new(flash.saved(), flash.clone()), for_sessions.clone());
    let (_, mut track) = paired(&key).unwrap();
    for fixes in fixes.chunks(1_000) {
        let mut collar = collar();
        add(&mut collar, fixes);
        walk(&mut collar, &mut track, usize::MAX);
    }
    assert!(track.fixes().eq(&fixes));
}

/// The receiver starts again too, from what it wrote after the last walk.
#[test]
fn inverse_what_the_receiver_knows_goes_through_a_file() {
    let fixes = weeks_of_an_ibex(1);
    let key = pairing_key().unwrap();
    let (mut collar, mut track) = paired(&key).unwrap();
    add(&mut collar, &fixes);
    walk(&mut collar, &mut track, 3_000);
    let mut restarted = restarted(&key, &track).unwrap();
    assert_eq!(restarted.known(), track.known());
    // What came before is not asked again.
    let bytes = walk(&mut collar, &mut restarted, usize::MAX);
    assert!(bytes < 7_000, "{bytes}");
    assert!(restarted.fixes().eq(&fixes));
    assert_eq!(Known::from_bytes(&[]), None);
    let nothing = Known::from_bytes(&Known::default().to_bytes());
    assert_eq!(nothing, Some(Known::default()));
}

/// `track.known`, after a first walk.
fn known_after_a_walk() -> (stage::Stage, PathBuf, Known) {
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &weeks_of_an_ibex(1)[..300]);
    walk(&mut collar, &mut track, usize::MAX);
    let stage = stage::Stage::new("gps-collar").unwrap();
    let file = stage.at("track.known");
    track.known().write(&file).unwrap();
    (stage, file, track.known().clone())
}

#[test]
fn passing_the_next_walk_begins_with_the_file_of_the_last_one() {
    let (stage, file, known) = known_after_a_walk();
    assert_eq!(Known::read(&file).unwrap(), known);
    assert_eq!(Known::read(&stage.at("no-walk-yet")).unwrap(), Known::default());
}

/// The battery of the receiver dies in the middle of a walk, or its disk loses a bit. The beginning of the file was taken for the whole: months were lost,
/// or the map was false, and nobody was told.
#[test]
fn breaking_a_file_that_was_cut_or_changed_anywhere_is_told() {
    let (_stage, file, _) = known_after_a_walk();
    let whole = std::fs::read(&file).unwrap();
    let told = format!(
        "{}: this file was changed on the disk. Remove it, and the collar gives again the days that it still has",
        file.display()
    );
    let is_told = |bytes: &[u8]| {
        std::fs::write(&file, bytes).unwrap();
        Known::read(&file).is_err_and(|error| error.to_string() == told)
    };
    for length in 0..whole.len() {
        assert!(is_told(&whole[..length]), "cut after {length} bytes");
    }
    for place in 0..whole.len() {
        let mut changed = whole.clone();
        changed[place] ^= 1 << (place % 8);
        assert!(is_told(&changed), "a bit of the byte {place}");
    }
    assert!(!is_told(&whole));
}

#[cfg(unix)]
#[test]
fn breaking_a_disk_that_is_full_leaves_the_walk_before() {
    let name = "tests::breaking_a_disk_that_is_full_leaves_the_walk_before";
    let Some(folder) = little_room::folder_with_little_room(name, |_| ()) else { return };
    let file = folder.join("track.known");
    let (mut collar, mut track) = both_ends();
    let fixes = weeks_of_an_ibex(1);
    add(&mut collar, &fixes[..300]);
    walk(&mut collar, &mut track, usize::MAX);
    track.known().write(&file).unwrap();
    let before = track.known().clone();
    // Too many positions for the room that is left.
    for months in 0..4 {
        let later = |fix: &Fix| [fix[0] + months * 21 * MINUTES_PER_DAY, fix[1], fix[2]];
        add(&mut collar, &fixes[300..].iter().map(later).collect::<Vec<Fix>>());
        walk(&mut collar, &mut track, usize::MAX);
    }
    assert!(track.known().to_bytes().len() > little_room::TOO_MUCH_BYTES);
    let error = track.known().write(&file).unwrap_err().to_string();
    assert!(error.starts_with(&format!("{}: File too large", file.display())), "{error}");
    assert_eq!(Known::read(&file).unwrap(), before);
}

/// The battery is dead for good: the animal gets another collar, under the name of the first one. Its days begin at the number zero.
#[test]
fn breaking_a_new_collar_does_not_wait_for_the_numbers_of_the_old_one() {
    let fixes = weeks_of_an_ibex(1);
    let (before, after) = fixes.split_at(fixes.len() / 2);
    let (mut collar, mut track) = both_ends();
    add(&mut collar, before);
    walk(&mut collar, &mut track, usize::MAX);
    let key = pairing_key().unwrap();
    let (mut collar, _) = paired(&key).unwrap();
    add(&mut collar, after);
    let mut track = restarted(&key, &track).unwrap();
    walk(&mut collar, &mut track, usize::MAX);
    assert!(track.fixes().eq(&fixes));
}

/// Three days did not come. A line between their two ends would show a way that nobody saw.
#[test]
fn breaking_the_map_draws_no_line_over_a_hole() {
    let steps = |start: i32| (0..4).map(move |step| [start + 5 * step, step, step]);
    let fixes: Vec<Fix> = steps(0).chain(steps(30)).chain(steps(3 * MINUTES_PER_DAY)).collect();
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &fixes);
    walk(&mut collar, &mut track, usize::MAX);
    let gpx = track.to_gpx();
    let (_, gpx) = gpx.split_once("<trkseg>").unwrap();
    // From 00:15 to 00:30 it is one way still.
    let points: Vec<usize> =
        gpx.split("<trkseg>").map(|part| part.matches("<trkpt").count()).collect();
    assert_eq!(points, [8, 4]);
}

/// The poacher recorded the call of last week, without any key, and sends it while the ranger is there. Then the call of today.
#[test]
fn neutral_an_old_call_does_not_take_the_place_of_the_ranger() {
    let (mut collar, mut track) = both_ends();
    add(&mut collar, &weeks_of_an_ibex(1));
    let old_calls: Vec<Vec<u8>> =
        (0..5).map(|minute| track.call(minute, random().unwrap()).unwrap()).collect();
    let call = track.call(100, random().unwrap()).unwrap();
    let answer = collar.hear(&call, 100, &random().unwrap()).unwrap();
    for old_call in &old_calls {
        assert_eq!(collar.hear(old_call, 100, &random().unwrap()), Err(Silent::OldCall));
    }
    assert_eq!(collar.hear(&call, 100, &random().unwrap()), Ok(answer.clone()));
    let ask = track.hear(&answer).unwrap();
    track.hear(&collar.hear(&ask, 100, &random().unwrap()).unwrap()).unwrap();
    assert!(track.fixes().count() > 0);
    // The ranger is still there, and his call says nothing more to who sends it again.
    let silent = collar.hear(&call, 100, &random().unwrap());
    assert_eq!(silent, Err(Silent::Refused(Refusal::AlreadySeen)));
}

const EXPECTED_OF_A_BOARD: [&str; 5] = [
    "first walk: 6612 bytes, 15 days",
    "second walk: 3184 bytes, 21 days",
    "5496 positions went through the board, none is missing",
    "a poacher calls: silence",
    "a call of an hour ago: silence",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(3, None, |cable, flash| {
        firmware::run(cable, flash, 0, |bytes| getrandom::fill(bytes).unwrap())
    });
    let told = on_a_board::three_weeks(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}
