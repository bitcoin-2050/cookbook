use std::fs;
use std::path::{MAIN_SEPARATOR_STR, PathBuf};

use bitcoin2050_primitives::Sha256;

use super::*;
use gate::decide_and;
use policy::read_policy;
use release::{Copy, Released, SecondTime};

const FEBRUARY_28: i64 = 1_803_772_800;
const MARCH_1: i64 = 1_803_859_200;
const POLICY: &str = "\
# Two out of three, at any time.
2 of alice bob carol
# The founder alone, from March 2027.
1 of founder from 2027-03-01
";

/// Whether a line of the policy says yes to these people, at that time.
fn answer(policy: &str, signers: &[&str], now: i64) -> Option<String> {
    let ways = read_policy(policy).unwrap();
    let says_yes = |way: &&Way| way.says_yes(now, |name| signers.contains(&name)).unwrap();
    ways.iter().find(says_yes).map(|way| way.line.clone())
}

fn refusal(policy: &str) -> String {
    read_policy(policy).err().unwrap().to_string()
}

/// A gate with its folder, the keys of four people and a stranger, and a program to publish. Removed at the end.
struct Office(PathBuf);

impl Office {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("release-gate-{}-{test}", std::process::id()));
        fs::create_dir_all(folder.join("gate")).unwrap();
        let office = Self(folder);
        for name in ["alice", "bob", "carol", "founder", "mallory"] {
            make_key(&office.path(name)).unwrap();
            fs::copy(office.path(name) + ".public", office.path(&format!("gate/{name}.public")))
                .unwrap();
        }
        fs::write(office.path("gate/policy.txt"), POLICY).unwrap();
        fs::write(office.path("app.tar"), b"version 12").unwrap();
        office
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name.replace('/', MAIN_SEPARATOR_STR)).display().to_string()
    }

    fn release(&self, project: &str, number: &str) -> Release {
        Release::of_file(&self.path("app.tar"), project, number).unwrap()
    }

    fn sign(&self, name: &str, project: &str, number: &str) {
        let key = read_secret_key(&(self.path(name) + ".secret")).unwrap();
        let release = self.release(project, number);
        let file = signature_file(&self.path("app.tar"), &release, name);
        fs::write(file, release.sign(&key).unwrap()).unwrap();
    }

    fn allow(&self, project: &str, number: &str) -> Result<String, String> {
        let release = self.release(project, number);
        decide(&self.path("gate"), &self.path("app.tar"), &release, 0).unwrap()
    }
}

