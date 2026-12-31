use std::fs;
use std::process::Command;

use demonstration::{OFFICE, WILL, play, three_deposits};
use signed_pages::page_file;
use workshop::Workshop;

use super::*;

const NOT_THIS_ACT: &str = "this is not the act of this copy, as it was received";

fn workshop() -> Workshop {
    Workshop::open("deeds-register-test").unwrap()
}

#[test]
fn passing_every_act_has_a_copy_that_anybody_checks() {
    let workshop = workshop();
    let register = three_deposits(&workshop, "register").unwrap();
    let acts = [
        (1, WILL, "2 of 2"),
        (1, "sale-of-the-field.txt", "1 of 2"),
        (2, "loan.txt", "1 of 1"),
        (3, "plan/yard.txt", "2 of 2"),
    ];
    for (page, act, place) in acts {
        let copy = register.certify(page, act).unwrap();
        let file = workshop.stage.at(&format!("register/{page:06}.acts/{act}"));
        let certified = verify(&file, &copy, OFFICE, &workshop.public_key()).unwrap();
        assert_eq!((certified.page, certified.place.as_str()), (page, place));
    }
    assert_eq!(register.inspect(&workshop.public_key()), Ok((5, Vec::new())));
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = stage::Stage::new("deeds-register-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    let will = stage.put("in/will.txt", "to my sister").unwrap().display().to_string();
    stage.put("in/loan.txt", "1,200 euros").unwrap();
    let (register, secret, public) =
        (place("register"), place("mill-road.secret"), place("mill-road.public"));
    say(&["new-office", &place("mill-road")]).unwrap();
    assert_eq!(say(&["add", &register, &secret, &place("in")]).unwrap(), "page 1: 2 acts");
    assert_eq!(say(&["line", &register, &public, "1"]).unwrap().len(), 64);
    let copy = place("will.copy");
    assert!(
        say(&["copy", &register, &public, "1", "will.txt", &copy])
            .unwrap()
            .ends_with("will.copy: to give with will.txt")
    );
    let today = written_day(now_seconds().unwrap());
    let verified = say(&["verify", &will, &copy, &public]).unwrap();
    assert_eq!(verified, format!("received by mill-road on {today}: act 2 of 2, page 1"));
    assert_eq!(say(&["inspect", &register, &public]).unwrap(), "2 acts as they were received");
    assert_eq!(say(&["renew", &register, &public, "1"]).unwrap().len(), 128);
    assert_eq!(say(&["renew", &register, &public, "2"]).unwrap_err(), "the register has no page 2");
    fs::remove_file(stage.at("register/000001.acts/loan.txt")).unwrap();
    let faults = say(&["inspect", &register, &public]).unwrap_err();
    assert!(faults.starts_with("1 act as they were received\npage 1: "), "{faults}");
    assert!(
        say(&["renew", &register, &public, "1"])
            .unwrap_err()
            .starts_with("look at this first: page 1: ")
    );
    let nobody = say(&["copy", &register, &public, "1", "other.txt", &place("x")]).unwrap_err();
    assert_eq!(nobody, "other.txt: no such file was sealed");
}

#[test]
fn breaking_another_act_with_this_copy() {
    let workshop = workshop();
    let register = three_deposits(&workshop, "register").unwrap();
    let public = workshop.public_key();
    let copy = register.certify(1, WILL).unwrap();
    let refused = |text: &str| {
        let act = workshop.stage.put("shown", text).unwrap();
        verify(&act, &copy, OFFICE, &public).unwrap_err()
    };
    let will = include_str!("sample/will-of-anne.txt");
    assert_eq!(refused(&will.replace("sister", "brother")), NOT_THIS_ACT);
    assert_eq!(refused(will.trim_end()), NOT_THIS_ACT);
    assert_eq!(refused(include_str!("sample/sale-of-the-field.txt")), NOT_THIS_ACT);
    assert_eq!(refused(""), NOT_THIS_ACT);
}

#[test]
fn breaking_a_copy_that_was_changed_or_made_by_somebody_else() {
    let workshop = workshop();
    let register = three_deposits(&workshop, "register").unwrap();
    let public = workshop.public_key();
    let will = workshop.stage.at(&format!("register/000001.acts/{WILL}"));
    let copy = register.certify(1, WILL).unwrap();
    let refused = |copy: &str| verify(&will, copy, OFFICE, &public).unwrap_err();
    let not_signed = "its page: it was changed, or was not signed by this key";
    // The day is in the page, and the page is signed: `2027` in hexadecimal becomes `2017`.
    assert_eq!(refused(&copy.replace("32303237", "32303137")), not_signed);
    let mut lines: Vec<&str> = copy.lines().collect();
    let last = lines.pop().unwrap();
    assert_eq!(refused(&lines.join("\n")), "this proof is of no batch");
    lines.push(&last[1..]);
    assert!(verify(&will, &lines.join("\n"), OFFICE, &public).is_err());
    assert_eq!(refused("my own certificate"), "this is no certified copy");
    let other = crate::workshop::Workshop::open("another-office").unwrap();
    let theirs = three_deposits(&other, "register").unwrap().certify(1, WILL).unwrap();
    assert_eq!(refused(&theirs), not_signed);
    // The page of the true office, and its name on another one.
    let why = verify(&will, &copy, "hill-road", &public).unwrap_err();
    assert_eq!(why, "its page: it is of mill-road, not of hill-road");
}

#[test]
fn breaking_everything_that_an_archivist_can_do() {
    let workshop = workshop();
    let register = three_deposits(&workshop, "register").unwrap();
    let public = workshop.public_key();
    let at = |name: &str| workshop.stage.at(&format!("register/{name}"));
    let faults = || register.inspect(&public).unwrap().1;
    fs::write(at("000002.acts/loan.txt"), "Lent to Paul: 12 euros.\n").unwrap();
    assert_eq!(faults(), ["page 2: loan.txt is not the act that was received"]);
    fs::write(at("000002.acts/loan.txt"), include_str!("sample/loan-of-1200.txt")).unwrap();
    assert!(faults().is_empty());
    // The list of another deposit is whole, and is not the one of this page.
    let list = fs::read(at("000001.list")).unwrap();
    fs::write(at("000001.list"), fs::read(at("000002.list")).unwrap()).unwrap();
    assert_eq!(faults(), ["page 1: its list is not the one that was signed"]);
    fs::write(at("000001.list"), &list[1..]).unwrap();
    assert!(faults()[0].contains("it is damaged: take another copy"), "{:?}", faults());
    fs::write(at("000001.list"), list).unwrap();
    fs::remove_file(page_file(&workshop.stage.at("register"), 1)).unwrap();
    assert_eq!(faults(), ["page 1: it is missing"]);
}

#[test]
fn neutral_a_copy_says_nothing_of_the_other_acts() {
    let workshop = workshop();
    let register = three_deposits(&workshop, "register").unwrap();
    let copy = register.certify(1, WILL).unwrap();
    assert!(!copy.contains("sale-of-the-field") && !copy.contains(WILL));
    // Somebody who guesses the other act cannot check the guess: its salt is not in the copy.
    let list = fs::read_to_string(workshop.stage.at("register/000001.list")).unwrap();
    let salts: Vec<&str> = list.lines().skip(1).take(2).map(|line| &line[..64]).collect();
    assert_eq!(salts.iter().filter(|salt| copy.contains(**salt)).count(), 1);
}

#[test]
fn inverse_a_deposit_that_was_cut_begins_again() {
    let workshop = workshop();
    let register = Register::at(&workshop.stage.at("register"), OFFICE);
    // The power went after the acts and their list, and before the page.
    workshop.stage.put("register/000001.acts/half.txt", "half of a deposit").unwrap();
    workshop.stage.put("register/000001.list", "half of a list").unwrap();
    let acts = workshop.stage.put("in/will.txt", "to my sister").unwrap();
    let (page, deposit) =
        register.add(acts.parent().unwrap(), "2027-03-12", &workshop.key).unwrap();
    assert_eq!((page, deposit.acts), (1, 1));
    assert!(!workshop.stage.at("register/000001.acts/half.txt").exists());
    assert_eq!(register.deposit(1, &workshop.public_key()), Ok(deposit));
    let empty = workshop.stage.at("nothing");
    fs::create_dir(&empty).unwrap();
    let why = register.add(&empty, "2027-03-13", &workshop.key).unwrap_err();
    assert!(why.ends_with("there is nothing to seal"), "{why}");
}

/// Once signed, an act is often read-only: its copy is in the register all the same, and read-only too.
#[test]
fn neutral_an_act_that_nobody_may_change_is_received() {
    let workshop = workshop();
    let register = Register::at(&workshop.stage.at("register"), OFFICE);
    let act = workshop.stage.put("in/lease.txt", "nine years").unwrap();
    let mut rights = fs::metadata(&act).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&act, rights).unwrap();
    let (page, _) = register.add(act.parent().unwrap(), "2027-03-12", &workshop.key).unwrap();
    let copy = workshop.stage.at(&format!("register/{page:06}.acts/lease.txt"));
    assert_eq!(fs::read(&copy).unwrap(), b"nine years");
    assert!(fs::metadata(&copy).unwrap().permissions().readonly());
}

