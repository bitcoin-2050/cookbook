//! Passes over a station, with a radio that loses frames, cuts of power, and somebody who has the same antenna.

use std::collections::BTreeSet;

use super::demonstration::{Mission, Noise};
use super::segments::{
    ANSWER_BYTES, CONTENT_BYTES, Lack, PIECE_BYTES, Piece, Segment, Tag, read_answer, runs_of,
    write_answers,
};
use super::*;

const NOT_TRUE: &str = "changed on the way, or not from the other end";
const TOO_LATE: &str = "it comes too late, or it came already";

fn files_of(mission: &Mission, room: usize) -> Vec<String> {
    mission.pass(room).unwrap().files.into_iter().map(|(name, _)| name).collect()
}

/// A pass where all is heard, and whose answers reach the satellite.
fn a_good_pass(mission: &Mission, room: usize) -> Vec<String> {
    let heard = mission.hear(&mission.pass(room).unwrap().frames).unwrap();
    heard.answers.iter().for_each(|answer| mission.answer(answer).unwrap());
    heard.files
}

fn tag(number: u8) -> Tag {
    Tag([number; 6])
}

#[test]
fn passing_the_most_useful_goes_down_first() {
    let mission = Mission::new().unwrap();
    let files = files_of(&mission, 30);
    assert_eq!(files[..3], ["alarms.txt", "power.csv", "coast.index"]);
    // The middle of the photo, then what is around it.
    assert_eq!(files[3], "coast-6.tile");
}

#[test]
fn passing_what_was_lost_comes_again_and_nothing_else() {
    let mission = Mission::new().unwrap();
    let mut frames = mission.pass(16).unwrap().frames; // the alarms, the measures and an index
    let lost: Vec<Vec<u8>> = frames.drain(4..7).collect();
    let heard = mission.hear(&frames).unwrap();
    assert_eq!((heard.incomplete, heard.refused), (1, 0));
    let whole: BTreeSet<&str> = heard.files.iter().map(String::as_str).collect();
    assert_eq!(whole, BTreeSet::from(["alarms.txt", "coast.index"]));
    heard.answers.iter().for_each(|answer| mission.answer(answer).unwrap());
    let next = mission.pass(lost.len()).unwrap();
    assert_eq!(next.files, [("power.csv".to_owned(), lost.len())]);
    assert_eq!(mission.hear(&next.frames).unwrap().files, ["power.csv"]);
    assert!(mission.is_the_same("power.csv"));
}

/// A file that is larger than a pass goes down in several, and starves nobody.
#[test]
fn passing_a_file_larger_than_a_pass_goes_down_in_several() {
    let mission = Mission::new().unwrap();
    let mut passes = 0;
    while !mission.is_the_same("power.csv") {
        a_good_pass(&mission, 5);
        passes += 1;
        assert!(passes < 5, "power.csv never comes");
    }
    assert!(passes > 1);
}

#[test]
fn breaking_a_frame_changed_made_up_or_said_again_is_refused() {
    let mission = Mission::new().unwrap();
    let frames = mission.pass(6).unwrap().frames;
    let mut changed = frames.clone();
    changed.iter_mut().enumerate().for_each(|(place, frame)| frame[place * 40] ^= 1);
    let heard = mission.hear(&changed).unwrap();
    assert_eq!((heard.refused, heard.answers.len()), (6, 0));
    let made_up = [vec![0; FRAME_BYTES], vec![0x5A; FRAME_BYTES], frames[0][..100].to_vec()];
    assert_eq!(mission.hear(&made_up).unwrap().refused, 3);

    assert_eq!(mission.hear(&frames).unwrap().refused, 0);
    let again = mission.hear(&frames).unwrap();
    assert_eq!((again.refused, again.answers.len()), (6, 0));
}

/// Somebody who says "I have it all" in the place of the ground would make the satellite forget its photos.
#[test]
fn breaking_an_answer_that_the_ground_did_not_give_is_refused() {
    let mission = Mission::new().unwrap();
    let frames = mission.pass(40).unwrap().frames;
    let first = mission.hear(&frames[..20]).unwrap().answers.remove(0);
    let mut changed = first.clone();
    changed[60] ^= 1;
    for false_answer in [&changed, &vec![0; FRAME_BYTES], &frames[0]] {
        assert_eq!(mission.answer(false_answer).unwrap_err(), NOT_TRUE);
    }
    mission.answer(&first).unwrap();
    assert_eq!(mission.answer(&first).unwrap_err(), TOO_LATE);
}

