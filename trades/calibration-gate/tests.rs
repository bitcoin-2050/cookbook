use std::fs;

use calibration::{Refusal, check};
use demonstration::{UNIT, Workshop, play};

use super::*;

/// The number of an engineer, then their signature.
const SIGNED_BYTES: usize = 5_778;

#[test]
fn passing_any_two_engineers_release_a_version() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    for (version, signers) in [(1, &[0, 1][..]), (2, &[2, 0]), (3, &[1, 2]), (4, &[0, 1, 2])] {
        let image = workshop.release(UNIT, version, signers).unwrap();
        assert_eq!(car.install(&image), Ok(version));
        assert_eq!(car.start(|calibration| calibration.version), Ok(version));
    }
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = stage::Stage::new("calibration-gate-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    let public = ["ana", "ben", "chloe"].map(|name| {
        say(&["new-engineer", &place(name)]).unwrap();
        place(&format!("{name}.public"))
    });
    let (team, image, flash) = (place("team.keys"), place("image"), place("flash"));
    let twice = say(&["team", &team, &public[0], &public[1], &public[0]]).unwrap_err();
    assert_eq!(twice, "one of these keys is there twice");
    say(&["team", &team, &public[0], &public[1], &public[2]]).unwrap();
    stage.put("table", include_bytes!("sample/brake.table")).unwrap();
    say(&["prepare", UNIT, "7", &place("table"), &image]).unwrap();
    assert!(say(&["prepare", UNIT, "8", &place("table"), &image]).is_err());
    assert!(
        say(&["sign", &image, &team, &place("ana.secret")])
            .unwrap()
            .ends_with("signed by engineer 0")
    );
    let again = say(&["sign", &image, &team, &place("ana.secret")]).unwrap_err();
    assert_eq!(again, "engineer 0 has signed it already: another one is needed");
    say(&["sign", &image, &team, &place("chloe.secret")]).unwrap();
    assert_eq!(say(&["install", &flash, UNIT, &team, &image]).unwrap(), "version 7 is installed");
    assert_eq!(say(&["start", &flash, UNIT, &team]).unwrap(), "version 7, 122 bytes");
    say(&["new-engineer", &place("eve")]).unwrap();
    let stranger = say(&["sign", &image, &team, &place("eve.secret")]).unwrap_err();
    assert!(stranger.ends_with("this key is not in the team"), "{stranger}");
}

#[test]
fn breaking_one_engineer_is_not_two() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    let alone = workshop.release(UNIT, 1, &[0]).unwrap();
    assert_eq!(car.install(&alone).unwrap_err(), "2 engineers must sign it, and 1 did");
    let mut twice = alone.clone();
    twice.extend_from_slice(&alone[alone.len() - SIGNED_BYTES..]);
    assert_eq!(car.install(&twice).unwrap_err(), "2 engineers must sign it, and 1 did");
    let place = twice.len() - SIGNED_BYTES;
    twice[place] = 1;
    assert_eq!(car.install(&twice).unwrap_err(), "engineer 1 did not sign this, as it is here");
    twice[place] = 3;
    assert_eq!(car.install(&twice).unwrap_err(), "engineer 3 did not sign this, as it is here");
    let nobody = workshop.release(UNIT, 1, &[]).unwrap();
    assert_eq!(car.install(&nobody).unwrap_err(), "2 engineers must sign it, and 0 did");
    assert_eq!(car.start(|_| ()).unwrap_err(), "no calibration was ever installed");
}

#[test]
fn breaking_an_older_version_whatever_it_calls_itself() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    let six = workshop.release(UNIT, 6, &[0, 1]).unwrap();
    car.install(&workshop.release(UNIT, 7, &[0, 1]).unwrap()).unwrap();
    assert_eq!(car.install(&six).unwrap_err(), "it is version 6, and version 7 is installed");
    let mut renamed = six;
    renamed[24] = 9;
    assert_eq!(car.install(&renamed).unwrap_err(), "engineer 0 did not sign this, as it is here");
    let seven = workshop.release(UNIT, 7, &[1, 2]).unwrap();
    assert_eq!(car.install(&seven).unwrap_err(), "it is version 7, and version 7 is installed");
}

#[test]
fn breaking_the_calibration_of_another_brake() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    for unit in ["BRAKE-MK3", "BRAKE-MK", "BRAKE-MK40", "brake-mk4"] {
        let other = workshop.release(unit, 9, &[0, 1]).unwrap();
        assert_eq!(car.install(&other).unwrap_err(), "it is for another kind of controller");
    }
    assert!(prepare("BRAKE-MK4-OF-THE-LEFT", 1, b"x").is_err());
    assert!(prepare("", 1, b"x").is_err());
    assert_eq!(prepare(UNIT, 1, b"").unwrap_err(), "a calibration has 1 to 4194304 bytes");
}

#[test]
fn breaking_each_byte_and_each_length_counts() {
    let workshop = Workshop::open().unwrap();
    let team = workshop.team();
    let mut image = prepare(UNIT, 3, b"a small table").unwrap();
    for engineer in [0, 1] {
        sign(&mut image, &team, engineer, &workshop.engineers[usize::from(engineer)]).unwrap();
    }
    assert!(check(&image, UNIT, &team, Some(2)).is_ok());
    for place in 0..45 {
        let mut changed = image.clone();
        changed[place] ^= 1;
        let refused = check(&changed, UNIT, &team, None).unwrap_err();
        let is_told =
            matches!(refused, Refusal::NotACalibration | Refusal::BadSignature { engineer: 0 });
        assert!(is_told, "{place}: {refused}");
    }
    // Forty-five bytes are a whole calibration that nobody signed.
    for length in (0..45).chain(46..60).chain(image.len() - 60..image.len()) {
        let cut = check(&image[..length], UNIT, &team, None).unwrap_err();
        assert_eq!(cut, Refusal::NotACalibration, "{length}");
    }
    image.push(0);
    assert_eq!(check(&image, UNIT, &team, None).unwrap_err(), Refusal::NotACalibration);
}