impl Drop for Office {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const NOBODY: &str = "no line of the policy is satisfied";

#[test]
fn passing_two_out_of_three_are_enough() {
    for signers in [&["alice", "bob"][..], &["alice", "carol"], &["bob", "carol", "alice"]] {
        let yes = answer(POLICY, signers, 0);
        assert_eq!(yes.as_deref(), Some("2 of alice bob carol"), "{signers:?}");
    }
    let office = Office::new("passing");
    office.sign("alice", "my-shop", "12");
    assert_eq!(office.allow("my-shop", "12"), Err(NOBODY.to_owned()));
    office.sign("carol", "my-shop", "12");
    assert_eq!(office.allow("my-shop", "12"), Ok("2 of alice bob carol".to_owned()));
}

/// The mistake that opens a gate to everybody: a name that nobody asks about, or a rule that is true by itself.
#[test]
fn breaking_a_policy_that_says_yes_without_a_signature_is_refused() {
    for (line, words) in [
        ("alice", "write CHECKSIG after alice, or 1 of alice"),
        ("alice bob", "write CHECKSIG after alice, or 1 of alice"),
        ("alice CHECKSIG bob", "write CHECKSIG after bob, or 1 of bob"),
        ("alice CHECKSIG IF bob ENDIF", "write CHECKSIG after bob, or 1 of bob"),
        ("alice CHECKSIG NOT", "it says yes when nobody signs"),
        ("alice CHECKSIG 1", "it says yes when nobody signs"),
        ("1804204800 CHECKLOCKTIMEVERIFY", "it says yes when nobody signs"),
    ] {
        assert_eq!(refusal(line), format!("line 1, {line}: {words}"));
        // Even when another line says yes already.
        let after = format!("1 of alice\n\n{line}\n");
        assert_eq!(refusal(&after), format!("line 3, {line}: {words}"));
    }
}

/// "The judge, unless the expert objects": whoever asks for the yes takes the signature of the expert away, and has it. `explain` said `judge`, and nothing of
/// the expert.
#[test]
fn breaking_a_policy_where_a_signature_says_no_is_refused() {
    let refused = |enough: &str, others: &str| {
        format!(
            "it says yes to {enough}, and no when {others} signs too. A signature can only say yes: whoever asks would take this one away"
        )
    };
    let until = "alice CHECKSIG IF 1803859200 CHECKLOCKTIMEVERIFY DROP 1 ELSE bob CHECKSIG ENDIF";
    for (line, enough, others) in [
        ("judge CHECKSIG SWAP expert CHECKSIG NOT BOOLAND", "judge", "expert"),
        // One of the two, and not both.
        ("alice CHECKSIG SWAP bob CHECKSIG NUMNOTEQUAL", "alice", "bob"),
        (
            "alice CHECKSIG SWAP bob CHECKSIG ADD SWAP carol CHECKSIG ADD 2 NUMEQUAL",
            "alice + bob",
            "carol",
        ),
        // Until that day, the signature of Alice stops the line where that of Bob is enough.
        (until, "bob", "alice"),
    ] {
        assert_eq!(refusal(line), format!("line 1, {line}: {}", refused(enough, others)));
    }
}

/// The rules where a signature changes the way that a script goes, and never for a no.
#[test]
fn neutral_a_signature_that_adds_a_way_is_accepted() {
    for (line, groups) in [
        (
            "carol CHECKSIG IF 1 ELSE alice CHECKSIG SWAP bob CHECKSIG BOOLAND ENDIF",
            &[&["carol"][..], &["alice", "bob"]][..],
        ),
        ("alice CHECKSIG SWAP bob CHECKSIG BOOLOR", &[&["alice"], &["bob"]]),
        ("1803859200 CHECKLOCKTIMEVERIFY DROP alice CHECKSIG", &[&["alice"]]),
    ] {
        let ways = read_policy(line).unwrap();
        assert_eq!(ways[0].groups_that_say_yes().unwrap(), groups, "{line}");
    }
}

#[test]
fn breaking_a_policy_that_means_nothing_is_refused() {
    let underflow =
        "something is missing: a signature, a key, or another item that the script asks for";
    let day_at_the_end =
        "write the day at the end of the line, once: 1 of alice and 1 of bob from 2027-03-01";
    for (line, words) in [
        ("4 of alice bob carol", "4 must agree, and 3 can: name more people"),
        ("1 of", "1 must agree, and 0 can: name more people"),
        ("0 of alice", "0: say how many must agree, 1 or more"),
        ("-1 of alice", "-1: say how many must agree, 1 or more"),
        ("two of alice bob", "two: say how many must agree, 1 or more"),
        ("2 of alice alice bob", "alice is asked twice"),
        ("alice CHECKSIG SWAP alice CHECKSIG BOOLAND", "alice is asked twice"),
        ("1 of Alice", "Alice: a name is made of small letters, digits and dashes, a letter first"),
        (
            "1 of ../alice",
            "../alice: a name is made of small letters, digits and dashes, a letter first",
        ),
        ("1 of 2pac", "2pac: a name is made of small letters, digits and dashes, a letter first"),
        // Nobody sees it before the day that it is needed.
        ("alice CHECKSIG VERIFY", "it never says yes, even when everybody signs"),
        ("1 of alice from tomorrow", "tomorrow: a day is written 2027-03-01"),
        ("1 of alice from 2027-02-29", "2027-02-29: there is no such day"),
        ("1 of alice from 2027-13-01", "2027-13-01: there is no such day"),
        ("1 of alice from 1985-12-31", "1985-12-31: write a day from 1986-01-01 on"),
        ("1 of alice and bob", "write: 2 of alice bob carol"),
        ("2 of alice bob from 2027-01-01 and 1 of carol", day_at_the_end),
        ("1 of alice from", day_at_the_end),
        ("1 of alice from 2027-01-01 from 2028-01-01", day_at_the_end),
        ("RETURN", "RETURN ends it there, and it never says yes"),
        ("1 of a b c d e f g h i j k", "10 people at most"),
        ("ADD alice CHECKSIG", underflow),
        // A mistake in a branch that opens for Alice alone.
        ("alice CHECKSIG IF ADD ELSE 0 ENDIF", underflow),
        (
            "900000 CHECKLOCKTIMEVERIFY DROP alice CHECKSIG",
            "CHECKLOCKTIMEVERIFY wants a time, in seconds since 1970",
        ),
    ] {
        assert_eq!(refusal(line), format!("line 1, {line}: {words}"));
    }
    assert_eq!(refusal("# alice\n\n"), "this policy has no line that says who may say yes");
}

#[test]
fn breaking_too_few_people_or_a_stranger_are_refused() {
    for signers in [&["alice"][..], &["carol", "founder"], &["mallory", "alice"], &[]] {
        assert_eq!(answer(POLICY, signers, 0), None, "{signers:?}");
    }
    let office = Office::new("stranger");
    office.sign("alice", "my-shop", "12");
    // Mallory signs, and gives her signature the name of Bob.
    office.sign("mallory", "my-shop", "12");
    let file_of =
        |name| signature_file(&office.path("app.tar"), &office.release("my-shop", "12"), name);
    fs::rename(file_of("mallory"), file_of("bob")).unwrap();
    assert_eq!(office.allow("my-shop", "12"), Err(NOBODY.to_owned()));
}

/// What was signed is this file, for this project, under this number: nothing of it can be changed afterwards.
#[test]
fn breaking_a_signature_is_good_for_one_release() {
    let office = Office::new("one-release");
    for name in ["alice", "bob"] {
        office.sign(name, "my-shop", "12");
    }
    assert_eq!(office.allow("my-bank", "12"), Err(NOBODY.to_owned()));
    // The same signatures, under the name of those of the next release.
    for name in ["alice", "bob"] {
        let app = office.path("app.tar");
        fs::copy(format!("{app}.12.{name}.signature"), format!("{app}.13.{name}.signature"))
            .unwrap();
    }
    assert_eq!(office.allow("my-shop", "13"), Err(NOBODY.to_owned()));
    let content = fs::read(office.path("app.tar")).unwrap();
    fs::write(office.path("app.tar"), b"version 12, and a thief").unwrap();
    assert_eq!(office.allow("my-shop", "12"), Err(NOBODY.to_owned()));
    fs::write(office.path("app.tar"), content).unwrap();
    assert!(office.allow("my-shop", "12").is_ok());
}

/// Somebody writes in the folder of the file, and changes it between the "yes" and the command that publishes.
#[test]
fn breaking_what_goes_out_is_what_was_judged() {
    let office = Office::new("copy");
    for name in ["alice", "bob"] {
        office.sign(name, "my-shop", "12");
    }
    let (app, out) = (office.path("app.tar"), office.path("out.tar"));
    fs::write(&out, "version 11").unwrap();
    let (copy, sha256) = Copy::of(&app, Path::new(&out)).unwrap();
    fs::write(&app, "a thief").unwrap();
    let release = Release::new("my-shop", "12", sha256).unwrap();
    assert!(decide(&office.path("gate"), &app, &release, 0).unwrap().is_ok());
    assert_eq!(fs::read(&out).unwrap(), b"version 11");
    copy.keep().unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"version 12");

