use std::fs;

use bad_line::line_that_is_cut_after;
use bitcoin2050_private_line::CallError;
use demonstration::{COMPUTERS, SHIP, Voyager, lines_of, play, take_once};
use office::Office;
use signed_pages::last_number;
use stage::Stage;

use super::*;

fn say(words: &[&str]) -> Result<String, String> {
    let words: Vec<OsString> = words.iter().map(OsString::from).collect();
    run(&words).map_err(|error| error.to_string())
}

fn everything(voyager: &Voyager, voyage: &Voyage) {
    let checked = voyage.check(voyager.seals.last()).unwrap();
    assert_eq!(checked, (voyager.seals.len() as u64, Vec::new()));
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = Stage::new("ship-to-port-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let lines = stage.put("night.txt", include_str!("sample/night-watch.txt")).unwrap();
    let lines = lines.display().to_string();
    say(&["new-ship", &place(SHIP)]).unwrap();
    let (secret, public) = (place("swallow.secret"), place("swallow.public"));
    let computers: Vec<String> = COMPUTERS.iter().map(|name| place(name)).collect();
    for computer in &computers {
        fs::create_dir(computer).unwrap();
    }
    let with_computers = |words: &[&str]| {
        say(&[words, &computers.iter().map(String::as_str).collect::<Vec<_>>()].concat())
    };
    with_computers(&["watch", &secret, &lines]).unwrap();
    let seal = with_computers(&["watch", &secret, &lines]).unwrap();
    assert_eq!(with_computers(&["mend", &public]).unwrap(), "2 watches, 0 copies made again");

    let folder = stage.at("bridge");
    let office = Office::open(Stage::new("bridge").unwrap(), PURPOSE, move |port| {
        port.and_then(|mut port| answer_the_port(&folder, &mut port)).unwrap();
    });
    let office = office.unwrap();
    office.friend("port").unwrap();
    let of_the_office = |name: &str| office.stage.at(name).display().to_string();
    let (port, bridge) = (of_the_office("port.secret"), of_the_office("office.public"));
    let (address, voyage) = (office.address.to_string(), place("voyage"));
    let bytes = 2 * fs::metadata(stage.at("bridge/000001.page")).unwrap().len();
    let ask = |computers: &[&str]| say(&[&["take", &voyage, &public, &port], computers].concat());
    let size = 2 * include_str!("sample/night-watch.txt").len() as u64;
    assert!(bytes > size, "{bytes}");
    assert_eq!(ask(&[&address, &bridge]).unwrap(), format!("2 watches taken, {bytes} bytes"));
    let silent = ask(&[&address, &bridge, "127.0.0.1:9", &bridge]).unwrap_err();
    let expected =
        "0 watches taken, 0 bytes\n1 computer did not answer to the end:\n  127.0.0.1:9: ";
    assert!(silent.starts_with(expected), "{silent}");
    let whole = "2 watches as the ship signed them";
    assert_eq!(say(&["check", &voyage, &public, &seal]).unwrap(), whole);
    let read = say(&["read", &voyage, &public, "2"]).unwrap();
    assert_eq!(read + "\n", include_str!("sample/night-watch.txt"));
    assert_eq!(say(&["read", &voyage, &public, "3"]).unwrap_err(), "watch 3: it is missing");
}

#[test]
fn breaking_a_voyage_whose_name_has_a_wrong_letter_is_not_an_empty_one() {
    let stage = Stage::new("ship-to-port-wrong-name").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    say(&["new-ship", &place(SHIP)]).unwrap();
    let (absent, public) = (place("voyaeg"), place("swallow.public"));
    for words in [vec!["check", &absent, &public], vec!["read", &absent, &public, "1"]] {
        let said = say(&words).unwrap_err();
        assert!(said.starts_with(&format!("{absent}: ")), "{said}");
    }
    assert!(!stage.at("voyaeg").exists());
}

#[test]
fn passing_a_long_watch_that_is_cut_goes_on_where_it_was() {
    let mut voyager = Voyager::sail(1).unwrap();
    voyager.watch(&lines_of(2).repeat(30)).unwrap();
    voyager.watch(&lines_of(3)).unwrap();
    let voyage = voyager.voyage("port").unwrap();
    let (bridge, port) = voyager.answers("bridge").unwrap();
    let mut came = Vec::new();
    for bytes in [500_000, 400_000] {
        let cut = line_that_is_cut_after(bytes, bridge.address).unwrap();
        let (taken, stopped) = take_once(&voyage, &port, cut, &bridge.person).unwrap();
        assert!(stopped.is_some());
        came.push(taken.bytes);
    }
    let (last, stopped) = take_once(&voyage, &port, bridge.address, &bridge.person).unwrap();
    assert_eq!((last.watches, stopped), (vec![2, 3], None));
    let whole: u64 =
        (1..=3).map(|watch| fs::metadata(voyager.copy_of("bridge", watch)).unwrap().len()).sum();
    assert_eq!(came.iter().sum::<u64>() + last.bytes, whole);
    assert!(came.iter().all(|bytes| *bytes > 200_000), "{came:?}");
    everything(&voyager, &voyage);
}

#[test]
fn breaking_a_copy_that_is_not_what_the_ship_signed() {
    let voyager = Voyager::sail(4).unwrap();
    let copy = |watch| voyager.copy_of("bridge", watch);
    let good = fs::read(copy(2)).unwrap();
    let mut changed = good.clone();
    changed[300] ^= 1;
    fs::write(copy(2), &changed).unwrap();
    fs::copy(copy(1), copy(3)).unwrap();
    fs::write(copy(4), &good[..100]).unwrap();
    let voyage = voyager.voyage("port").unwrap();
    let (bridge, port) = voyager.answers("bridge").unwrap();
    let (taken, _) = take_once(&voyage, &port, bridge.address, &bridge.person).unwrap();
    assert_eq!(taken.watches, [1]);
    let why = [
        "watch 2: it was changed, or was not signed by this key",
        "watch 3: it is watch 1, not 3",
        "watch 4: it was cut",
    ];
    assert_eq!(taken.refused, why);
    // Another ship signs as well as ours, and its watches are not ours.
    let other = Voyager::sail(4).unwrap();
    fs::copy(other.copy_of("bridge", 2), copy(2)).unwrap();
    let (taken, _) = take_once(&voyage, &port, bridge.address, &bridge.person).unwrap();
    assert_eq!(taken.refused[0], why[0]);
}

/// Half of a damaged copy came before the cut. The rest comes from a good one: the two halves are no watch, and the port begins it again.
#[test]
fn breaking_the_beginning_of_a_damaged_copy_does_not_spoil_a_good_one() {
    let mut voyager = Voyager::sail(0).unwrap();
    voyager.watch(&lines_of(1).repeat(30)).unwrap();
    let mut changed = fs::read(voyager.copy_of("bridge", 1)).unwrap();
    changed[300] ^= 1;
    fs::write(voyager.copy_of("bridge", 1), changed).unwrap();
    let voyage = voyager.voyage("port").unwrap();
    let (bridge, port) = voyager.answers("bridge").unwrap();
    let cut = line_that_is_cut_after(500_000, bridge.address).unwrap();
    assert!(take_once(&voyage, &port, cut, &bridge.person).unwrap().1.is_some());
    let other = COMPUTERS[1..].iter().find(|name| voyager.copy_of(name, 1).exists()).unwrap();
    let (other, port) = voyager.answers(other).unwrap();
    let (taken, _) = take_once(&voyage, &port, other.address, &other.person).unwrap();
    assert_eq!((taken.watches, taken.refused), (vec![1], Vec::new()));
    everything(&voyager, &voyage);
}

#[test]
fn breaking_a_voyage_that_is_not_whole() {
    let voyager = Voyager::sail(5).unwrap();
    let voyage = voyager.voyage("port").unwrap();
    voyager.workshop.copy_pages("bridge", "port", [1, 2, 4].into_iter()).unwrap();
    assert_eq!(voyage.check(None), Ok((3, vec!["watch 3: it is missing".to_owned()])));
    voyager.workshop.copy_pages("bridge", "port", [3].into_iter()).unwrap();
    // Without the seal, nobody sees that the end is missing.
    assert_eq!(voyage.check(None), Ok((4, Vec::new())));
    let end = vec!["the watch of the last seal is not here".to_owned()];
    assert_eq!(voyage.check(voyager.seals.last()), Ok((4, end)));
    assert_eq!(voyage.check(Some(&voyager.seals[1])), Ok((4, Vec::new())));
    let again = voyager.voyage("port").err().unwrap();
    assert!(again.ends_with("another program fills this voyage"), "{again}");
    // One that ends soon is waited for.
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(voyage);
        });
        assert!(voyager.voyage("port").is_ok());
    });
}

