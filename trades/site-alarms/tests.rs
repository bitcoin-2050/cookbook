use std::fs;
use std::time::Duration;

use demonstration::{Network, holder, play};
use stage::Stage;

use super::*;

const NOW: u64 = 1_800_000_000_000;

fn alarms(network: &Network) -> Vec<String> {
    let alarms = network.centre.in_order().unwrap().0;
    alarms.into_iter().map(|(site, alarm)| format!("{site} {}", alarm.text)).collect()
}

#[test]
fn passing_the_order_of_things_is_that_of_the_centre() {
    let network = Network::open(NOW).unwrap();
    let here = network.office.address;
    // Each clock is wrong by this much, and each alarm happened this long ago.
    for (name, wrong_ms, ago_ms) in
        [("a", 7_200_000, 2_000), ("b", -90_000, 3_000), ("c", 5, 1_000)]
    {
        let mut site = network.site(name).unwrap();
        let clock = NOW.saturating_add_signed(wrong_ms);
        site.0.raise(clock - ago_ms, Severity::Major, "struck").unwrap();
        network.report(here, &mut site, clock).unwrap();
    }
    assert_eq!(alarms(&network), ["b struck", "a struck", "c struck"]);
    let times: Vec<u64> =
        network.centre.in_order().unwrap().0.iter().map(|(_, one)| one.time_ms).collect();
    assert_eq!(times, [NOW - 3_000, NOW - 2_000, NOW - 1_000]);
}

#[test]
fn passing_the_commands_of_the_page() {
    let network = Network::open(now_ms().unwrap()).unwrap();
    let place = |name: &str| network.office.stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    let (box_of_site, journals) = (place("box"), place("journals"));
    network.office.friend("mill-hill").unwrap();
    let raise = |text| say(&["raise", &box_of_site, "critical", text]);
    assert_eq!(raise("the power is out").unwrap(), "alarm 1 waits for the line");
    let call = |address: &str| {
        say(&["call", &box_of_site, address, &place("mill-hill.secret"), &place("office.public")])
    };
    let nobody = call("127.0.0.1:9").unwrap_err();
    assert!(nobody.ends_with("Kept here: 1 alarm"), "{nobody}");
    let ordered = say(&["order", &journals, "mill-hill", "restart cell 4"]).unwrap();
    let never_called = "order 1 waits for mill-hill to call for the first time: its key is mill-hill.public, or this name has a wrong letter";
    assert_eq!(ordered, never_called);
    let address = network.office.address.to_string();
    assert_eq!(call(&address).unwrap(), "1 alarm told\nobeyed: restart cell 4");
    assert_eq!(call(&address).unwrap(), "0 alarms told");
    let again = say(&["order", &journals, "mill-hill", "restart cell 5"]).unwrap();
    assert_eq!(again, "order 2 waits for mill-hill to call");
    say(&["order", &journals, "mil", "restart cell 6"]).unwrap();
    let centre = Centre::open(Path::new(&journals)).unwrap();
    let waiting = centre.waiting_orders().unwrap();
    let waiting: Vec<_> = waiting
        .iter()
        .map(|(site, order)| (site.as_str(), order.number, order.text.as_str()))
        .collect();
    assert_eq!(waiting, [("mil", 1, "restart cell 6"), ("mill-hill", 2, "restart cell 5")]);
    let list = say(&["list", &journals]).unwrap();
    assert!(list.ends_with("  mill-hill  critical  the power is out"), "{list}");
    // A disk that lost a letter: the others are shown, and this line is told.
    let journal = network.office.stage.at("journals/mill-hill.journal");
    let damaged = format!("{}2 nothing\n", fs::read_to_string(&journal).unwrap());
    fs::write(&journal, damaged).unwrap();
    let told = say(&["list", &journals]).unwrap_err();
    assert_eq!(told, format!("{list}\nmill-hill: line 2 cannot be read"));
    assert_eq!(say(&["raise", &box_of_site, "awful", "x"]).unwrap_err(), USAGE);
}

#[test]
fn breaking_an_order_that_was_held_back() {
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    network.centre.order("mill-hill", "restart cell 4").unwrap();
    site.0.oldest_order = Duration::from_millis(200);
    let held = holder(network.office.address, Duration::from_millis(400)).unwrap();
    let told = network.report(held, &mut site, NOW).unwrap();
    assert_eq!(
        (told.obeyed.len(), told.refused.as_slice()),
        (0, &["restart cell 4".to_owned()][..])
    );
    // It is still to be done, and leaves again at the next call.
    site.0.oldest_order = site::OLDEST_ORDER;
    let told = network.report(network.office.address, &mut site, NOW).unwrap();
    assert_eq!(told.obeyed, ["restart cell 4"]);
}