    // Changed before, it is refused, and what went out last stays.
    let (copy, sha256) = Copy::of(&app, Path::new(&out)).unwrap();
    let release = Release::new("my-shop", "12", sha256).unwrap();
    let decision = decide(&office.path("gate"), &app, &release, 0).unwrap();
    assert_eq!(decision, Err(NOBODY.to_owned()));
    drop(copy);
    assert_eq!(fs::read(&out).unwrap(), b"version 12");
    assert!(!Path::new(&office.path("out.tar.unfinished")).exists());
}

/// Whoever may write in a folder leads what we write there over a file of ours.
#[cfg(unix)]
#[test]
fn breaking_a_link_is_never_followed() {
    use std::os::unix::fs::symlink;
    let office = Office::new("link");
    for name in ["alice", "bob"] {
        office.sign(name, "my-shop", "12");
    }
    let letter = office.path("letter");
    fs::write(&letter, "of ours").unwrap();
    for name in ["gate/released.txt.unfinished", "out.tar.unfinished"] {
        symlink(&letter, office.path(name)).unwrap();
    }
    // A lock that is a link would make a file where somebody else wants one.
    let lock = office.path("gate/released.txt.lock");
    symlink("nowhere", &lock).unwrap();
    let release = office.release("my-shop", "12");
    let refusal = decide(&office.path("gate"), &office.path("app.tar"), &release, 0).unwrap_err();
    assert_eq!(refusal.to_string(), format!("{lock}: a link is in the place of this file"));
    assert!(!Path::new(&office.path("gate/nowhere")).exists());
    fs::remove_file(lock).unwrap();
    assert!(office.allow("my-shop", "12").is_ok());
    let out = office.path("out.tar");
    Copy::of(&office.path("app.tar"), Path::new(&out)).unwrap().0.keep().unwrap();
    assert_eq!(fs::read_to_string(&letter).unwrap(), "of ours");
    assert_eq!(fs::read(&out).unwrap(), b"version 12");
    assert!(!Path::new(&out).is_symlink());
}

