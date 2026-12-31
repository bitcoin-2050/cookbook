use std::fs;
use std::net::TcpListener;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_private_line::{CallError, Door, OwnKey, PeopleInFolder, serve};

use super::*;
use crate::attacker::Attack;
use crate::demonstration::{CARD, ROOM_BYTES, Yard};
use crate::night::{
    Calls, Catalogue, Journal, OLDEST_WORD, OnBoard, Place, last_known, lines_after, number_of,
    packs_to_use,
};

fn journal_of(yard: &Yard, bus: &str) -> String {
    fs::read_to_string(yard.folder.join(format!("journals/{bus}.csv"))).unwrap_or_default()
}

fn on_board(yard: &Yard) -> Vec<String> {
    let packs = packs_to_use(&yard.folder.join("on-board")).unwrap();
    packs.iter().map(|pack| pack.file_stem().unwrap().to_str().unwrap().to_owned()).collect()
}

/// Each pack that the list of tonight names, with what it holds.
fn packs_on_board(yard: &Yard) -> Vec<(String, String)> {
    let packs = packs_to_use(&yard.folder.join("on-board")).unwrap();
    let texts = packs.iter().map(|pack| fs::read_to_string(pack).unwrap());
    on_board(yard).into_iter().zip(texts).collect()
}

fn a_catalogue(folder: &Path, rows: &[(&str, &str, &str, &str)]) {
    fs::create_dir_all(folder.join("packs")).unwrap();
    let mut list = vec!["name,worth,needs".to_owned()];
    for (name, worth, needs, content) in rows {
        list.push(format!("{name},{worth},{needs}"));
        fs::write(folder.join(format!("packs/{name}.txt")), content).unwrap();
    }
    fs::write(folder.join("catalogue.csv"), list.join("\n") + "\n").unwrap();
}

#[test]
fn passing_a_bus_gives_its_day_and_takes_the_packs_that_are_worth_the_most() {
    let yard = Yard::open("passing").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let home = yard.comes_home(yard.address, &bus, 5);
    assert_eq!(home, "the depot has 5 validations, 4 packs on board, 122 bytes");
    // Tables before the packs that need them, and the pack of little worth stays at the depot: it does not fit.
    assert_eq!(on_board(&yard), ["table-a", "blocked-a-1", "zones", "fares"]);
    let (_, pack) = &packs_on_board(&yard)[1];
    assert_eq!(pack, "04a1b2c3d4e50001\n04a1b2c3d4e50002\n");
}