/// They stop an answer on its way, and let it go after the next one: it says that parts are missing, which came since.
#[test]
fn breaking_an_answer_that_was_held_back_changes_nothing() {
    let mission = Mission::new().unwrap();
    let frames = mission.pass(15).unwrap().frames;
    // A station that stays on: its two answers have numbers that follow each other.
    let mut ground = mission.ground().unwrap();
    let held = ground.hear(&frames[..5].concat()).unwrap().answers.remove(0);
    let newer = ground.hear(&frames[5..].concat()).unwrap().answers.remove(0);
    mission.answer(&newer).unwrap();
    let before = files_of(&mission, 60);
    assert!(!before.contains(&"power.csv".to_owned()));
    assert_eq!(mission.answer(&held).unwrap_err(), TOO_LATE);
    assert_eq!(files_of(&mission, 60), before);
}

#[test]
fn breaking_a_name_that_leads_out_of_the_folder_is_refused() {
    for name in ["../station.key", "/etc/passwd", "a\\b", "", ".hidden", "a b", &"n".repeat(101)] {
        let expected = format!("{name:?}: a file is called with letters, digits, `-`, `_` and `.`");
        assert_eq!(Segment::pack(name, b"x").unwrap_err(), expected);
    }
    let large = vec![0; (4 << 20) + 1];
    let refusal = Segment::pack("photo.raw", &large).unwrap_err();
    assert_eq!(refusal, "photo.raw: 4194304 bytes at most, cut it in tiles");
}

/// The disk of the station changes a byte of a piece between two passes: the whole file is asked again, and comes right.
#[test]
fn breaking_a_piece_that_the_disk_has_changed_is_asked_again() {
    let mission = Mission::new().unwrap();
    let frames = mission.pass(15).unwrap().frames;
    for answer in mission.hear(&frames[..10]).unwrap().answers {
        mission.answer(&answer).unwrap();
    }
    let pieces = fs::read_dir(mission.stage.at("ground/pieces")).unwrap().next().unwrap().unwrap();
    let mut bytes = fs::read(pieces.path()).unwrap();
    bytes[100] ^= 1;
    fs::write(pieces.path(), bytes).unwrap();
    let heard = mission.hear(&frames[10..]).unwrap();
    assert!(!heard.files.contains(&"power.csv".to_owned()));
    heard.answers.iter().for_each(|answer| mission.answer(answer).unwrap());
    assert_eq!(a_good_pass(&mission, 14), ["power.csv"]);
    assert!(mission.is_the_same("power.csv"));
}

/// A file of the list was erased, another one is too large and a disk has changed the notes: the alarms go down all the same.
#[test]
fn breaking_nothing_on_board_keeps_the_radio_silent() {
    let mission = Mission::new().unwrap();
    a_good_pass(&mission, 3);
    let aboard = |name: &str| mission.stage.at(&format!("aboard/{name}"));
    fs::remove_file(aboard("coast.index")).unwrap();
    fs::write(aboard("power.csv"), vec![0; (4 << 20) + 1]).unwrap();
    fs::write(aboard("said-by-the-ground"), "no tag at all\n").unwrap();
    let pass = mission.pass(20).unwrap();
    assert_eq!(pass.files[0].0, "alarms.txt");
    assert_eq!(pass.troubles.len(), 3, "{:?}", pass.troubles);
    assert!(pass.troubles[0].ends_with("said-by-the-ground: it was changed"));
    assert_eq!(pass.troubles[1], "power.csv: 4194304 bytes at most, cut it in tiles");
    assert!(pass.troubles[2].starts_with("coast.index: "));
}

/// A night without a measure leaves an empty file, and somebody writes a line of the list by hand before the pass.
#[test]
fn breaking_a_wrong_line_of_the_list_keeps_only_its_own_file_on_board() {
    let mission = Mission::new().unwrap();
    let (list, night) = (mission.stage.at("aboard/list.csv"), mission.stage.at("aboard/night.log"));
    let right = fs::read_to_string(&list).unwrap();
    fs::write(&night, "").unwrap();
    fs::write(&list, format!("{right}\nnight.log,500,0,\nphoto.raw,a lot,12,\n")).unwrap();
    let pass = mission.pass(200).unwrap();
    assert_eq!(pass.files[..2], [("alarms.txt".to_owned(), 1), ("night.log".to_owned(), 1)]);
    assert_eq!(pass.files.len(), right.lines().count());
    assert_eq!(pass.troubles.len(), 1, "{:?}", pass.troubles);
    assert!(pass.troubles[0].contains("list.csv: line 18: `a lot`"), "{:?}", pass.troubles);
    let heard = mission.hear(&pass.frames).unwrap();
    assert!(heard.files.contains(&"night.log".to_owned()));
    assert_eq!(fs::read(mission.stage.at("ground/files/night.log")).unwrap(), b"");
}