/// "Open the antenna", signed by two people: whoever recorded it sends it again, with its true signatures, and it was obeyed twice.
#[test]
fn breaking_an_order_is_obeyed_once() {
    let office = Office::new("obeyed-once");
    let (gate, order, out) = (office.path("gate"), office.path("app.tar"), office.path("out"));
    let ask = |number: &str| {
        allow_once(&gate, &order, &office.release("antenna", number), Path::new(&out), 0).unwrap()
    };
    assert_eq!(ask("7"), Err(NOBODY.to_owned()));
    assert!(!Path::new(&out).exists());
    for name in ["alice", "bob"] {
        office.sign(name, "antenna", "7");
        office.sign(name, "antenna", "8");
    }
    assert!(ask("7").is_ok());
    assert_eq!(fs::read(&out).unwrap(), b"version 12");
    fs::remove_file(&out).unwrap();
    let refused =
        |last: &str| Err(format!("antenna {last} went out already: sign a larger number"));
    assert_eq!(ask("7"), refused("7"));
    assert!(!Path::new(&out).exists(), "nothing to obey");
    assert!(ask("8").is_ok());
    assert_eq!(ask("7"), refused("8"));
    // For a program, the same one may go out again.
    assert!(decide(&gate, &order, &office.release("antenna", "8"), 0).unwrap().is_ok());
}

/// Somebody kept the release 12, which has a hole, with its true signatures.
#[test]
fn breaking_an_older_release_does_not_come_back() {
    let office = Office::new("older");
    let publish = |number: &str| {
        for name in ["alice", "bob"] {
            office.sign(name, "my-shop", number);
        }
        office.allow("my-shop", number)
    };
    assert!(publish("12").is_ok());
    assert!(publish("13").is_ok());
    let refused =
        |last: &str| Err(format!("my-shop {last} went out already: sign a larger number"));
    assert_eq!(publish("12"), refused("13"));
    // Another content under the number that went out.
    fs::write(office.path("app.tar"), b"version 13, changed").unwrap();
    assert_eq!(publish("13"), refused("13"));
    // To go back to an old content, people sign it under a new number.
    fs::write(office.path("app.tar"), b"version 12").unwrap();
    assert!(publish("14").is_ok());
}

/// The file that says what went out is damaged, emptied, or gone: the release 12 would pass for the first one.
#[test]
fn breaking_what_went_out_is_never_forgotten() {
    let office = Office::new("forgotten");
    for number in ["14", "12"] {
        for name in ["alice", "bob"] {
            office.sign(name, "my-shop", number);
        }
    }
    office.allow("my-shop", "14").unwrap();
    let file = office.path("gate/released.txt");
    let whole = fs::read_to_string(&file).unwrap();
    let release = office.release("my-shop", "12");
    let error = || {
        let decided = decide(&office.path("gate"), &office.path("app.tar"), &release, 0);
        decided.unwrap_err().to_string()
    };
    for damaged in [whole.replace("14", "l4"), String::new(), whole[..whole.len() - 9].to_owned()] {
        fs::write(&file, damaged).unwrap();
        let expected =
            format!("{file}: it is damaged. Put its last copy back: it says what went out");
        assert_eq!(error(), expected);
    }
    fs::remove_file(&file).unwrap();
    assert!(error().ends_with("Put its last copy back: it says what went out"), "{}", error());
}