#[test]
fn passing_a_night_that_was_cut_goes_on_where_the_journal_stopped() {
    let folder = std::env::temp_dir().join(format!("night-sync-cut-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    // A power cut left three whole lines, and the beginning of the fourth.
    fs::write(folder.join("bus-1.csv"), format!("{}4,179843", Yard::day(3))).unwrap();
    let mut journal = Journal::open(&folder, "bus-1").unwrap();
    assert_eq!(journal.last_number(), 3);
    assert_eq!(journal.keep(&Yard::day(6)), Ok(3));
    assert_eq!(fs::read_to_string(folder.join("bus-1.csv")).unwrap(), Yard::day(6));
    fs::remove_dir_all(folder).ok();
}

/// A spreadsheet had put `;` between the cells: the depot kept `0 validations`, and nobody at the bus heard of it.
#[test]
fn breaking_a_line_that_nobody_can_read_is_told_and_what_comes_before_it_leaves() {
    let day = Yard::day(5);
    let lines: Vec<&str> = day.lines().collect();
    let sent = |from, day: &str| {
        let (lines, unread) = lines_after(from, day);
        let place = unread.map(|why| why.split(" is no validation").next().unwrap().to_owned());
        (lines.len(), place)
    };
    let stops_at = |place: u32| Some(format!("line {place}"));
    assert_eq!(sent(0, &day), (5, None));
    assert_eq!(sent(0, &format!("number,time,card,line,stop,result\n{day}\n")), (5, None));
    assert_eq!(sent(0, "number,time,card,line,stop,result\n"), (0, None));
    assert_eq!(sent(0, &day.replace(',', ";")), (0, stops_at(1)));
    // The power went in the middle of the last line.
    assert_eq!(sent(0, &format!("{day}6,17984")), (5, stops_at(6)));
    let damaged = [lines[0], lines[1], "3x,1,2,3,4,ok", lines[3], lines[4]].join("\n");
    assert_eq!(sent(0, &damaged), (2, stops_at(3)));
    assert_eq!(sent(2, &damaged), (0, stops_at(3)));
    // The depot has it already, from the night before.
    assert_eq!(sent(3, &damaged), (2, None));
    assert_eq!(sent(4, &damaged), (1, None));
    assert_eq!(sent(9, &damaged), (0, None));
}

/// The validator was stolen, and the new one, of the same name, counts from 1: a whole day was passed over as one that was kept.
#[test]
fn breaking_a_count_that_began_again_is_told_at_both_ends_and_the_packs_come() {
    let yard = Yard::open("count").unwrap();
    yard.keys("bus-4012", true).unwrap();
    let place = |name: &str| yard.folder.join(name).display().to_string();
    let (address, secret, depot) =
        (yard.address.to_string(), place("bus-4012.secret"), place("depot.public"));
    let comes_home = |day: &str| {
        fs::write(place("day.csv"), day).unwrap();
        run(&["bus", &address, &secret, &depot, &place("day.csv"), "150", &place("on-board")])
    };
    assert!(comes_home(&Yard::day(5)).is_ok());
    let new_count = |last: u64| Yard::day(last).replace("ok", "denied");
    // Behind what the depot has, and past it.
    for last in [3, 8] {
        let told = comes_home(&new_count(last)).unwrap_err();
        let number = last.min(5);
        assert!(told.contains("the depot has the validations up to 5; 4 packs on board"), "{told}");
        assert!(told.contains(&format!("the depot has another validation {number} ")), "{told}");
        assert_eq!(journal_of(&yard, "bus-4012"), Yard::day(5));
        assert_eq!(on_board(&yard).len(), 4);
    }
    // A day of last week, given again, is no fault.
    assert!(comes_home(&Yard::day(3)).is_ok());
}

#[test]
fn breaking_a_number_that_does_not_go_up_stops_the_day_there() {
    let day = Yard::day(5);
    let lines: Vec<&str> = day.lines().collect();
    let other_second = lines[1].replace("ok", "denied");
    let twice = [lines[0], lines[1], &other_second, lines[2]].join("\n");
    let (sent, unread) = lines_after(0, &twice);
    assert_eq!(sent, lines[..2]);
    assert!(unread.unwrap().starts_with("line 3 has a number that came before it"));
    // The same line, written twice, is one validation.
    let again = [lines[0], lines[1], lines[1], lines[2]].join("\n");
    assert_eq!(lines_after(0, &again), (lines[..3].to_vec(), None));
    assert_eq!(last_known(2, &twice), Some(other_second.as_str()));
    assert_eq!(last_known(0, &day), None);
}

/// The bus goes home all the same: its other validations leave, and it has the blocked cards of tomorrow.
#[test]
fn neutral_a_bus_whose_last_line_was_cut_takes_its_packs() {
    let yard = Yard::open("cut-line").unwrap();
    yard.keys("bus-4012", true).unwrap();
    let place = |name: &str| yard.folder.join(name).display().to_string();
    let depot = place("depot.public");
    let day = place("day.csv");
    fs::write(&day, format!("{}4,179843", Yard::day(3))).unwrap();
    let address = yard.address.to_string();
    let words =
        ["bus", &address, &place("bus-4012.secret"), &depot, &day, "150", &place("on-board")];
    let told = run(&words).unwrap_err();
    assert!(told.starts_with("the depot has the validations up to 3; 4 packs on board"), "{told}");
    assert!(told.contains("day.csv: line 4 is no validation"), "{told}");
    assert_eq!(on_board(&yard).len(), 4);
    // Cut in its last cell, it looks like a validation: `denied` would be kept as `denie`.
    let whole = Yard::day(4).replace("ok", "denied");
    let whole = format!("{}{}\n", Yard::day(3), whole.lines().last().unwrap());
    fs::write(&day, &whole[..whole.len() - 2]).unwrap();
    let told = run(&words).unwrap_err();
    assert!(told.contains("day.csv: the last line has no end"), "{told}");
    assert_eq!(journal_of(&yard, "bus-4012"), Yard::day(3));
    fs::write(&day, &whole).unwrap();
    assert!(run(&words).is_ok());
    assert_eq!(journal_of(&yard, "bus-4012"), whole);
}

#[test]
fn breaking_a_missing_validation_is_refused_and_nothing_of_the_piece_is_kept() {
    let folder = std::env::temp_dir().join(format!("night-sync-missing-{}", std::process::id()));
    let mut journal = Journal::open(&folder, "bus-1").unwrap();
    let day = Yard::day(5);
    let lines: Vec<&str> = day.lines().filter(|line| number_of(line) != Some(3)).collect();
    let without_the_third = lines.join("\n") + "\n";
    assert_eq!(
        journal.keep(&without_the_third),
        Err("validation 3 is missing: 4 came in its place".to_owned())
    );
    assert_eq!(fs::read_to_string(folder.join("bus-1.csv")).unwrap(), "");
    assert_eq!(journal.keep("1,2,3\n"), Err("validation 1 does not have its six cells".to_owned()));
    assert_eq!(journal.keep("one,2,3,4,5,6\n"), Err("a validation without its number".to_owned()));
    fs::remove_dir_all(folder).ok();
}

#[test]
fn breaking_a_bus_that_gives_no_file_name_of_its_own_cannot_leave_the_folder_of_journals() {
    let folder = std::env::temp_dir().join(format!("night-sync-names-{}", std::process::id()));
    for name in ["../bus", "", ".hidden", "a/b", "c:\\bus"] {
        assert_eq!(
            Journal::open(&folder, name).err(),
            Some(format!("{name:?} is not a name for a bus"))
        );
    }
}

#[test]
fn breaking_a_stranger_is_not_let_in_and_gets_no_pack() {
    let yard = Yard::open("stranger").unwrap();
    let stranger = yard.keys("stranger", false).unwrap();
    assert_eq!(yard.comes_home(yard.address, &stranger, 5), CallError::Refused.to_string());
    assert!(on_board(&yard).is_empty());
    assert_eq!(journal_of(&yard, "stranger"), "");
}

#[test]
fn breaking_somebody_who_listens_reads_no_card() {
    let yard = Yard::open("listen").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let (home, loot) = yard.attacked(Attack::Listen, &bus, 5).unwrap();
    assert_eq!(home, "the depot has 5 validations, 4 packs on board, 122 bytes");
    assert!(loot.bytes.len() > 18_000, "the call did go through them");
    for secret in [CARD, "04a1b2c3d4e50001", "bus-4012", "blocked-a-1"] {
        assert!(
            !loot.bytes.windows(secret.len()).any(|text| text == secret.as_bytes()),
            "{secret} was read"
        );
    }
}

#[test]
fn breaking_one_changed_bit_ends_the_call_and_the_list_of_yesterday_stays() {
    let yard = Yard::open("change").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    yard.comes_home(yard.address, &bus, 5);
    let yesterday = on_board(&yard);
    let (home, _) = yard.attacked(Attack::Change, &bus, 7).unwrap();
    assert!(!home.starts_with("the depot has"), "{home}");
    assert_eq!(journal_of(&yard, "bus-4012"), Yard::day(5));
    assert_eq!(on_board(&yard), yesterday);
}

#[test]
fn breaking_a_night_that_is_said_again_adds_nothing_to_the_journal() {
    let yard = Yard::open("replay").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let (home, loot) = yard.attacked(Attack::Replay, &bus, 5).unwrap();
    assert!(home.starts_with("the depot has 5 validations"), "{home}");
    assert!(!loot.bytes.is_empty());
    assert_eq!(journal_of(&yard, "bus-4012"), Yard::day(5));
}

#[test]
fn breaking_somebody_in_the_middle_with_a_key_of_their_own_is_seen() {
    let yard = Yard::open("between").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let (home, _) = yard.attacked(Attack::Between(PURPOSE), &bus, 5).unwrap();
    assert_eq!(home, CallError::SomebodyElse.to_string());
    assert_eq!(journal_of(&yard, "bus-4012"), "");
}

/// The Wi-Fi fell in the middle of a call, without a word. The bus called again each second, and was told for more than a minute that it was here already.
#[test]
fn breaking_a_call_that_fell_silent_makes_the_next_one_wait_for_nothing() {
    let yard = Yard::open("twice").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    // The first call has said its room and two validations, and says nothing more for now.
    let mut first = bus.call(&yard.address.to_string(), &yard.depot).unwrap();
    first.say("room", b"150").unwrap();
    first.hear("from").unwrap();
    first.say("validations", Yard::day(2).as_bytes()).unwrap();
    let start = Instant::now();
    let home = yard.comes_home(yard.address, &bus, 5);
    assert!(home.starts_with("the depot has 5 validations"), "{home}");
    assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    // What the first one still had on its way comes at last: it is refused, and the journal has each line once.
    first.say("validations", Yard::day(7).as_bytes()).unwrap();
    let refusal = first.hear("kept").unwrap_err().to_string();
    let words = "the other end says no: this bus has called again, and that call goes on";
    assert_eq!(refusal, words);
    assert_eq!(journal_of(&yard, "bus-4012"), Yard::day(5));
}

/// The depot lets a bus go once it has said the packs, and the bus still writes them: a second program that came then emptied the folder under the first,
/// and the list named packs that were gone.
#[test]
fn breaking_a_second_program_of_the_same_bus_is_refused_before_it_calls() {
    let yard = Yard::open("two-programs").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    yard.comes_home(yard.address, &bus, 5);
    let yesterday = packs_on_board(&yard);

    let folder = yard.folder.join("on-board");
    let first = OnBoard::open(&folder).unwrap();
    assert_eq!(
        yard.comes_home(yard.address, &bus, 7),
        format!(
            "{}: another program brings packs in it now: wait for it, then try again",
            folder.display()
        )
    );
    assert_eq!(yard.lines_kept("bus-4012"), 5, "the second program did not call");
    assert_eq!(packs_on_board(&yard), yesterday);

    drop(first);
    let home = yard.comes_home(yard.address, &bus, 7);
    assert_eq!(home, "the depot has 7 validations, 4 packs on board, 122 bytes");
}

/// Whatever the moment when the second comes, each pack that the list names is on board, whole.
#[test]
fn derived_two_programs_of_one_bus_at_once_leave_every_pack_that_the_list_names() {
    let yard = Yard::open("at-once").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    yard.comes_home(yard.address, &bus, 5);
    let whole = packs_on_board(&yard);
    for turn in 0..20 {
        thread::scope(|programs| {
            let first = programs.spawn(|| yard.comes_home(yard.address, &bus, 5));
            thread::sleep(Duration::from_millis(turn));
            let second = programs.spawn(|| yard.comes_home(yard.address, &bus, 5));
            let homes = [first, second].map(|program| program.join().unwrap());
            let at_home = homes.iter().filter(|home| home.starts_with("the depot has")).count();
            assert!(at_home >= 1, "one of the two is home: {homes:?}");
        });
        assert_eq!(packs_on_board(&yard), whole, "with {turn} ms between the two");
    }
}

/// A depot that is not ours: it takes the day, then sends what `packs` says, whatever the room.
fn a_depot_that_sends(
    yard: &Yard,
    packs: &'static [(&'static str, &'static [u8])],
    announced: &'static str,
) -> std::net::SocketAddr {
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(yard.folder.join("depot.secret")).unwrap(),
        PeopleInFolder::new(yard.folder.join("buses")).unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        serve(&listener, &Arc::new(door.unwrap()), move |_, bus| {
            let Ok(mut bus) = bus else { return };
            let said = (|| {
                bus.hear("room")?;
                bus.say("from", b"0")?;
                while bus.hear_any()?.0 != "end" {}
                bus.say("kept", b"5")?;
                for (word, bytes) in packs {
                    bus.say(word, bytes)?;
                }
                bus.say("packs", announced.as_bytes())
            })();
            if said.is_ok() {
                bus.hang_up().ok();
            }
        })
    });
    address
}