/// The page says that `bytes` is there to be read, so somebody leaves it empty: the alarm stayed on board. Without its worth, a file would never leave, and
/// this is told.
#[test]
fn passing_a_file_whose_bytes_are_not_written_goes_down() {
    let mission = Mission::new().unwrap();
    fs::write(mission.stage.at("aboard/wheel.txt"), "wheel 3: 91 degrees\n").unwrap();
    let list = |lines: &str| {
        let table = format!("file,worth,bytes,needs\n{lines}");
        fs::write(mission.stage.at("aboard/list.csv"), table).unwrap();
        mission.pass(200).unwrap()
    };
    let pass = list("wheel.txt,1000,,\n");
    assert_eq!((pass.files, pass.troubles), (vec![("wheel.txt".to_owned(), 1)], vec![]));
    let pass = list("wheel.txt,,20,\n");
    assert_eq!(pass.files, []);
    assert!(pass.troubles[0].contains("line 2: `` in the column `worth`"), "{:?}", pass.troubles);
}

#[test]
fn breaking_two_files_that_wait_for_one_another_go_down_all_the_same() {
    let mission = Mission::new().unwrap();
    let list =
        "file,worth,bytes,needs\nalarms.txt,1000,60,power.csv\npower.csv,300,14000,alarms.txt\n";
    fs::write(mission.stage.at("aboard/list.csv"), list).unwrap();
    let pass = mission.pass(200).unwrap();
    assert_eq!(pass.files.len(), 2);
    assert_eq!(pass.files[0].0, "alarms.txt");
    assert!(pass.troubles[0].ends_with("each file goes down alone"), "{:?}", pass.troubles);
}

/// A log that grows leaves a version at each pass: neither end keeps the pieces and the notes of all of them.
#[test]
fn derived_the_versions_of_before_are_forgotten() {
    let mission = Mission::new().unwrap();
    for minute in 0..4 {
        let heard = mission.hear(&mission.pass(5).unwrap().frames).unwrap();
        heard.answers.iter().for_each(|answer| mission.answer(answer).unwrap());
        let mut measures = fs::read(mission.stage.at("aboard/power.csv")).unwrap();
        measures.extend(format!("{minute},8000,18\n").bytes());
        fs::write(mission.stage.at("aboard/power.csv"), measures).unwrap();
    }
    mission.pass(5).unwrap();
    let said = fs::read_to_string(mission.stage.at("aboard/said-by-the-ground")).unwrap();
    // What it has whole, the alarms and the index of the photo: nothing of the four versions of the measures.
    assert_eq!(said.lines().count(), 2, "{said}");
    assert!(said.lines().all(|line| !line.contains(' ')), "{said}");

    let pieces = mission.stage.at("ground/pieces");
    let count = || fs::read_dir(&pieces).unwrap().count();
    assert!(count() > 1);
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 86_400 + 60);
    for entry in fs::read_dir(&pieces).unwrap() {
        let file = fs::File::options().write(true).open(entry.unwrap().path()).unwrap();
        file.set_modified(long_ago).unwrap();
    }
    let heard = mission.hear(&[]).unwrap();
    assert_eq!((count(), heard.incomplete), (0, 0));
}

/// The satellite writes in a file between two passes: the halves of two versions are never put together.
#[test]
fn neutral_a_file_that_changes_between_two_passes_comes_whole() {
    let mission = Mission::new().unwrap();
    let half = mission.pass(8).unwrap().frames;
    for answer in mission.hear(&half).unwrap().answers {
        mission.answer(&answer).unwrap();
    }
    let mut measures = fs::read(mission.stage.at("aboard/power.csv")).unwrap();
    measures.extend(b"900,8123,19\n");
    fs::write(mission.stage.at("aboard/power.csv"), measures).unwrap();
    a_good_pass(&mission, 30);
    assert!(mission.is_the_same("power.csv"));
}

/// The satellite does not hear the answer: it sends the same files again, and the ground keeps what it has.
#[test]
fn neutral_an_answer_that_is_lost_costs_room_and_nothing_else() {
    let mission = Mission::new().unwrap();
    let first = files_of(&mission, 16);
    let frames = mission.pass(16).unwrap().frames;
    assert_eq!(mission.hear(&frames).unwrap().files.len(), 3);
    assert_eq!(files_of(&mission, 16), first);
    let again = mission.hear(&mission.pass(16).unwrap().frames).unwrap();
    assert_eq!((again.files.len(), again.refused), (0, 0));
    again.answers.iter().for_each(|answer| mission.answer(answer).unwrap());
    assert!(!files_of(&mission, 16).contains(&"power.csv".to_owned()));
}