/// The disk loses one bit, wherever it is, or a copy stops between two lines. `antenna 7` could be read `antenna 5`, and the order would be obeyed again.
#[test]
fn breaking_one_bit_of_what_went_out_is_never_believed() {
    let office = Office::new("one-bit");
    let path = office.path("gate/released.txt");
    let file = Path::new(&path);
    let order = office.release("antenna", "7");
    let mut released = Released::open(file).unwrap();
    released.remember(&office.release("my-shop", "12")).unwrap();
    released.remember(&order).unwrap();
    drop(released);
    let whole = fs::read(file).unwrap();
    let is_believed = |bytes: &[u8]| {
        fs::write(file, bytes).unwrap();
        Released::open(file).is_ok()
    };
    for place in 0..whole.len() {
        assert!(!is_believed(&whole[..place]), "cut at {place}");
        for bit in 0..8 {
            let mut damaged = whole.clone();
            damaged[place] ^= 1 << bit;
            assert!(!is_believed(&damaged), "byte {place}, bit {bit}");
        }
    }
    // Its copy is put back, and it remembers.
    assert!(is_believed(&whole));
    assert!(Released::open(file).unwrap().refusal_of(&order, SecondTime::Refused).is_some());
}

/// The machine stopped in the very first call, before anything was written: nothing went out, and the next call goes on by itself.
#[test]
fn passing_a_first_time_that_was_cut_starts_again() {
    let office = Office::new("cut");
    for name in ["alice", "bob"] {
        office.sign(name, "my-shop", "12");
    }
    let (file, beside) = (office.path("gate/released.txt"), office.path("gate/released.txt.lock"));
    fs::write(&beside, "").unwrap();
    assert!(office.allow("my-shop", "12").is_ok());
    // Cut a little later: the file is there, and the mark that says so is not.
    fs::write(&beside, "").unwrap();
    assert!(office.allow("my-shop", "12").is_ok());
    // The mark is back: the file that says what went out must be there.
    fs::remove_file(&file).unwrap();
    let decided =
        decide(&office.path("gate"), &office.path("app.tar"), &office.release("my-shop", "12"), 0);
    let error = decided.unwrap_err().to_string();
    assert!(error.ends_with("Put its last copy back: it says what went out"), "{error}");
}

/// The computer was cut between the two files of a key, or inside the first one.
#[test]
fn inverse_a_key_half_made_is_finished_when_asked_again() {
    let office = Office::new("half-made");
    let (name, there) = (office.path("alice"), "it is there already");
    let (secret, public) = (name.clone() + ".secret", name.clone() + ".public");
    let before = [&secret, &public].map(|file| fs::read(file).unwrap());
    assert!(make_key(&name).unwrap_err().to_string().ends_with(there));
    fs::remove_file(&public).unwrap();
    make_key(&name).unwrap();
    assert_eq!([&secret, &public].map(|file| fs::read(file).unwrap()), before);

    fs::remove_file(&public).unwrap();
    for cut_at in [0, 1, before[0].len() - 1] {
        fs::write(&secret, &before[0][..cut_at]).unwrap();
        let error = make_key(&name).unwrap_err().to_string();
        assert!(error.ends_with("while it was written, delete it and ask again"), "{error}");
        assert!(!Path::new(&public).exists(), "{cut_at}");
    }
    // The key of somebody else has this name: no secret one is made that does not go with it.
    fs::remove_file(&secret).unwrap();
    fs::write(&public, &before[1]).unwrap();
    assert!(make_key(&name).unwrap_err().to_string().ends_with(there));
    assert!(!Path::new(&secret).exists());
}