#[test]
fn derived_the_renewal_counts_every_page_list_and_act() {
    let workshop = workshop();
    let register = three_deposits(&workshop, "register").unwrap();
    let renewal = register.renewal(2).unwrap();
    assert_ne!(renewal, register.renewal(3).unwrap());
    for name in ["000001.page", "000002.list", "000001.acts/will-of-anne.txt"] {
        let path = workshop.stage.at(&format!("register/{name}"));
        let good = fs::read(&path).unwrap();
        // In a list, a space at the end changes no act, and it is counted all the same.
        fs::write(&path, [good.as_slice(), b"\n"].concat()).unwrap();
        assert_ne!(register.renewal(2).unwrap(), renewal, "{name}");
        fs::write(&path, good).unwrap();
    }
    assert_eq!(register.renewal(2).unwrap(), renewal);
    // What comes after page 2 is for the next renewal.
    fs::remove_file(workshop.stage.at("register/000003.acts/lease.txt")).unwrap();
    assert_eq!(register.renewal(2).unwrap(), renewal);
}

#[test]
fn derived_the_python_of_the_page_says_the_same() {
    let Some(python) = python::python() else { return };
    let workshop = workshop();
    let register = Register::at(&workshop.stage.at("register"), OFFICE);
    for number in 0..7 {
        workshop
            .stage
            .put(&format!("in/act-{number}.txt"), format!("act number {number}"))
            .unwrap();
    }
    let (page, deposit) =
        register.add(&workshop.stage.at("in"), "2027-03-12", &workshop.key).unwrap();
    let script = workshop.stage.put("check_copy.py", include_str!("check_copy.py")).unwrap();
    for number in 0..7 {
        let copy = register.certify(page, &format!("act-{number}.txt")).unwrap();
        let copy = workshop.stage.put("copy", copy).unwrap();
        let say = |act: &str| {
            let act = workshop.stage.at(act);
            let answer = Command::new(python).args([&script, &act, &copy]).output().unwrap();
            (answer.status.success(), String::from_utf8_lossy(&answer.stdout).trim_end().to_owned())
        };
        let expected = format!("received 2027-03-12 by mill-road, page 1, line {}", deposit.line);
        assert_eq!(say(&format!("in/act-{number}.txt")), (true, expected));
        assert_eq!(say(&format!("in/act-{}.txt", (number + 1) % 7)), (false, String::new()));
    }
}

