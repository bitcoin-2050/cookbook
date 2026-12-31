use std::fs;
use std::time::Duration;

use clock::seconds_of;
use demonstration::{Fleet, NIGHT, play};

use super::*;

fn night() -> u64 {
    seconds_of(NIGHT).unwrap()
}

/// A fleet with release 7 and one machine that has it.
fn fleet() -> (Fleet, Caller) {
    let fleet = Fleet::open(night()).unwrap();
    fleet.release(7, "2027-08-31").unwrap();
    let arras = fleet.install("arras", 7).unwrap();
    (fleet, arras)
}

fn look(fleet: &Fleet, now: u64) -> String {
    fleet.look(7, now).unwrap().join("\n")
}

#[test]
fn passing_a_sound_machine_is_told_sound() {
    let (fleet, arras) = fleet();
    let report = fleet.inspect("arras", 7);
    let sound =
        Report { version: Some(7), good_until: Some("2027-08-31".to_owned()), faults: Vec::new() };
    assert_eq!(report, sound);
    fleet.report(fleet.office.address, &arras, &report).unwrap();
    assert_eq!(look(&fleet, night()), "arras: sound");
}

/// The maker forgot the file, or a word in it: the mistake was seen at two hundred customers the next night, as if somebody had been in their machines.
#[test]
fn breaking_a_release_that_does_not_say_what_it_is_is_not_signed() {
    let fleet = Fleet::open(now_seconds().unwrap()).unwrap();
    let stage = &fleet.office.stage;
    let place = |name: &str| stage.at(name).display().to_string();
    let sign = || {
        let words = ["sign", &place("v7"), &place("maker.secret"), &place("v7.list")];
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    stage.put("v7/pump.conf", "pressure=4\n").unwrap();
    let refused = "two lines are expected, `version 7` and `good until 2027-08-31`, with your number and your day. Nothing is signed";
    assert!(sign().unwrap_err().ends_with(refused));
    for wrong in [
        "version 7",
        "version seven\ngood until 2027-08-31\n",
        "version 7\ngood until 31/08/2027\n",
        "version 7\ngood until tomorrow!\n",
    ] {
        stage.put("v7/RELEASE", wrong).unwrap();
        assert!(sign().unwrap_err().ends_with(refused), "{wrong}");
        assert!(!stage.at("v7.list").exists());
    }
    // A file that Windows has written is as good.
    stage.put("v7/RELEASE", "version 7\r\ngood until 2027-08-31\r\n").unwrap();
    assert!(sign().unwrap().ends_with("v7.list: 2 files signed"));
    let report = inspect(
        &stage.at("v7"),
        &stage.at("v7.list"),
        &read_public_key(&stage.at("maker.public")).unwrap(),
    );
    assert_eq!(in_words(&report), "release 7, as it was signed");
}

#[test]
fn passing_the_commands_of_the_page() {
    let fleet = Fleet::open(now_seconds().unwrap()).unwrap();
    let stage = &fleet.office.stage;
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    stage.put("v7/RELEASE", include_str!("sample/v7/RELEASE")).unwrap();
    stage.put("v7/pump.conf", include_str!("sample/v7/pump.conf")).unwrap();
    stage.put("v7/bin/pump", include_str!("sample/v7/bin/pump")).unwrap();
    let (folder, list) = (place("v7"), place("v7.list"));
    let (secret, public) = (place("maker.secret"), place("maker.public"));
    assert!(say(&["sign", &folder, &secret, &list]).unwrap().ends_with("v7.list: 3 files signed"));
    fleet.office.friend("arras").unwrap();
    let address = fleet.office.address.to_string();
    let (machine, watch) = (place("arras.secret"), place("office.public"));
    let report = || say(&["report", &folder, &list, &public, &address, &machine, &watch]);
    assert_eq!(report().unwrap(), "told: release 7, as it was signed");
    let (machines, folder_of_watch) = (place("people"), place("watch"));
    let look = |last| say(&["look", &machines, &folder_of_watch, last]);
    assert_eq!(look("7").unwrap(), "arras: sound");
    assert_eq!(look("8").unwrap_err(), "arras: OLD: it has release 7");
    stage.put("v7/pump.conf", "pressure=9\n").unwrap();
    assert_eq!(report().unwrap(), "told: release 7, changed: pump.conf");
    assert_eq!(look("7").unwrap_err(), "arras: NOT SOUND: changed: pump.conf");
    let journal = |seal: &[&str]| {
        say(&[&["journal", folder_of_watch.as_str(), public.as_str()][..], seal].concat())
    };
    let begun = say(&["begin", &folder_of_watch, &public]).unwrap();
    assert!(begun.ends_with("maker.public, and by no other"), "{begun}");
    say(&["new-signer", &place("other")]).unwrap();
    let refusal = say(&["close", &folder_of_watch, &place("other.secret")]).unwrap_err();
    assert!(refusal.contains("this is not the key that signs here"), "{refusal}");
    assert!(journal(&[]).unwrap_err().ends_with("no evening is closed here yet"));
    let seal = say(&["close", &folder_of_watch, &secret]).unwrap();
    assert_eq!(seal.len(), 64);
    let told = journal(&[&seal]).unwrap();
    let reports: Vec<&str> = told.lines().collect();
    assert!(reports[0].ends_with(" arras 7 2099-12-31"), "{told}");
    assert!(reports[1].ends_with(" arras 7 2099-12-31; changed: pump.conf"), "{told}");
    assert_eq!(reports[2..], ["2 reports"]);
    let another = "aa".repeat(32);
    let why = "2 reports\nthe page of the seal that you kept is not here: the end was cut, or this is an old copy";
    assert!(journal(&[&another]).unwrap_err().ends_with(why));
    fs::remove_file(signed_pages::page_file(&stage.at("watch/journal"), 1)).unwrap();
    assert!(journal(&[&seal]).unwrap_err().contains("the page of the seal that you kept"));
    let nothing = say(&["close", &folder_of_watch, &secret]).unwrap_err();
    assert_eq!(nothing, "no machine reported, and no page was closed before");
}

#[test]
fn breaking_everything_that_a_hand_can_change() {
    let (fleet, _) = fleet();
    let stage = &fleet.office.stage;
    let mut faults = Vec::new();
    let mut after = |what: &str, content: &str| {
        stage.put(&format!("arras/{what}"), content).unwrap();
        faults = fleet.inspect("arras", 7).faults;
        faults.join("; ")
    };
    assert_eq!(after("pump.conf", "pressure=9"), "changed: pump.conf");
    assert_eq!(after("pump.conf", "pressure=4\nalarm=6\n"), "");
    assert_eq!(after("bin/helper", "listens"), "added: bin/helper");
    fs::remove_file(stage.at("arras/bin/helper")).unwrap();
    fs::remove_file(stage.at("arras/bin/pump")).unwrap();
    assert_eq!(
        after("RELEASE", "version 9\ngood until 2099-01-01\n"),
        "changed: RELEASE; removed: bin/pump"
    );
    // The version that somebody wrote there is not believed.
    let report = fleet.inspect("arras", 7);
    assert_eq!((report.version, report.good_until), (None, None));
}

#[cfg(unix)]
#[test]
fn breaking_rights_and_links_that_nobody_signed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (fleet, _) = fleet();
    let program = fleet.office.stage.at("arras/bin/pump");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o4755)).unwrap();
    let faults = fleet.inspect("arras", 7).faults;
    assert_eq!(faults, ["runs with the rights of its owner now: bin/pump"]);
    // Not one byte has changed, and any account may put another pump there before `cron` starts it.
    let bin = program.parent().unwrap();
    for (path, mode, closed) in [(program.as_path(), 0o646, 0o644), (bin, 0o777, 0o755)] {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        let name = path.strip_prefix(fleet.office.stage.at("arras")).unwrap().display();
        let faults = fleet.inspect("arras", 7).faults;
        assert_eq!(faults, [format!("everybody may write it: {name}")]);
        fs::set_permissions(path, fs::Permissions::from_mode(closed)).unwrap();
    }
    fs::set_permissions(&program, fs::Permissions::from_mode(0o644)).unwrap();
    symlink("/etc/passwd", fleet.office.stage.at("arras/users")).unwrap();
    let faults = fleet.inspect("arras", 7).faults;
    assert!(faults[0].ends_with("a link, or something else that is not a file"), "{faults:?}");
}