/// One bit of the file says how the key is built: another structure would take hours to check. The bytes 16 to 31 are not looked at: a
/// change there makes other signatures, good ones too, and nothing can tell.
#[test]
fn breaking_a_secret_key_that_the_disk_changed_is_refused_at_once() {
    let office = Office::new("damaged-key");
    let file = office.path("alice") + ".secret";
    let whole = fs::read(&file).unwrap();
    let started = std::time::Instant::now();
    for place in (0..16).chain(32..whole.len()) {
        let mut changed = whole.clone();
        changed[place] ^= 1;
        fs::write(&file, changed).unwrap();
        let refusal = read_secret_key(&file).err().unwrap_or_default();
        // The two bytes that say the structure may say one that does not exist.
        let is_named = refusal == format!("{file}: this key is damaged");
        assert!(is_named || (64..66).contains(&place), "{place}: {refusal}");
        assert!(refusal.starts_with(&file), "{place}: {refusal}");
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(60), "{:?}", started.elapsed());
}

#[cfg(unix)]
#[test]
fn breaking_a_secret_key_that_others_can_read_signs_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let office = Office::new("open-key");
    let file = office.path("alice") + ".secret";
    let read_with = |mode| {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        read_secret_key(&file).err()
    };
    let refused = Some(format!("{file}: others can read this key: chmod 600 {file}"));
    for mode in [0o644, 0o640, 0o660, 0o602] {
        assert_eq!(read_with(mode), refused, "{mode:o}");
    }
    assert_eq!(read_with(0o600), None);
    assert_eq!(read_with(0o400), None);
}

/// The file of Bob holds the key of Alice, by mistake: with one signature under two names, she would be enough.
#[test]
fn breaking_one_key_under_two_names_is_refused() {
    let office = Office::new("same-key");
    fs::copy(office.path("gate/alice.public"), office.path("gate/bob.public")).unwrap();
    office.sign("alice", "my-shop", "12");
    let release = office.release("my-shop", "12");
    let [of_alice, of_bob] =
        ["alice", "bob"].map(|name| signature_file(&office.path("app.tar"), &release, name));
    fs::copy(of_alice, of_bob).unwrap();
    let words = "alice.public and bob.public are the same key: one person would count for two";
    let decided = decide(&office.path("gate"), &office.path("app.tar"), &release, 0);
    assert_eq!(decided.unwrap_err().to_string(), words);
    // `explain` says it too, the day that the policy is written.
    assert_eq!(Gate::open(&office.path("gate")).err().unwrap().to_string(), words);
}

/// A wait that nothing measures here would be read by people, and passed over by the gate.
#[test]
fn breaking_a_wait_that_means_nothing_here_is_refused() {
    let age = "CHECKSEQUENCEVERIFY waits for the age of a coin, and there is none here: write a day, 1 of founder from 2027-03-01";
    for (line, words) in [
        ("1000 CHECKSEQUENCEVERIFY DROP founder CHECKSIG", age),
        ("1000 OP_CHECKSEQUENCEVERIFY DROP founder CHECKSIG", age),
        // In a branch that Alice alone opens.
        ("alice CHECKSIG IF 9 CHECKSEQUENCEVERIFY ELSE founder CHECKSIG ENDIF", age),
        ("NOP5 founder CHECKSIG", "an `OP_NOP` kept for a rule to come"),
    ] {
        assert_eq!(refusal(line), format!("line 1, {line}: {words}"));
    }
}

/// The hash of a file is the same whatever the size of the pieces that are read.
#[test]
fn neutral_a_large_file_has_the_hash_of_its_content() {
    let office = Office::new("large");
    let content: Vec<u8> = (0..300_001_u32).map(|index| (index % 251) as u8).collect();
    fs::write(office.path("app.tar"), &content).unwrap();
    assert_eq!(office.release("my-shop", "12").sha256, Sha256::digest(&content));
}

/// One line that cannot say yes today does not stop those that can.
#[test]
fn neutral_a_line_that_fails_leaves_the_others_alone() {
    let policy = "alice CHECKSIG VERIFY bob CHECKSIG\n1 of dave2 from 2027-03-01\n1 of founder";
    assert_eq!(answer(policy, &["founder"], 0).as_deref(), Some("1 of founder"));
    let first = "alice CHECKSIG VERIFY bob CHECKSIG";
    assert_eq!(answer(policy, &["alice", "bob"], 0).as_deref(), Some(first));
}