/// The bridge burned, and its new computer would sign watch 1 again, over the true one that the others keep.
#[test]
fn breaking_a_bridge_that_begins_again_over_the_others() {
    let mut voyager = Voyager::sail(3).unwrap();
    let kept = fs::read(voyager.copy_of("bridge", 1)).unwrap();
    let public = voyager.workshop.public_key();
    fs::remove_dir_all(voyager.at("bridge")).unwrap();
    // Without a bridge, the others have the three copies.
    let mended = voyager.ship.mend(&public);
    assert_eq!((mended.copies_made_again, mended.silent.len()), (3, 1));
    fs::create_dir(voyager.at("bridge")).unwrap();
    let why = voyager.watch("a new watch\n").unwrap_err();
    assert!(why.ends_with("mend first") && why.contains("it has later watches than "), "{why}");
    // The bridge gets every watch again, those that are on three computers already too.
    assert_eq!(voyager.ship.mend(&public).copies_made_again, 3);
    assert!(fs::read(voyager.copy_of("bridge", 1)).unwrap() == kept);
    voyager.watch("a new watch\n").unwrap();
    assert_eq!(last_number(&voyager.at("bridge")), Ok(4));
    assert_eq!(
        voyager.watch("").unwrap_err(),
        "a watch without a line: write at least who was there"
    );
    let two = Ship::new(SHIP, vec!["a".into(), "b".into()]).err().unwrap();
    assert_eq!(two, "a ship needs 3 computers: a watch is on as many of them");
}

