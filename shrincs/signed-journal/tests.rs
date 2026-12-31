use std::path::PathBuf;

use bitcoin2050_primitives::Sha256;
use journal::{DIGEST_CHARACTERS, FIRST_LINE, next_digest};
use keys::make_keys;

use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

const REWRITTEN: &str = "it was changed, or a line was added or removed before it";

/// The disk is full in the middle of a signature. Whoever checked the journal before the next line read that it was cut. The program that plays this may write
/// 20 KB in a file, or 40, and no more: a signature takes twelve.
#[cfg(unix)]
#[test]
fn neutral_a_line_that_had_no_room_leaves_nothing_of_itself() {
    const ALONE: &str = "SIGNED_JOURNAL_WITH_LITTLE_ROOM";
    if std::env::var_os(ALONE).is_none() {
        let words = "trap '' XFSZ; ulimit -f 40; exec \"$0\" --exact \"$1\"";
        let name = "tests::neutral_a_line_that_had_no_room_leaves_nothing_of_itself";
        let mut shell = std::process::Command::new("sh");
        shell.args(["-c", words]).arg(std::env::current_exe().unwrap()).arg(name);
        let played = shell.env(ALONE, "yes").output().unwrap();
        let said = String::from_utf8_lossy(&played.stdout);
        assert!(played.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let office = Office::new("no-room");
    // Some shells count 512 bytes, and others a thousand.
    let (before, error) = std::iter::repeat_with(|| (office.check().unwrap(), office.sign()))
        .find_map(|(before, signed)| Some((before, signed.err()?)))
        .unwrap();
    assert_eq!(error, "journal: File too large (os error 27)");
    assert_eq!(office.check(), Ok(before));
    office.add("Joe opened the safe").unwrap();
}

/// A journal of four lines, `Ana`, `Ben`, a signature, `Eve`, and its keys. Removed at the end.
struct Office(PathBuf);

impl Office {
    fn new(name: &str) -> Office {
        let name = format!("signed-journal-{}-{name}", std::process::id());
        let office = Office(std::env::temp_dir().join(name));
        fs::create_dir_all(&office.0).unwrap();
        office.write_keys("");
        office.add("Ana opened the safe").unwrap();
        office.add("Ben took 200 euros").unwrap();
        office.sign().unwrap();
        office.add("Eve closed the safe").unwrap();
        office
    }

    fn write_keys(&self, prefix: &str) {
        let [secret, public] =
            ["secret", "public"].map(|name| self.0.join(format!("{prefix}{name}")));
        make_keys(&secret, &public).unwrap();
    }

    fn at(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }

    fn run(&self, words: &[&str]) -> Result<String, String> {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        let answer = run(&words).map_err(|error| error.to_string());
        let folder = format!("{}{}", self.0.display(), std::path::MAIN_SEPARATOR);
        answer.map(|text| text.replace(&folder, "")).map_err(|text| text.replace(&folder, ""))
    }

    fn add(&self, text: &str) -> Result<String, String> {
        self.run(&["add", &self.at("journal"), text])
    }

    /// Signs as somebody who keeps the digest of each signature for the next one.
    fn sign(&self) -> Result<String, String> {
        let before = fs::read_to_string(self.at("kept")).unwrap_or("first".to_owned());
        let signed = self.sign_after(&before)?;
        fs::write(self.at("kept"), signed.rsplit_once(' ').unwrap().1).unwrap();
        Ok(signed)
    }

    fn sign_after(&self, before: &str) -> Result<String, String> {
        self.run(&["sign", &self.at("secret"), &self.at("journal"), before])
    }

    fn check(&self) -> Result<String, String> {
        self.run(&["check", &self.at("public"), &self.at("journal")])
    }

    fn lines(&self) -> Vec<String> {
        let journal = fs::read_to_string(self.at("journal")).unwrap();
        journal.lines().skip(1).map(str::to_owned).collect()
    }

    fn write(&self, lines: &[String]) {
        let journal: String = lines.iter().map(|line| format!("{line}\n")).collect();
        fs::write(self.at("journal"), FIRST_LINE.to_owned() + &journal).unwrap();
    }
}

impl Drop for Office {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The lines, each with the digest that it should have: what a thief who knows the format writes.
fn with_new_digests(lines: &[String]) -> Vec<String> {
    let mut digest = Sha256::digest(FIRST_LINE.as_bytes());
    let rewritten = lines.iter().map(|line| {
        let rest = &line[DIGEST_CHARACTERS..];
        digest = next_digest(&digest, rest.as_bytes());
        format!("{}{rest}", hex::encode(&digest))
    });
    rewritten.collect()
}

#[test]
fn passing_a_journal_says_what_is_signed() {
    let office = Office::new("passing");
    assert_eq!(office.check().unwrap(), "journal: 4 lines, the first 2 are signed");
    assert!(office.sign().unwrap().starts_with("journal: 4 lines signed, up to "));
    assert_eq!(office.check().unwrap(), "journal: 5 lines, the first 4 are signed");
}

#[test]
fn breaking_a_line_changed_added_or_removed_is_named() {
    let office = Office::new("changed");
    let good = office.lines();
    let mut changed = good.clone();
    changed[1] = changed[1].replace("200", "20");
    let mut added = good.clone();
    added.insert(1, good[1].replace("Ben", "Joe"));
    let mut removed = good.clone();
    removed.remove(0);
    for (lines, place) in [(changed, 2), (added, 2), (removed, 1)] {
        office.write(&lines);
        assert_eq!(office.check(), Err(format!("journal: line {place}: {REWRITTEN}")));
        assert_eq!(office.add("more"), Err(format!("journal: line {place}: {REWRITTEN}")));
        assert_eq!(office.lines(), lines);
    }
    fs::write(office.at("journal"), format!("{FIRST_LINE}short\n")).unwrap();
    assert_eq!(office.check(), Err("journal: line 1: it is too short".to_owned()));
}

/// A thief writes the whole journal again, and leaves the signatures out. The signature of the next evening would make it good, for ever.
#[test]
fn breaking_a_journal_written_again_without_its_signatures_is_not_signed() {
    let office = Office::new("whitened");
    let kept = fs::read_to_string(office.at("kept")).unwrap();
    let mut lines = office.lines();
    lines.retain(|line| !line.contains(" signature "));
    lines[1] = lines[1].replace("200", "20");
    office.write(&with_new_digests(&lines));
    let gone = "journal: the line of the digest that you kept is gone";
    assert_eq!(office.sign_after(&kept), Err(gone.to_owned()));
    assert_eq!(office.lines(), with_new_digests(&lines));

    // Nobody signs without a word of what they know, nor says `first` twice.
    let without = office.run(&["sign", &office.at("secret"), &office.at("journal")]);
    assert_eq!(without, Err(WHAT_THE_SIGNER_KNOWS.to_owned()));
    let again = Office::new("signed-twice");
    let why = "journal: it is signed already: give the digest that the last signature gave";
    assert_eq!(again.sign_after("first"), Err(why.to_owned()));
}

/// With every digest made again, the signature is what is left: neither `check` nor `sign` takes it.
#[test]
fn breaking_a_journal_written_again_does_not_have_the_signature() {
    let office = Office::new("rewritten");
    let mut lines = office.lines();
    lines[1] = lines[1].replace("200", "20");
    office.write(&with_new_digests(&lines));
    let expected = Err("journal: line 3: the journal was not signed by this key".to_owned());
    assert_eq!(office.check(), expected);
    assert_eq!(office.sign(), expected);
}

/// A thief writes the whole journal again, and leaves the signature out: every line agrees with the one before. Without a word of yours, a
/// check that runs at night must not take it.
#[test]
fn breaking_a_journal_that_nobody_signed_is_not_good() {
    let office = Office::new("unsigned");
    let digest = office.sign().unwrap().rsplit_once(' ').unwrap().1.to_owned();
    let mut lines = office.lines();
    lines.retain(|line| !line.contains(" signature "));
    office.write(&with_new_digests(&lines));
    let why = "no line is signed: whoever writes in this file may have written them all";
    assert_eq!(office.check(), Err(format!("journal: {why}")));

    let check =
        |proof: &str| office.run(&["check", &office.at("public"), &office.at("journal"), proof]);
    assert_eq!(check("unsigned").unwrap(), "journal: 3 lines, the first 0 are signed");
    let gone = "journal: the line of the digest that you kept is gone";
    assert_eq!(check(&digest), Err(gone.to_owned()));
    // A signature of the first day, before any line, covers none of those that came after.
    fs::remove_file(office.at("journal")).unwrap();
    fs::remove_file(office.at("kept")).unwrap();
    drop(Journal::open(Path::new(&office.at("journal")), Duration::ZERO).unwrap());
    office.sign().unwrap();
    office.add("Ana opened the safe").unwrap();
    assert_eq!(office.check(), Err(format!("journal: {why}")));
    office.sign().unwrap();
    assert_eq!(office.check().unwrap(), "journal: 3 lines, the first 2 are signed");
}

/// A server keeps its journal open. Somebody cleans the disk, `logrotate` gives the file another name, or a thief puts a journal of their own there: the
/// server was told "line 5", and this line was nowhere.
#[test]
fn breaking_a_line_for_a_journal_that_was_taken_away_is_not_told_as_written() {
    let office = Office::new("taken-away");
    let (path, aside) = (PathBuf::from(office.at("journal")), PathBuf::from(office.at("aside")));
    let mut open = Journal::open(&path, PATIENCE).unwrap();
    let secret_key =
        read_secret_key(Path::new(&office.at("secret")), structure_of_keys().unwrap()).unwrap();
    let digest = fs::read_to_string(office.at("kept")).unwrap();
    let before = read_before(&digest.into()).unwrap();
    let why = "it was removed or moved while it was open, and this line is nowhere: open the journal again";
    let refused = Err(format!("{}: {why}", path.display()));

    fs::rename(&path, &aside).unwrap();
    let whole = fs::read(&aside).unwrap();
    assert_eq!(open.add("Ana opened the safe"), refused);
    assert!(!path.exists());
    fs::write(&path, FIRST_LINE).unwrap();
    assert_eq!(open.add("Ana opened the safe"), refused);
    assert_eq!(open.sign(&secret_key, before).unwrap_err(), refused.clone().unwrap_err());
    assert_eq!(fs::read(&path).unwrap(), FIRST_LINE.as_bytes());
    assert_eq!(fs::read(&aside).unwrap(), whole);

    // Put back in its place, it goes on.
    fs::remove_file(&path).unwrap();
    fs::rename(&aside, &path).unwrap();
    assert_eq!(open.add("Ana opened the safe"), Ok(5));
    fs::remove_file(&path).unwrap();
    assert_eq!(open.add("Ben took 200 euros"), refused);

    // Opened again, it is another journal, whose first event says which one came before.
    let last = hex::encode(&open.digest());
    drop(open);
    let mut new = Journal::open(&path, PATIENCE).unwrap();
    assert_eq!(new.add(&format!("after the line {last}")), Ok(1));
}

/// The same, with a copy left in its place: it says the same, has the same length, and on Windows the moment when the first one was made.
#[test]
fn breaking_a_line_for_a_journal_that_a_copy_replaced_is_not_told_as_written() {
    let office = Office::new("copy-in-its-place");
    let (path, aside) = (PathBuf::from(office.at("journal")), PathBuf::from(office.at("aside")));
    let mut open = Journal::open(&path, PATIENCE).unwrap();
    fs::rename(&path, &aside).unwrap();
    fs::copy(&aside, &path).unwrap();
    let whole = fs::read(&path).unwrap();
    let words = "it was removed or moved while it was open, and this line is nowhere: open the journal again";
    assert_eq!(open.add("Ana opened the safe"), Err(format!("{}: {words}", path.display())));
    assert_eq!((fs::read(&path).unwrap(), fs::read(&aside).unwrap()), (whole.clone(), whole));
}

#[test]
fn inverse_the_keys_that_this_program_makes_sign_and_check() {
    let office = Office::new("own-keys");
    let [secret, public] = ["my.secret", "my.public"].map(|name| office.at(name));
    let made = office.run(&["keygen", &secret, &public]).unwrap();
    assert_eq!(made, "my.secret: keep it for yourself\nmy.public: give it to those who verify");
    let journal = office.at("another");
    office.run(&["add", &journal, "Ana opened the safe"]).unwrap();
    office.run(&["sign", &secret, &journal, "first"]).unwrap();
    let checked = office.run(&["check", &public, &journal]).unwrap();
    assert_eq!(checked, "another: 2 lines, the first one is signed");
}

#[test]
fn breaking_another_key_does_not_check_the_journal() {
    let office = Office::new("another-key");
    office.write_keys("other-");
    let checked = office.run(&["check", &office.at("other-public"), &office.at("journal")]);
    assert_eq!(checked, Err("journal: line 3: the journal was not signed by this key".to_owned()));
}

#[test]
fn breaking_an_event_of_two_lines_is_refused() {
    let office = Office::new("two-lines");
    let before = office.lines();
    // Each of these begins a new line in one program or another.
    for end in ["\n", "\r", "\r\n", "\u{b}", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}"] {
        let refused = Err("an event is one line".to_owned());
        assert_eq!(office.add(&format!("one{end}two")), refused, "{end:?}");
    }
    assert_eq!(office.lines(), before);
}

#[test]
fn breaking_a_second_writer_is_stopped() {
    let office = Office::new("two-writers");
    let first = Journal::open(Path::new(&office.at("journal")), PATIENCE).unwrap();
    let second = Journal::open(Path::new(&office.at("journal")), Duration::ZERO).unwrap_err();
    assert!(second.ends_with("journal: another program writes in this journal"), "{second}");
    drop(first);
    assert_eq!(office.add("more").unwrap(), "journal: line 5");
}

/// Somebody who may write in the folder makes them links: we would begin a journal where they want a file.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_journal_or_of_its_lock_makes_no_file() {
    let office = Office::new("link");
    let elsewhere = office.at("elsewhere");
    for name in ["new.lock", "new"] {
        std::os::unix::fs::symlink(&elsewhere, office.at(name)).unwrap();
        let refused = Err(format!("{name}: a link is in the place of this file"));
        assert_eq!(office.run(&["add", &office.at("new"), "hello"]), refused);
        assert!(!Path::new(&elsewhere).exists());
        fs::remove_file(office.at(name)).unwrap();
    }
    assert_eq!(office.run(&["add", &office.at("new"), "hello"]).unwrap(), "new: line 1");
}

#[test]
fn breaking_a_file_that_is_no_journal_is_left_as_it_is() {
    let office = Office::new("no-journal");
    for text in ["a password", "one\ntwo\n", "0123456789abcdef", "signed journal v2\n"] {
        fs::write(office.at("notes"), text).unwrap();
        let refused = Err("notes: this is not a journal".to_owned());
        assert_eq!(office.run(&["add", &office.at("notes"), "hello"]), refused);
        assert_eq!(fs::read_to_string(office.at("notes")).unwrap(), text);
    }
    // A gigabyte without a line end: it is refused at its first bytes.
    fs::File::create(office.at("notes")).unwrap().set_len(1 << 30).unwrap();
    let start = std::time::Instant::now();
    let refused = Err("notes: this is not a journal".to_owned());
    assert_eq!(office.run(&["check", &office.at("public"), &office.at("notes")]), refused);
    assert!(start.elapsed() < Duration::from_millis(100), "{:?}", start.elapsed());
    let absent = office.run(&["sign", &office.at("secret"), &office.at("absent"), "first"]);
    let absent = absent.unwrap_err();
    assert!(absent.starts_with("absent: "), "{absent}");
    assert!(!Path::new(&office.at("absent")).exists());
}

/// Someone who owns the machine cuts the last lines: every line that is left is good. The digest that you kept is not there any more.
#[test]
fn breaking_a_journal_whose_end_was_cut_no_longer_has_the_digest_that_was_kept() {
    let office = Office::new("end-cut");
    let signed = office.sign().unwrap();
    let digest = signed.rsplit_once(' ').unwrap().1;
    let check =
        |digest: &str| office.run(&["check", &office.at("public"), &office.at("journal"), digest]);
    assert_eq!(check(digest).unwrap(), "journal: 5 lines, the first 4 are signed");
    office.add("one more").unwrap();
    assert_eq!(check(digest).unwrap(), "journal: 6 lines, the first 4 are signed");

    office.write(&office.lines()[..3]);
    assert_eq!(office.check().unwrap(), "journal: 3 lines, the first 2 are signed");
    let gone = "journal: the line of the digest that you kept is gone";
    assert_eq!(check(digest), Err(gone.to_owned()));
    assert_eq!(check("12"), Err("a digest has 64 hexadecimal digits".to_owned()));
}

/// The very first line was cut by a crash: the journal begins again, where it used to be refused for ever.
#[test]
fn neutral_a_journal_cut_in_its_first_line_begins_again() {
    let office = Office::new("first-line");
    let journal = office.at("new");
    for length in [0, 1, FIRST_LINE.len() - 1, FIRST_LINE.len(), FIRST_LINE.len() + 40] {
        let half = format!("{FIRST_LINE}{}", "0".repeat(64));
        fs::write(&journal, &half[..length]).unwrap();
        assert_eq!(office.run(&["add", &journal, "hello"]).unwrap(), "new: line 1");
        assert_eq!(fs::read_to_string(&journal).unwrap().lines().count(), 2, "{length}");
    }
}

/// Forty clerks at once: each one waits for its turn, and no line is lost.
#[test]
fn derived_writers_at_once_wait_for_one_another() {
    // Ten seconds are enough for a user, and not for forty clerks on a computer whose disk is busy.
    const LONG_PATIENCE: Duration = Duration::from_secs(600);
    let office = Office::new("at-once");
    std::thread::scope(|scope| {
        for clerk in 0..40 {
            let office = &office;
            scope.spawn(move || {
                let journal = Journal::open(Path::new(&office.at("journal")), LONG_PATIENCE);
                journal.unwrap().add(&format!("clerk {clerk}")).unwrap()
            });
        }
    });
    assert_eq!(office.check().unwrap(), "journal: 44 lines, the first 2 are signed");
    let lines = office.lines().join("\n");
    assert!((0..40).all(|clerk| lines.contains(&format!(" event clerk {clerk}"))));
}

/// Half a line, that a crash left: `check` tells it, and the next line takes its place.
#[test]
fn neutral_half_a_line_does_not_stop_the_journal() {
    let office = Office::new("half");
    let good = fs::read(office.at("journal")).unwrap();
    office.add("the last one").unwrap();
    let longer = fs::read(office.at("journal")).unwrap();
    for length in [good.len() + 1, longer.len() - 1] {
        fs::write(office.at("journal"), &longer[..length]).unwrap();
        assert_eq!(office.check(), Err("journal: line 5: it was cut".to_owned()));
        assert_eq!(office.add("the last one").unwrap(), "journal: line 5");
        assert!(fs::read(office.at("journal")).unwrap() == longer);
    }
    // Nothing of the half stays behind a line that is shorter.
    fs::write(office.at("journal"), &longer[..longer.len() - 1]).unwrap();
    office.add("x").unwrap();
    assert_eq!(office.check().unwrap(), "journal: 5 lines, the first 2 are signed");
}

/// "No space left on device", said a server that writes in ten files, and not in which.
#[cfg(unix)]
#[test]
fn breaking_a_line_that_the_disk_refuses_names_the_journal() {
    use std::process::Command;
    const JOURNAL: &str = "COOKBOOK_JOURNAL_FULL";
    let test = "tests::breaking_a_line_that_the_disk_refuses_names_the_journal";
    if let Some(journal) = std::env::var_os(JOURNAL) {
        // This same test, started again below, where the system refuses a file of more than 20 KB.
        let journal = Path::new(&journal);
        let refused = Journal::open(journal, PATIENCE).unwrap().add(&"x".repeat(60_000));
        let refused = refused.unwrap_err();
        assert!(refused.starts_with(&format!("{}: ", journal.display())), "{refused}");
        let secret = journal.with_file_name("secret");
        let secret_key = read_secret_key(&secret, structure_of_keys().unwrap()).unwrap();
        let refused =
            Journal::open(journal, PATIENCE).unwrap().sign(&secret_key, Before::First).unwrap_err();
        assert!(refused.starts_with(&format!("{}: ", journal.display())), "{refused}");
        return;
    }
    let office = Office::new("refused");
    let limited = "ulimit -f 20; trap '' XFSZ; exec \"$0\" --exact \"$1\"";
    let mut again = Command::new("sh");
    again.args(["-c", limited]).arg(std::env::current_exe().unwrap()).arg(test);
    let output = again.env(JOURNAL, office.at("journal")).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && said.contains("1 passed"), "{said}");
    // The half that was written goes away with the next line.
    assert_eq!(office.add("one more").unwrap(), "journal: line 5");
    assert_eq!(office.check().unwrap(), "journal: 5 lines, the first 2 are signed");
}