#[test]
fn neutral_a_refused_calibration_changes_nothing_in_the_flash() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    car.install(&workshop.release(UNIT, 5, &[0, 1]).unwrap()).unwrap();
    let before = fs::read(workshop.stage.at("car/half-a")).unwrap();
    car.install(&workshop.release(UNIT, 6, &[0]).unwrap()).unwrap_err();
    assert_eq!(fs::read(workshop.stage.at("car/half-a")).unwrap(), before);
    assert!(!workshop.stage.at("car/half-b").exists());
}

#[test]
fn inverse_a_power_cut_leaves_the_old_calibration() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    let five = workshop.release(UNIT, 5, &[0, 1]).unwrap();
    car.install(&five).unwrap();
    let six = workshop.release(UNIT, 6, &[0, 1]).unwrap();
    // The power goes while the other half is being written, or once it is whole and before the record says so.
    for written in [0, 1, six.len() / 2, six.len()] {
        fs::write(workshop.stage.at("car/half-b"), &six[..written]).unwrap();
        assert_eq!(car.start(|calibration| calibration.version), Ok(5));
    }
    assert_eq!(car.install(&six), Ok(6));
    // The half that was in use is left as it was until the next one is ready.
    assert_eq!(fs::read(workshop.stage.at("car/half-a")).unwrap(), five);
    assert_eq!(car.start(|calibration| calibration.content.len()), Ok(62_000));
}

#[test]
fn inverse_a_damaged_flash_takes_the_same_version_again() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    let five = workshop.release(UNIT, 5, &[0, 1]).unwrap();
    car.install(&five).unwrap();
    let half = workshop.stage.at("car/half-a");
    let mut damaged = five.clone();
    damaged[1_000] ^= 4;
    fs::write(&half, damaged).unwrap();
    let why = car.start(|_| ()).unwrap_err();
    assert!(why.ends_with("half-a: engineer 0 did not sign this, as it is here"), "{why}");
    let four = workshop.release(UNIT, 4, &[0, 1]).unwrap();
    assert_eq!(car.install(&four).unwrap_err(), "it is version 4, and version 5 is installed");
    assert_eq!(car.install(&five), Ok(5));
    assert_eq!(car.start(|calibration| calibration.version), Ok(5));
}

/// One bit of the record turned version 7 into version 6, 5 or 3, and the dangerous version 6 was newer than that.
#[test]
fn breaking_no_bit_of_the_record_brings_an_older_version_back() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    let [six, seven] = [6, 7].map(|version| workshop.release(UNIT, version, &[0, 1]).unwrap());
    car.install(&six).unwrap();
    car.install(&seven).unwrap();
    let record = workshop.stage.at("car/in-use");
    let good = fs::read(&record).unwrap();
    let is_refused = |car: &Controller| car.install(&six).unwrap_err();
    assert_eq!(is_refused(&car), "it is version 6, and version 7 is installed");
    for bit in 0..good.len() * 8 {
        let mut damaged = good.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        fs::write(&record, damaged).unwrap();
        let why = car.start(|_| ()).unwrap_err();
        assert!(why.ends_with("which calibration is in use: install the last one again"), "{why}");
        assert_eq!(is_refused(&car), "it is version 6, and version 7 is installed", "bit {bit}");
    }
    // That of a car of before has no check, and the signed half answers for it.
    fs::write(&record, &good[..5]).unwrap();
    assert_eq!(car.start(|calibration| calibration.version), Ok(7));
    for bit in 0..5 * 8 {
        let mut damaged = good[..5].to_vec();
        damaged[bit / 8] ^= 1 << (bit % 8);
        fs::write(&record, damaged).unwrap();
        assert!(car.start(|_| ()).is_err());
        assert_eq!(is_refused(&car), "it is version 6, and version 7 is installed", "bit {bit}");
    }
    // Gone, or damaged, the same version mends it.
    fs::remove_file(&record).unwrap();
    assert_eq!(is_refused(&car), "it is version 6, and version 7 is installed");
    assert_eq!(car.install(&seven), Ok(7));
    assert_eq!(car.start(|calibration| calibration.version), Ok(7));
}

#[test]
fn derived_an_old_half_put_back_by_hand_does_not_start() {
    let workshop = Workshop::open().unwrap();
    let car = workshop.car("car").unwrap();
    let five = workshop.release(UNIT, 5, &[0, 1]).unwrap();
    car.install(&five).unwrap();
    car.install(&workshop.release(UNIT, 6, &[0, 1]).unwrap()).unwrap();
    fs::write(workshop.stage.at("car/half-b"), five).unwrap();
    let why = car.start(|_| ()).unwrap_err();
    assert!(why.ends_with("an older calibration was put in the place of the last one"), "{why}");
}

#[test]
fn derived_the_controller_in_c_has_the_same_rules() {
    let in_c = include_str!("controller.c");
    let context = str::from_utf8(calibration::CONTEXT).unwrap();
    for line in [
        format!("static const unsigned char CONTEXT[] = \"{context}\";"),
        format!("#define NEEDED {NEEDED}u"),
        "#define TEAM_SIZE 3u".to_owned(),
        "#define MARK \"CALIB v1\"".to_owned(),
        "#define UNIT_BYTES 16u".to_owned(),
        "#define MOST_CALIBRATION_BYTES (4u << 20)".to_owned(),
    ] {
        assert!(in_c.contains(&line), "{line}");
    }
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