#[test]
fn breaking_what_a_port_could_ask() {
    let voyager = Voyager::sail(1).unwrap();
    let (bridge, port) = voyager.answers("bridge").unwrap();
    let ask = |word: &str, bytes: &[u8]| {
        let mut line = bridge.call(&port, bridge.address).unwrap();
        line.say(word, bytes).unwrap();
        line.hear_any()
    };
    for asked in ["", "1", "1 x", "-1 0", "../port.secret 0", "1 0 0"] {
        let answer = ask("give", asked.as_bytes());
        let is_declined = matches!(&answer, Err(CallError::Declined(why)) if why == "a watch, and where to begin");
        assert!(is_declined, "{asked}: {answer:?}");
    }
    assert!(
        matches!(ask("give", b"2 0"), Err(CallError::Declined(why)) if why.starts_with("watch 2: "))
    );
    assert_eq!(ask("give", b"1 18446744073709551615").ok(), None);
    assert_eq!(ask("give", b"1 100000000").unwrap(), ("piece".to_owned(), Vec::new()));
    assert!(
        matches!(ask("erase", b"1"), Err(CallError::Declined(why)) if why == "which watches, or a piece of one")
    );
}

/// A computer of the ship that was taken over: it answers anything.
#[test]
fn breaking_a_computer_that_says_nonsense() {
    let voyager = Voyager::sail(1).unwrap();
    let voyage = voyager.voyage("port").unwrap();
    for (list, why) in [
        ("1 two", "the other end says no: this is no list of watches"),
        ("1  2", "the other end says no: this is no list of watches"),
    ] {
        let office = Office::open(Stage::new("liar").unwrap(), PURPOSE, move |port| {
            let mut port = port.unwrap();
            port.hear("which").unwrap();
            port.say("watches", list.as_bytes()).unwrap();
            port.hear_any().ok();
        });
        let office = office.unwrap();
        let port = office.friend("port").unwrap();
        let (taken, stopped) = take_once(&voyage, &port, office.address, &office.person).unwrap();
        assert_eq!((taken, stopped.as_deref()), (Taken::default(), Some(why)));
    }
}

#[test]
fn neutral_a_silent_computer_leaves_its_turn_to_the_next() {
    let mut voyager = Voyager::sail(0).unwrap();
    fs::remove_dir_all(voyager.at("cargo")).unwrap();
    for watch in 1..=4 {
        assert_eq!(voyager.watch(&lines_of(watch)), Ok(3));
    }
    // Nobody made a folder on this computer in the name of the other one.
    assert!(!voyager.at("cargo").exists());
    for computer in ["engine", "mess"] {
        fs::remove_dir_all(voyager.at(computer)).unwrap();
    }
    assert_eq!(voyager.watch(&lines_of(5)), Ok(2));
    let mended = voyager.ship.mend(&voyager.workshop.public_key());
    assert_eq!((mended.watches, mended.lost.len(), mended.silent.len()), (5, 0, 3));
    // Mended twice, a ship does not change.
    fs::create_dir(voyager.at("cargo")).unwrap();
    let public = voyager.workshop.public_key();
    assert!(voyager.ship.mend(&public).copies_made_again > 0);
    assert_eq!(voyager.ship.mend(&public).copies_made_again, 0);
}

#[test]
fn inverse_the_lines_of_a_watch_come_back() {
    let voyager = Voyager::sail(2).unwrap();
    voyager.workshop.copy_pages("bridge", "port", 1..=2).unwrap();
    let voyage = voyager.voyage("port").unwrap();
    assert_eq!(voyage.lines(1), Ok(lines_of(1)));
    assert_eq!(voyage.lines(2), Ok(lines_of(2)));
}

/// Whichever two computers burn, every watch comes back, and the work of keeping them is shared.
#[test]
fn derived_any_two_computers_may_burn() {
    let voyager = Voyager::sail(8).unwrap();
    let public = voyager.workshop.public_key();
    let copies =
        |computer: &str| (1..=8).filter(|watch| voyager.copy_of(computer, *watch).exists()).count();
    assert_eq!(COMPUTERS.map(copies), [8, 4, 4, 4, 4]);
    for (place, one) in COMPUTERS.iter().enumerate() {
        for other in &COMPUTERS[place + 1..] {
            for burned in [one, other] {
                fs::remove_dir_all(voyager.at(burned)).unwrap();
                fs::create_dir(voyager.at(burned)).unwrap();
            }
            let mended = voyager.ship.mend(&public);
            assert_eq!(
                (mended.watches, mended.lost.len(), mended.silent.len()),
                (8, 0, 0),
                "{one}, {other}"
            );
        }
    }
    let voyage = voyager.voyage("bridge").unwrap();
    everything(&voyager, &voyage);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