#[test]
fn breaking_a_depot_that_sends_more_than_the_room_is_refused_and_nothing_goes_on_board() {
    let yard = Yard::open("too-much").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let too_much =
        a_depot_that_sends(&yard, &[("pack", b"cards"), ("piece", &[b'7'; 151])], "1 151");
    assert_eq!(
        yard.comes_home(too_much, &bus, 5),
        "the depot sends more than the room that it was told"
    );
    assert!(!yard.folder.join("on-board/cards.txt").exists());
    assert!(on_board(&yard).is_empty());
}

#[test]
fn breaking_a_depot_whose_count_is_wrong_or_whose_names_lead_elsewhere_is_refused() {
    let yard = Yard::open("wrong-count").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let one_is_missing =
        a_depot_that_sends(&yard, &[("pack", b"cards"), ("piece", b"0001\n")], "2 5");
    assert_eq!(
        yard.comes_home(one_is_missing, &bus, 5),
        "the depot announced `2 5`, and 1 pack of 5 bytes came"
    );
    let elsewhere =
        a_depot_that_sends(&yard, &[("pack", b"../../cards"), ("piece", b"0001\n")], "1 5");
    assert_eq!(yard.comes_home(elsewhere, &bus, 5), "the depot gave a pack a name that is none");
    let no_pack = a_depot_that_sends(&yard, &[("piece", b"0001\n")], "0 5");
    assert_eq!(yard.comes_home(no_pack, &bus, 5), "a piece of no pack");
    let another_word = a_depot_that_sends(&yard, &[("order", b"open the doors")], "0 0");
    assert_eq!(yard.comes_home(another_word, &bus, 5), "`order` was not expected");
    assert!(on_board(&yard).is_empty());
}