#[test]
fn neutral_the_same_release_may_go_out_again_and_projects_do_not_mix() {
    let office = Office::new("again");
    for (project, number) in [("my-shop", "12"), ("my-bank", "3"), ("my-shop", "12")] {
        for name in ["alice", "bob"] {
            office.sign(name, project, number);
        }
        assert!(office.allow(project, number).is_ok(), "{project} {number}");
    }
}

#[test]
fn inverse_the_founder_waits_for_the_day_and_not_after() {
    let line = "1 of founder from 2027-03-01";
    assert_eq!(answer(POLICY, &["founder"], MARCH_1 - 1), None);
    assert_eq!(answer(POLICY, &["founder"], MARCH_1).as_deref(), Some(line));
    // The day before, the last of a February of 28 days; and that of a year that has 29.
    for (day, seconds) in [
        ("2027-02-28", FEBRUARY_28),
        ("2028-02-29", 1_835_395_200),
        ("2000-03-01", 951_868_800),
        ("1986-01-01", 504_921_600),
        ("2100-12-31", 4_133_894_400),
    ] {
        let policy = format!("1 of alice from {day}");
        assert_eq!(answer(&policy, &["alice"], seconds - 1), None, "{day}");
        assert_eq!(answer(&policy, &["alice"], seconds), Some(policy), "{day}");
    }
}

/// What `explain` prints: nobody has to read a script to know who holds the gate.
#[test]
fn derived_the_groups_that_open_each_line_are_named() {
    let policy = "1 of alice bob and 1 of dave erin\n2 of alice bob carol\n";
    let expected = "\
1 of alice bob and 1 of dave erin
    alice + dave
    bob + dave
    alice + erin
    bob + erin
2 of alice bob carol
    alice + bob
    alice + carol
    bob + carol";
    assert_eq!(explain(&read_policy(policy).unwrap()).unwrap(), expected);
}

/// A rule that `of` cannot say: Carol, or the two others.
#[test]
fn derived_a_script_says_the_rest() {
    let line = "carol CHECKSIG IF 1 ELSE alice CHECKSIG SWAP bob CHECKSIG BOOLAND ENDIF";
    let ways = read_policy(line).unwrap();
    let groups = ways[0].groups_that_say_yes().unwrap();
    assert_eq!(groups, [vec!["carol"], vec!["alice", "bob"]]);
}

#[test]
fn derived_a_folder_without_a_key_says_which_one() {
    let office = Office::new("no-key");
    fs::remove_file(office.path("gate/founder.public")).unwrap();
    let release = office.release("my-shop", "12");
    let error = decide(&office.path("gate"), &office.path("app.tar"), &release, 0).unwrap_err();
    let file = office.path("gate/founder.public");
    assert!(error.to_string().starts_with(&format!("{file}: ")), "{error}");
}

/// Two deployments for one copy, at the same moment. The thief may only ask: their file, that nobody signed, took the place of the one that was being judged,
/// and went out with its "yes".
#[test]
fn breaking_a_file_that_nobody_signed_never_takes_the_place_of_the_judged_one() {
    let office = Office::new("two-copies");
    for name in ["alice", "bob"] {
        office.sign(name, "my-shop", "12");
    }
    let (app, evil, out) =
        (office.path("app.tar"), office.path("evil.tar"), office.path("out.tar"));
    fs::write(&evil, "a thief").unwrap();
    let (copy, sha256) = Copy::of(&app, Path::new(&out)).unwrap();
    let (evil_copy, evil_sha256) = Copy::of(&evil, Path::new(&out)).unwrap();
    let release = Release::new("my-shop", "12", sha256).unwrap();
    let evil_release = Release::new("my-shop", "12", evil_sha256).unwrap();
    let gate = office.path("gate");
    assert!(decide(&gate, &app, &release, 0).unwrap().is_ok());
    assert_eq!(decide(&gate, &evil, &evil_release, 0).unwrap(), Err(NOBODY.to_owned()));
    copy.keep().unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"version 12");
    drop(evil_copy);
    assert_eq!(fs::read(&out).unwrap(), b"version 12");
}