#[test]
fn breaking_an_alarm_that_is_missing_or_is_none() {
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    site.0.raise(NOW, Severity::Minor, "one").unwrap();
    network.report(network.office.address, &mut site, NOW).unwrap();
    // Another box under the same key, that counts from further on.
    let box_of_site = network.office.stage.at("box-mill-hill");
    fs::write(box_of_site.join("alarms.waiting"), format!("after 5\n{NOW} minor six\n")).unwrap();
    site.0 = Site::open(&box_of_site).unwrap();
    let why = network.report(network.office.address, &mut site, NOW).unwrap_err();
    assert!(why.ends_with("alarm 2 is missing: 6 came in its place"), "{why}");
    // One that has fewer alarms than the centre: its memory was replaced.
    fs::write(box_of_site.join("alarms.waiting"), "after 0\n").unwrap();
    site.0 = Site::open(&box_of_site).unwrap();
    let why = network.report(network.office.address, &mut site, NOW).unwrap_err();
    assert_eq!(why, "the other end has line 1, and the last one here is 0");
    assert_eq!(alarms(&network), ["mill-hill one"]);

    let long = "x".repeat(501);
    for wrong in ["", "two\nlines", &long] {
        let why = site.0.raise(NOW, Severity::Minor, wrong).unwrap_err();
        assert_eq!(why, "an alarm is one line of 1 to 500 bytes");
    }
    // A sensor sends what it wants, and wipes no screen at the centre.
    let alarm = Alarm::new(NOW, Severity::Minor, "a\u{1b}[2Jscreen").unwrap();
    assert_eq!(alarm.text, "a\\x1B[2Jscreen");
    assert_eq!(Alarm::read(&alarm.line()), Some(alarm));
}

/// The first call is in the middle of an order when a second one begins: it would do the same order again.
#[test]
fn breaking_two_calls_of_one_site_at_once() {
    let network = Network::open(NOW).unwrap();
    let (site, caller) = network.site("mill-hill").unwrap();
    network.centre.order("mill-hill", "restart cell 4").unwrap();
    let call = || network.office.call(&caller, network.office.address).unwrap();
    let mut refused = String::new();
    let mut times = 0;
    let other = Site::open(&network.office.stage.at("box-mill-hill")).unwrap();
    let told = site.report(call(), NOW, |_| {
        times += 1;
        refused = other.report(call(), NOW, |_| panic!("done twice")).unwrap_err();
        // An alarm is raised all the same: it does not wait for the end of the call.
        other.raise(NOW, Severity::Minor, "during the call").unwrap();
    });
    assert_eq!((told.unwrap().obeyed.len(), times), (1, 1));
    assert!(refused.ends_with("another call is going on"), "{refused}");
    assert_eq!(site.waiting(), Ok(1));
}

#[cfg(unix)]
#[test]
fn breaking_a_full_disk_at_the_centre_keeps_no_half_of_an_alarm() {
    if !little_room::has_little_room(
        "tests::breaking_a_full_disk_at_the_centre_keeps_no_half_of_an_alarm",
    ) {
        return;
    }
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    let here = network.office.address;
    let text = "z".repeat(480);
    let mut kept = 0;
    // Until the journal of the centre has no room left. The box forgets what arrived: it has room.
    let journal = network.office.stage.at("journals/mill-hill.journal");
    while kept < 200 {
        site.0.raise(NOW, Severity::Minor, &text).unwrap();
        if network.report(here, &mut site, NOW).is_err() {
            break;
        }
        kept += 1;
    }
    assert!((10..200).contains(&kept), "{kept}");
    let lines = fs::read_to_string(&journal).unwrap();
    assert!(lines.ends_with('\n') && lines.lines().count() == kept, "{kept}");
    assert_eq!(site.0.waiting(), Ok(1));
}