#[test]
fn breaking_a_question_that_was_held_back_is_not_answered() {
    let yard = Yard::open("late").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(yard.folder.join("depot.secret")).unwrap(),
        PeopleInFolder::new(yard.folder.join("buses")).unwrap(),
    );
    let depot = Depot::open(&yard.folder.join("journals"), &yard.folder.join("catalogue")).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (told, outcome) = channel();
    thread::spawn(move || {
        serve(&listener, &Arc::new(door.unwrap()), move |_, bus| {
            // The question waits on the line for longer than a word may be old.
            thread::sleep(OLDEST_WORD + Duration::from_secs(1));
            told.send(depot.night_of(&mut bus.unwrap())).ok();
        })
    });
    let mut line = bus.call_and_say(&address, &yard.depot, "room", b"150").unwrap();
    assert_eq!(
        line.hear("from"),
        Err(CallError::Declined("this was said too long ago: call again".to_owned()))
    );
    let night = outcome.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(night.unwrap_err().starts_with("a question that was held back for"));
    assert_eq!(journal_of(&yard, "bus-4012"), "");
}

#[test]
fn breaking_a_catalogue_with_a_mistake_is_refused_with_its_line() {
    let folder = std::env::temp_dir().join(format!("night-sync-catalogue-{}", std::process::id()));
    let file = folder.join("catalogue.csv").display().to_string();
    a_catalogue(&folder, &[("a", "5", "b", "x")]);
    assert_eq!(
        Catalogue::read(&folder).err(),
        Some(format!("{file}, line 2: `a` needs `b`, which is not in the catalogue"))
    );
    a_catalogue(&folder, &[("a", "five", "", "x")]);
    assert_eq!(
        Catalogue::read(&folder).err(),
        Some(format!("{file}, line 2: the worth `five` is no whole number"))
    );
    a_catalogue(&folder, &[("a", "5", "", "x"), ("a", "6", "", "y")]);
    assert_eq!(Catalogue::read(&folder).err(), Some(format!("{file}, line 2: `a` is there twice")));
    a_catalogue(&folder, &[("../a", "5", "", "x")]);
    assert_eq!(
        Catalogue::read(&folder).err(),
        Some(format!("{file}, line 2: \"../a\" is not a name for a pack"))
    );
    a_catalogue(&folder, &[("a", "5", "", "")]);
    assert!(
        Catalogue::read(&folder)
            .err()
            .unwrap()
            .ends_with("an empty pack takes no room, and cannot be chosen")
    );
    let being_written = "it is empty, or its last line has no end: is somebody writing it?";
    for text in ["", "name,worth,needs\n", "name,worth,needs\na,5,"] {
        fs::write(folder.join("catalogue.csv"), text).unwrap();
        assert_eq!(Catalogue::read(&folder).err(), Some(format!("{file}: {being_written}")));
    }
    a_catalogue(&folder, &[("a", "5", "b", "x"), ("b", "5", "a", "y")]);
    assert_eq!(
        Catalogue::read(&folder).err(),
        Some(format!("{file}: none can come first: a needs b needs a"))
    );
    fs::remove_dir_all(folder).ok();
}