#[test]
fn breaking_a_list_that_somebody_else_signed() {
    let (fleet, arras) = fleet();
    let other = Fleet::open(night()).unwrap();
    other.release(7, "2099-12-31").unwrap();
    fs::copy(other.office.stage.at("release-7.list"), fleet.office.stage.at("release-7.list"))
        .unwrap();
    let report = fleet.inspect("arras", 7);
    assert_eq!((report.version, report.faults.len()), (None, 1));
    assert!(report.faults[0].starts_with("the list: "), "{:?}", report.faults);
    fleet.report(fleet.office.address, &arras, &report).unwrap();
    assert!(look(&fleet, night()).starts_with("arras: NOT SOUND: the list: "));
}

#[test]
fn breaking_silence_age_and_the_end_of_a_release() {
    let (fleet, arras) = fleet();
    fleet.install("brest", 7).unwrap();
    fleet.report(fleet.office.address, &arras, &fleet.inspect("arras", 7)).unwrap();
    let brest = "\nbrest: SILENT: it never reported";
    let hours = |count: u64| night() + count * 3_600;
    assert_eq!(look(&fleet, hours(26)), format!("arras: sound{brest}"));
    assert_eq!(look(&fleet, hours(26) + 1), format!("arras: SILENT since 2027-05-14 02:00{brest}"));
    let states = fleet.look(8, night()).unwrap();
    assert_eq!(states[0], "arras: OLD: it has release 7");

    let september = Fleet::open(seconds_of("2027-09-01").unwrap()).unwrap();
    september.release(7, "2027-08-31").unwrap();
    let arras = september.install("arras", 7).unwrap();
    september.report(september.office.address, &arras, &september.inspect("arras", 7)).unwrap();
    let last_day = seconds_of("2027-08-31 23:59").unwrap();
    assert_eq!(look(&september, last_day), "arras: sound");
    let over = "arras: OVER: its release was good until 2027-08-31";
    assert_eq!(look(&september, seconds_of("2027-09-01").unwrap()), over);
}