/// Somebody opens an office of the same name, with a key of their own, and gives it a false will.
#[test]
fn breaking_the_copy_of_a_false_office_has_not_the_line_that_was_published() {
    let Some(python) = python::python() else { return };
    let (workshop, forger) = (workshop(), Workshop::open("deeds-register-forger").unwrap());
    let certified = |office: &Workshop, text: &str| {
        let register = Register::at(&office.stage.at("register"), OFFICE);
        office.stage.put("in/will.txt", text).unwrap();
        let (page, deposit) =
            register.add(&office.stage.at("in"), "2027-03-12", &office.key).unwrap();
        let copy = register.certify(page, "will.txt").unwrap();
        (office.stage.put("copy", copy).unwrap(), deposit.line.to_string())
    };
    let (copy, published) = certified(&workshop, "to my sister");
    let (false_copy, _) = certified(&forger, "to my brother");
    let script = workshop.stage.put("check_copy.py", include_str!("check_copy.py")).unwrap();
    let check = |office: &Workshop, copy: &Path, line: &[&str]| {
        let act = office.stage.at("in/will.txt");
        Command::new(python).arg(&script).args([&act, copy]).args(line).output().unwrap()
    };
    assert!(check(&workshop, &copy, &[&published]).status.success());
    let refused = check(&forger, &false_copy, &[&published]);
    assert!(!refused.status.success() && refused.stdout.is_empty());
    let why = String::from_utf8_lossy(&refused.stderr);
    assert!(why.contains("this is not the line that was published"), "{why}");
    // Without the line, the script does not believe the copy in silence.
    let unsure = check(&forger, &false_copy, &[]);
    assert!(String::from_utf8_lossy(&unsure.stderr).contains("the signature is not checked"));
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