/// The catalogue was empty for a second, while a program wrote it again: the bus left without one blocked card, and nothing was red.
#[test]
fn breaking_a_night_without_a_pack_keeps_those_of_yesterday() {
    let yard = Yard::open("empty-catalogue").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    yard.comes_home(yard.address, &bus, 5);
    let yesterday = packs_on_board(&yard);
    assert_eq!(yesterday.len(), 4);
    let catalogue = yard.folder.join("catalogue/catalogue.csv");
    fs::write(&catalogue, "").unwrap();
    let told =
        "the other end says no: the depot cannot read its catalogue: your packs stay, call again";
    assert_eq!(yard.comes_home(yard.address, &bus, 6), told);
    assert_eq!(packs_on_board(&yard), yesterday);
    assert_eq!(journal_of(&yard, "bus-4012"), Yard::day(6), "its validations are kept");
    // Cut after a whole line: the table alone is worth nothing.
    fs::write(&catalogue, "name,worth,needs\nzones,0,\n").unwrap();
    let told = "the depot has the validations up to 6; it chose no pack for 150 bytes, and the 4 of before stay on board";
    assert_eq!(yard.comes_home(yard.address, &bus, 6), told);
    assert_eq!(packs_on_board(&yard), yesterday);
    let new_bus = yard.keys("bus-4013", true).unwrap();
    fs::remove_dir_all(yard.folder.join("on-board")).unwrap();
    assert!(yard.comes_home(yard.address, &new_bus, 1).ends_with("and NONE is on board"));
}