#[test]
fn inverse_a_file_is_opened_as_it_was_packed() {
    let mut noise = Noise(3);
    for size in [0, 1, PIECE_BYTES, 5_000] {
        let bytes: Vec<u8> = (0..size).map(|_| noise.next() as u8).collect();
        let segment = Segment::pack("photo-1.raw", &bytes).unwrap();
        let pieces = (0..segment.parts()).map(|part| Piece::read(&segment.frame(part)).unwrap());
        let pieces: Vec<Piece> = pieces.collect();
        assert!(pieces.iter().all(|piece| piece.tag == segment.tag));
        let packed: Vec<u8> = pieces.into_iter().flat_map(|piece| piece.bytes).collect();
        let opened = Segment::open(segment.tag, &packed).unwrap();
        assert_eq!(opened, ("photo-1.raw".to_owned(), bytes));
        assert!(Segment::open(tag(1), &packed).is_err());
    }
    assert_eq!(Piece::read(&[0; CONTENT_BYTES]), None);
    assert_eq!(Piece::read(&[1; CONTENT_BYTES - 1]), None);
}

#[test]
fn inverse_an_answer_is_read_as_it_was_written() {
    let lacks: Vec<Lack> = (0..40)
        .map(|number| Lack {
            tag: tag(number),
            missing: (0..u16::from(number) % 9).map(|run| (run * 10, run * 10 + 3)).collect(),
        })
        .collect();
    let answers = write_answers(&lacks);
    assert!(answers.len() > 1);
    let read: Vec<Lack> = answers.iter().flat_map(|answer| read_answer(answer).unwrap()).collect();
    assert_eq!(read, lacks);
    // Whatever the size of what is said, down to the last byte of an answer.
    for runs in 0..=20 {
        let missing: Vec<(u16, u16)> = (0..runs).map(|run| (run * 10, run * 10 + 3)).collect();
        let lacks: Vec<Lack> =
            (0..40).map(|number| Lack { tag: tag(number), missing: missing.clone() }).collect();
        let answers = write_answers(&lacks);
        let read = answers.iter().flat_map(|answer| read_answer(answer).unwrap());
        assert_eq!(read.collect::<Vec<Lack>>(), lacks, "{runs} runs");
    }
    assert_eq!(read_answer(&[]), None);
    assert_eq!(read_answer(&[1, 0, 0]), None);
    assert_eq!(read_answer(&[200; ANSWER_BYTES]), None);
}

/// With too many holes, the ground asks for more than it lacks, and never for less.
#[test]
fn derived_an_answer_always_fits_in_a_frame() {
    let holes = runs_of((0..2_000).filter(|part| part % 2 == 1));
    let answers = write_answers(&[Lack { tag: tag(1), missing: holes }]);
    let read = read_answer(&answers[0]).unwrap();
    assert_eq!(read, [Lack { tag: tag(1), missing: vec![(1, 1_999)] }]);
    assert_eq!(runs_of([1, 2, 3, 7, 9, 10]), [(1, 3), (7, 7), (9, 10)]);
}

/// Whoever listens counts frames of one size, and finds no word in them.
#[test]
fn derived_nothing_is_read_on_the_way() {
    let mission = Mission::new().unwrap();
    let frames = mission.pass(200).unwrap().frames;
    let answers = mission.hear(&frames).unwrap().answers;
    for frame in frames.iter().chain(&answers) {
        assert_eq!(frame.len(), FRAME_BYTES);
        for clear in ["wheel", "power.csv", "coast"] {
            assert!(!frame.windows(clear.len()).any(|letters| letters == clear.as_bytes()));
        }
    }
    let different: BTreeSet<&Vec<u8>> = frames.iter().collect();
    assert_eq!(different.len(), frames.len());
}

/// However the radio behaves, everything ends on the ground as it was on board, with the power cut at both ends after each step.
#[test]
fn derived_everything_comes_down_whatever_the_radio_loses() {
    for seed in 1..=5 {
        let mission = Mission::new().unwrap();
        let mut noise = Noise(seed);
        let mut passes = 0;
        loop {
            let mut frames = mission.pass(40).unwrap().frames;
            if frames.is_empty() {
                break;
            }
            frames.retain(|_| noise.next() % 10 < 6);
            for answer in mission.hear(&frames).unwrap().answers {
                if noise.next().is_multiple_of(3) {
                    mission.answer(&answer).unwrap();
                }
            }
            passes += 1;
            assert!(passes < 100, "seed {seed}: it never ends");
        }
        let board = fs::read_dir(mission.stage.at("ground/files")).unwrap().count();
        assert_eq!(board, 15, "seed {seed}");
        assert!(mission.is_the_same("coast-12.tile") && mission.is_the_same("power.csv"));
    }
}