/// The disk is full in the middle of a line: the program is told no. Then there is room again, and the server, that keeps its journal open, goes on.
#[test]
fn neutral_a_disk_that_was_full_for_a_while_loses_no_line() {
    let office = Office::new("full");
    let path = PathBuf::from(office.at("journal"));
    let mut journal = Journal::open(&path, Duration::ZERO).unwrap();
    journal.add("before").unwrap();
    let half = "half a line, that is longer than the next one ".repeat(20);
    let mut other_hand = fs::OpenOptions::new().append(true).open(&path).unwrap();
    std::io::Write::write_all(&mut other_hand, half.as_bytes()).unwrap();
    assert_eq!(journal.add("after").unwrap(), 6);
    assert_eq!(office.check().unwrap(), "journal: 6 lines, the first 2 are signed");
}

/// Signed on the first day, before anything happened: nobody can say later that it began earlier.
#[test]
fn passing_the_digest_of_an_empty_journal_is_good_for_ever() {
    let office = Office::new("empty");
    fs::remove_file(office.at("journal")).unwrap();
    fs::remove_file(office.at("kept")).unwrap();
    drop(Journal::open(Path::new(&office.at("journal")), Duration::ZERO).unwrap());
    office.sign().unwrap();
    office.add("Ana opened the safe").unwrap();
    let kept = Sha256::digest(FIRST_LINE.as_bytes());
    let public_key = fs::read(office.at("public")).unwrap();
    let proof = Proof::Digest(kept);
    let head = journal::check(Path::new(&office.at("journal")), &public_key, proof);
    assert_eq!(head.unwrap().lines, 2);
}