#[test]
fn breaking_a_report_that_would_write_on_the_screen() {
    let report = Report::read("7 2027-08-31\nchanged: a\u{1b}[2Jb\nsecond").unwrap();
    assert_eq!(report.faults, ["changed: a?[2Jb", "second"]);
    let long = format!("7 x\n{}", format!("{}\n", "f".repeat(1_000)).repeat(100));
    let report = Report::read(&long).unwrap();
    assert_eq!((report.good_until, report.faults.len(), report.faults[0].len()), (None, 21, 300));
    assert_eq!(Report::read(""), None);
    assert_eq!(Report::read("7"), None);
}

#[test]
fn neutral_a_machine_with_two_hundred_changes_tells_the_first_ones() {
    let (fleet, arras) = fleet();
    for number in 0..200 {
        fleet.office.stage.put(&format!("arras/new/{number:03}"), "x").unwrap();
    }
    let report = fleet.inspect("arras", 7);
    assert_eq!((report.version, report.faults.len()), (Some(7), 21));
    assert_eq!(report.faults[20], "and 180 more");
    fleet.report(fleet.office.address, &arras, &report).unwrap();
    assert!(look(&fleet, night()).ends_with("; and 180 more"));
}

#[test]
fn inverse_a_report_is_read_as_it_was_written() {
    for report in [
        Report::default(),
        Report { version: Some(7), good_until: Some("2027-08-31".to_owned()), faults: Vec::new() },
        Report {
            version: None,
            good_until: None,
            faults: vec!["changed: a b".to_owned(), "c".to_owned()],
        },
    ] {
        assert_eq!(Report::read(&report.text()), Some(report));
    }
}

#[test]
fn derived_the_journal_holds_every_report_in_signed_pages() {
    let (fleet, arras) = fleet();
    let public = fleet.key.public_key().to_bytes();
    let journal = fleet.office.stage.at("watch/journal");
    for _ in 0..2 {
        fleet.report(fleet.office.address, &arras, &fleet.inspect("arras", 7)).unwrap();
        fleet.watch.close_day(&fleet.key).unwrap().unwrap();
    }
    let mut pages = Vec::new();
    signed_pages::each_page(&journal, "watch", &public, |_, page| {
        pages.push(String::from_utf8(page.unwrap().body).unwrap());
    })
    .unwrap();
    assert_eq!(pages, ["2027-05-14 02:00 arras 7 2027-08-31\n"; 2]);
}

#[test]
fn derived_many_machines_report_at_once() {
    let (fleet, _) = fleet();
    let names: Vec<String> = (0..12).map(|number| format!("machine-{number:02}")).collect();
    let callers: Vec<Caller> = names.iter().map(|name| fleet.install(name, 7).unwrap()).collect();
    std::thread::scope(|scope| {
        for (name, caller) in names.iter().zip(&callers) {
            let fleet = &fleet;
            scope.spawn(move || {
                fleet.report(fleet.office.address, caller, &fleet.inspect(name, 7)).unwrap();
            });
        }
    });
    assert_eq!(look(&fleet, night()).matches(": sound").count(), 12);
}

/// Somebody closes the day of a large fleet, or two hundred machines wait before this one: its report is not lost.
#[test]
fn derived_a_report_waits_for_a_journal_that_is_held() {
    let (fleet, arras) = fleet();
    let held = day_book::DayBook::open(&fleet.office.stage.at("watch/journal"), "watch").unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            drop(held);
        });
        fleet.report(fleet.office.address, &arras, &fleet.inspect("arras", 7)).unwrap();
    });
    assert_eq!(look(&fleet, night()).matches(": sound").count(), 1);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