/// Two releases with all their signatures, deployed at the same moment: 12 was judged first, and its copy came after that of 13.
#[test]
fn breaking_the_copy_of_an_older_release_never_comes_last() {
    let office = Office::new("order");
    let out = office.path("out.tar");
    let gate = office.path("gate");
    let sign = |file: &str, number: &str| {
        let release = Release::of_file(file, "my-shop", number).unwrap();
        for name in ["alice", "bob"] {
            let key = read_secret_key(&(office.path(name) + ".secret")).unwrap();
            let signature = release.sign(&key).unwrap();
            fs::write(signature_file(file, &release, name), signature).unwrap();
        }
        release
    };
    let (older, newer) = (office.path("app.tar"), office.path("newer.tar"));
    fs::write(&newer, "version 13").unwrap();
    let (release_12, release_13) = (sign(&older, "12"), sign(&newer, "13"));
    std::thread::scope(|scope| {
        let (copy, _) = Copy::of(&older, Path::new(&out)).unwrap();
        let yes = decide_and(&gate, &older, &release_12, 0, SecondTime::Allowed, || {
            // 13 is asked for now: it has all the time to go out before us, and has to wait.
            scope.spawn(|| {
                assert!(publish(&gate, &newer, &release_13, Path::new(&out), 0).unwrap().is_ok());
            });
            std::thread::sleep(std::time::Duration::from_millis(500));
            copy.keep()
        });
        assert!(yes.unwrap().is_ok());
    });
    assert_eq!(fs::read(&out).unwrap(), b"version 13");
}

/// Whoever may only ask would fill the disk of the machine that publishes: here there is not even a folder for the copy, and the answer is no.
#[test]
fn neutral_a_file_that_nobody_signed_is_not_even_copied() {
    let office = Office::new("no-copy");
    let (app, out) = (office.path("app.tar"), office.path("no-folder/out.tar"));
    let release = office.release("my-shop", "12");
    let answer = publish(&office.path("gate"), &app, &release, Path::new(&out), 0).unwrap();
    assert_eq!(answer, Err(NOBODY.to_owned()));
    for name in ["alice", "bob"] {
        office.sign(name, "my-shop", "12");
    }
    let error = publish(&office.path("gate"), &app, &release, Path::new(&out), 0).unwrap_err();
    assert!(error.to_string().starts_with(&office.path("no-folder")), "{error}");
}

/// The file changed between the first look and the copy: the copy is what is judged.
#[test]
fn breaking_a_file_changed_before_its_copy_is_refused() {
    let office = Office::new("changed-before");
    for name in ["alice", "bob"] {
        office.sign(name, "my-shop", "12");
    }
    let (app, out) = (office.path("app.tar"), office.path("out.tar"));
    let signed = office.release("my-shop", "12");
    fs::write(&app, "a thief").unwrap();
    let answer = publish(&office.path("gate"), &app, &signed, Path::new(&out), 0).unwrap();
    assert_eq!(answer, Err(NOBODY.to_owned()));
    assert!(!Path::new(&out).exists());
}

/// In the place of a signature, a device that never ends would fill the memory. In the place of the file, a pipe would keep the gate waiting.
#[cfg(unix)]
#[test]
fn breaking_what_is_no_file_is_neither_signed_nor_judged() {
    let office = Office::new("no-file");
    let app = office.path("app.tar");
    let signature = signature_file(&app, &office.release("my-shop", "12"), "alice");
    std::os::unix::fs::symlink("/dev/zero", signature).unwrap();
    assert_eq!(office.allow("my-shop", "12"), Err(NOBODY.to_owned()));
    fs::remove_file(&app).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(&app).status().unwrap().success());
    let refusal = format!("{app}: this is no file: a pipe, a socket or a device");
    assert_eq!(sha256_of(&app).unwrap_err(), refusal);
    assert_eq!(Copy::of(&app, Path::new(&office.path("out.tar"))).err().unwrap(), refusal);
}

/// People compare these letters before they sign: they are those of the line that they sign, and of `sha256sum`.
#[test]
fn derived_the_letters_to_compare_are_those_that_are_signed() {
    let office = Office::new("hash");
    let shown = hex::encode(&sha256_of(&office.path("app.tar")).unwrap());
    assert_eq!(office.release("my-shop", "12").to_string(), format!("my-shop 12 {shown}"));
    assert_eq!(shown, hex::encode(&Sha256::digest(b"version 12")));
}