#[test]
fn inverse_what_was_added_is_read_back() {
    let office = Office::new("inverse");
    for text in ["", " spaces ", "signature of the visitor", "été"] {
        office.add(text).unwrap();
        let last = office.lines().pop().unwrap();
        assert_eq!(&last[DIGEST_CHARACTERS..], format!(" event {text}"));
    }
    assert_eq!(office.check().unwrap(), "journal: 8 lines, the first 2 are signed");
}

/// The format, computed here from its description alone.
#[test]
fn derived_a_digest_covers_all_the_lines_before() {
    let office = Office::new("derived");
    let lines = office.lines();
    let start = Sha256::digest(b"signed journal v1\n");
    let first = Sha256::digest(&[&start[..], b" event Ana opened the safe"].concat());
    let second = Sha256::digest(&[&first[..], b" event Ben took 200 euros"].concat());
    assert_eq!(lines[0], format!("{} event Ana opened the safe", hex::encode(&first)));
    assert_eq!(lines[1], format!("{} event Ben took 200 euros", hex::encode(&second)));
    assert_eq!(lines[2].len(), "64 signature ".len() - 2 + DIGEST_CHARACTERS + 2 * 5_777);
}

/// The journal comes from a machine that nobody trusts. A line without an end was read whole in memory, and 1.5 GB of it stopped the one who checks.
#[test]
fn breaking_a_line_without_an_end_does_not_fill_the_memory() {
    let office = Office::new("without-an-end");
    let journal = fs::OpenOptions::new().write(true).open(office.at("journal")).unwrap();
    let whole_bytes = journal.metadata().unwrap().len();
    let too_long = "journal: line 5: it has more than 65536 bytes, and `add` writes none so long";
    for bytes in [70_000, 2_000_000_000] {
        journal.set_len(whole_bytes + bytes).unwrap(); // zeros, that take no room on most disks
        assert_eq!(office.check(), Err(too_long.to_owned()));
        assert_eq!(office.add("more"), Err(too_long.to_owned()));
        assert_eq!(journal.metadata().unwrap().len(), whole_bytes + bytes);
    }
    // Half a line, as a cut leaves it, still goes away by itself.
    journal.set_len(whole_bytes + 1_000).unwrap();
    assert_eq!(office.check(), Err("journal: line 5: it was cut".to_owned()));
    assert_eq!(office.add("more").unwrap(), "journal: line 5");

    // What is written is read again, up to the last byte that has a place.
    let longest = "a".repeat(65_536 - DIGEST_CHARACTERS - " event \n".len());
    assert_eq!(office.add(&longest).unwrap(), "journal: line 6");
    let refused = "an event is too long: put it in a file, and the SHA-256 of this file here";
    assert_eq!(office.add(&(longest + "a")), Err(refused.to_owned()));
    assert_eq!(office.check().unwrap(), "journal: 6 lines, the first 2 are signed");
}

/// Another thread starts programs, and each has a copy of our lock for an instant: who asks once, without waiting, was refused the journal that we had just
/// closed.
#[cfg(unix)]
#[test]
fn neutral_a_journal_that_was_let_go_is_free_while_programs_start() {
    let folder =
        std::env::temp_dir().join(format!("signed-journal-{}-starting", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("journal");
    let refusals: Vec<String> = starting::while_programs_start(|| {
        (0..2_000).filter_map(|_| Journal::open(&path, Duration::ZERO).err()).collect()
    });
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
}