#[test]
fn neutral_a_second_night_with_the_same_day_changes_nothing() {
    let yard = Yard::open("neutral").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    let first = yard.comes_home(yard.address, &bus, 5);
    let (journal, packs) = (journal_of(&yard, "bus-4012"), on_board(&yard));
    assert_eq!(yard.comes_home(yard.address, &bus, 5), first);
    assert_eq!(journal_of(&yard, "bus-4012"), journal);
    assert_eq!(on_board(&yard), packs);
}

#[test]
fn neutral_a_pack_that_the_depot_no_longer_sends_leaves_the_bus_and_other_files_stay() {
    let yard = Yard::open("forget").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    yard.comes_home(yard.address, &bus, 5);
    fs::write(yard.folder.join("on-board/settings.ini"), "volume=3\n").unwrap();
    fs::remove_file(yard.folder.join("catalogue/packs/blocked-a-1.txt")).unwrap();
    fs::write(
        yard.folder.join("catalogue/catalogue.csv"),
        "name,worth,needs\nzones,0,\nfares,5000,zones\n",
    )
    .unwrap();
    yard.comes_home(yard.address, &bus, 5);
    assert_eq!(on_board(&yard), ["zones", "fares"]);
    // The list, the settings, the lock, and one folder of packs: that of the night before is gone, with the pack that leaves.
    let names = |folder: &str| -> Vec<String> {
        let entries = fs::read_dir(yard.folder.join(folder)).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    assert_eq!(names("on-board"), [".lock", "packs-b", "settings.ini", "tonight.list"]);
    assert_eq!(names("on-board/packs-b"), ["fares.txt", "zones.txt"]);
}

#[test]
fn inverse_what_the_depot_keeps_is_what_the_bus_had() {
    let yard = Yard::open("inverse").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    // In three nights, with a day that grows: the journal is the day, each line once.
    for validations in [3, 3, 40_000, 40_001] {
        yard.comes_home(yard.address, &bus, validations);
        assert_eq!(journal_of(&yard, "bus-4012"), Yard::day(validations));
    }
}

#[test]
fn derived_no_other_choice_of_packs_that_fits_is_worth_more() {
    let yard = Yard::open("derived").unwrap();
    let catalogue = Catalogue::read(&yard.folder.join("catalogue")).unwrap();
    // The worth, the bytes, and the place of what it needs: as `Yard::open` writes them.
    let size = |name: &str| {
        let pack = yard.folder.join(format!("catalogue/packs/{name}.txt"));
        i64::try_from(fs::metadata(pack).unwrap().len()).unwrap()
    };
    let packs = [
        (5000, size("fares"), Some(1)),
        (0, size("zones"), None),
        (0, size("table-a"), None),
        (9000, size("blocked-a-1"), Some(2)),
        (300, size("blocked-a-2"), Some(2)),
    ];
    for room in 0..=200_i64 {
        let mut best = 0;
        for choice in 0_u32..32 {
            let has = |place: usize| choice >> place & 1 == 1;
            let holds = (0..5).all(|place| !has(place) || packs[place].2.is_none_or(has));
            let bytes: i64 = (0..5).filter(|place| has(*place)).map(|place| packs[place].1).sum();
            let worth: i64 = (0..5).filter(|place| has(*place)).map(|place| packs[place].0).sum();
            if holds && bytes <= room {
                best = best.max(worth);
            }
        }
        let (places, bytes) = catalogue.best_for(room).unwrap();
        let worth: i64 = places.iter().map(|place| packs[*place].0).sum();
        assert!(bytes <= room);
        assert_eq!(worth, best, "with {room} bytes");
    }
    assert!(
        (0..=200).contains(&ROOM_BYTES),
        "the room of the demonstration is one of those that were tried"
    );
}

#[test]
fn derived_the_page_shows_what_the_program_prints() {
    let page = include_str!("../README.md");
    for line in demonstration::run().unwrap() {
        assert!(page.contains(&line), "the page does not show: {line}");
    }
}

/// The memory of the validator fails at the second pack of the night. Its list is still that of yesterday, and so must be what this list names: a pack
/// of tonight under the name of one of yesterday would let cards in that yesterday refused.
#[test]
fn breaking_a_night_that_stops_between_two_packs_leaves_those_of_yesterday() {
    const LONGER_THAN_A_DISK_TAKES: &[u8] = &[b'x'; 300];
    let yard = Yard::open("between-two-packs").unwrap();
    let bus = yard.keys("bus-4012", true).unwrap();
    yard.comes_home(yard.address, &bus, 5);
    let yesterday = packs_on_board(&yard);
    assert_eq!(yesterday.len(), 4);

    let tonight: &[(&str, &[u8])] = &[
        ("pack", b"zones"),
        ("piece", b"zone 1: closed\n"),
        ("pack", LONGER_THAN_A_DISK_TAKES),
        ("piece", b"0001\n"),
    ];
    let stops = a_depot_that_sends(&yard, tonight, "2 20");
    let home = yard.comes_home(stops, &bus, 5);

    assert!(home.contains("xxx"), "the pack that did not stay is named: {home}");
    assert_eq!(packs_on_board(&yard), yesterday);
}

/// A thread that stops in the middle of a night, on a defect of ours for example, does not keep the place of its bus.
#[test]
fn breaking_a_night_that_ends_badly_leaves_the_place_of_the_bus_free() {
    let calls = Calls::default();
    let first = Place::of("bus-4012", &calls);
    let another = Place::of("bus-4013", &calls);
    let night = std::panic::catch_unwind(AssertUnwindSafe(|| {
        first.at_the_journal(|| -> Result<(), String> { panic!("the night of this bus ends here") })
    }));
    assert!(night.is_err());
    let second = Place::of("bus-4012", &calls);
    assert_eq!(second.at_the_journal(|| Ok(2)), Ok(2));
    assert!(first.at_the_journal(|| Ok(1)).is_err(), "the same bus twice at once");
    assert_eq!(another.at_the_journal(|| Ok(3)), Ok(3));
}

#[test]
fn inverse_help_is_an_answer_and_a_wrong_line_an_error() {
    let programs = [&["--help"][..], &["dpeot"]].map(run);
    assert_eq!(programs, [Ok(USAGE.to_owned()), Err(USAGE.to_owned())]);
}