#[test]
fn breaking_somebody_in_the_middle_and_a_stolen_box() {
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    site.0.raise(NOW, Severity::Minor, "one").unwrap();
    let middle = network.office.in_the_middle();
    let (told, _) =
        network.office.attacked(middle, |way| network.report(way, &mut site, NOW)).unwrap();
    assert!(told.unwrap_err().contains("another key answers"));
    fs::remove_file(network.office.stage.at("people/mill-hill.public")).unwrap();
    let why = network.report(network.office.address, &mut site, NOW).unwrap_err();
    assert!(why.contains("does not let us in"), "{why}");
    assert_eq!((site.0.waiting().unwrap(), alarms(&network).len()), (1, 0));
}

#[test]
fn neutral_a_call_with_nothing_to_say_changes_nothing() {
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    site.0.raise(NOW, Severity::Minor, "one").unwrap();
    network.report(network.office.address, &mut site, NOW).unwrap();
    let before = alarms(&network);
    assert_eq!(network.report(network.office.address, &mut site, NOW).unwrap(), Told::default());
    assert_eq!(alarms(&network), before);
}

#[test]
fn inverse_an_answer_that_was_lost_is_told_again_and_kept_once() {
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    site.0.raise(NOW, Severity::Minor, "one").unwrap();
    let waiting = network.office.stage.at("box-mill-hill/alarms.waiting");
    let obeyed = network.office.stage.at("box-mill-hill/obeyed");
    let before = fs::read(&waiting).unwrap();
    network.centre.order("mill-hill", "restart cell 4").unwrap();
    network.report(network.office.address, &mut site, NOW).unwrap();
    assert_eq!(fs::read_to_string(&obeyed).unwrap(), "1");
    // The box never heard that its alarm was kept, and the centre never heard that the order was obeyed.
    fs::write(&waiting, before).unwrap();
    fs::write(network.office.stage.at("journals/mill-hill.orders"), "after 0\nrestart cell 4\n")
        .unwrap();
    site.0 = Site::open(&network.office.stage.at("box-mill-hill")).unwrap();
    let told = network.report(network.office.address, &mut site, NOW).unwrap();
    assert_eq!((told.alarms, told.obeyed.len(), site.0.waiting().unwrap()), (0, 0, 0));
    assert_eq!(alarms(&network), ["mill-hill one"]);
    let orders = fs::read_to_string(network.office.stage.at("journals/mill-hill.orders")).unwrap();
    assert_eq!(orders, "after 1\n");
}

#[test]
fn inverse_half_a_line_at_the_centre_goes_away_and_the_alarm_is_kept_whole() {
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    site.0.raise(NOW, Severity::Minor, "one").unwrap();
    network.report(network.office.address, &mut site, NOW).unwrap();
    let journal = network.office.stage.at("journals/mill-hill.journal");
    let whole = fs::read_to_string(&journal).unwrap();
    fs::write(&journal, format!("{whole}2 {NOW} minor a longer line than the next one, cut"))
        .unwrap();
    site.0.raise(NOW, Severity::Minor, "two").unwrap();
    assert_eq!(network.report(network.office.address, &mut site, NOW).unwrap().alarms, 1);
    assert_eq!(fs::read_to_string(&journal).unwrap(), format!("{whole}2 {NOW} minor two\n"));
}

#[test]
fn inverse_an_alarm_is_read_as_it_was_written() {
    let alarm = Alarm::new(NOW, Severity::Critical, "the  power is out: 0 V").unwrap();
    assert_eq!(Alarm::read(&alarm.line()), Some(alarm));
    for wrong in ["", "5", "5 major", "5 awful x", "x major y"] {
        assert_eq!(Alarm::read(wrong), None, "{wrong}");
    }
}

#[test]
fn derived_many_alarms_go_in_pieces_and_arrive_whole() {
    let network = Network::open(NOW).unwrap();
    let mut site = network.site("mill-hill").unwrap();
    let text = "y".repeat(400);
    for _ in 0..400 {
        site.0.raise(NOW, Severity::Minor, &text).unwrap();
    }
    assert_eq!(network.report(network.office.address, &mut site, NOW).unwrap().alarms, 400);
    assert_eq!(alarms(&network).len(), 400);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}

#[test]
fn derived_the_usage_names_every_command() {
    let stage = Stage::new("site-alarms-usage").unwrap();
    let nothing = stage.at("nothing").display().to_string();
    for verb in ["raise", "call", "serve", "order", "list", "new-keys"] {
        assert!(USAGE.contains(&format!("site-alarms {verb}")));
    }
    assert_eq!(run(&["call".into(), nothing.into()]).unwrap_err().to_string(), USAGE);
}
