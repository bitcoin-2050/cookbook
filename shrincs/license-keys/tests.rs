use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use key_folder::SECRET_KEY;
use license::{FIRST_LINE, LAST_LINE, LINE_CHARACTERS};

use super::*;

const TEXT: &str = "Ana Silva, 5 seats, until 2027-12-31";
const CHANGED: &str = "this license is not one of ours, or it was changed";

/// A shop, removed at the end.
struct Shop(PathBuf);

impl Shop {
    fn new(name: &str) -> Shop {
        let name = format!("license-keys-{}-{name}", std::process::id());
        let shop = Shop(std::env::temp_dir().join(name));
        run(&["new-shop".into(), shop.0.clone().into()], || Ok(shop.counts())).unwrap();
        shop
    }

    fn counts(&self) -> PathBuf {
        self.0.with_extension("counts")
    }

    fn issue(&self, text: &str) -> Result<String, String> {
        let words = ["issue".into(), self.0.clone().into(), text.into()];
        let issued = run(&words, || Ok(self.counts()));
        issued.map_err(|error| error.to_string())
    }

    fn check(&self, pasted: &str) -> Result<String, &'static str> {
        check(&fs::read(self.0.join("key.public")).unwrap(), pasted)
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(self.counts());
    }
}

#[test]
fn passing_a_license_gives_its_text() {
    let shop = Shop::new("passing");
    for text in [TEXT, "Zoé Müller, à vie", "x"] {
        assert_eq!(shop.check(&shop.issue(text).unwrap()), Ok(text.to_owned()));
    }
}

#[test]
fn breaking_a_license_that_was_changed_is_refused() {
    let shop = Shop::new("changed");
    let license = shop.issue(TEXT).unwrap();
    assert_eq!(shop.check(&license.replace("5 seats", "50 seats")), Err(CHANGED));
    assert_eq!(shop.check(&license.replace("Ana", "Ann")), Err(CHANGED));
    assert_eq!(shop.check(&license.replacen('7', "8", 9)), Err(CHANGED));

    let cut = &license[..license.len() - 40];
    assert_eq!(shop.check(cut), Err("the end of the license is missing"));
    let one_digit_less = license.replace(&format!("\n{LAST_LINE}"), LAST_LINE);
    let place = one_digit_less.find(LAST_LINE).unwrap();
    let one_digit_less = [&one_digit_less[..place - 1], LAST_LINE].concat();
    assert_eq!(shop.check(&one_digit_less), Err("the license is damaged"));
    assert_eq!(shop.check(TEXT), Err("this is not a license"));
    assert_eq!(shop.check(&[FIRST_LINE, LAST_LINE].concat()), Err("the license is empty"));
}

#[test]
fn breaking_the_license_of_another_shop_is_refused() {
    let (ours, theirs) = (Shop::new("ours"), Shop::new("theirs"));
    assert_eq!(ours.check(&theirs.issue(TEXT).unwrap()), Err(CHANGED));
}

/// The key says how many licenses it can make. One bit changed there, and 1,024 are 67 million, that no computer checks before minutes: the
/// shop had no answer at all.
#[test]
fn breaking_a_key_damaged_in_its_size_is_refused_at_once() {
    const PLACE_OF_THE_DEPTH: usize = 65;
    let shop = Shop::new("size");
    let path = shop.0.join(SECRET_KEY);
    let mut key = fs::read(&path).unwrap();
    assert_eq!(key[PLACE_OF_THE_DEPTH], TREE_DEPTH);
    key[PLACE_OF_THE_DEPTH] ^= 0b1_0000;
    fs::write(&path, key).unwrap();

    let (answered, answer) = mpsc::channel();
    let (folder, counts) = (shop.0.clone(), shop.counts());
    thread::spawn(move || {
        let issued = run(&["issue".into(), folder.into(), TEXT.into()], || Ok(counts.clone()));
        answered.send(issued.map_err(|error| error.to_string()))
    });
    // It takes a millisecond. The defect takes ten minutes.
    let issued = answer.recv_timeout(Duration::from_secs(60)).expect("no answer in a minute");
    let damaged = "this key is damaged, or was made for another program";
    assert_eq!(issued, Err(format!("{}: {damaged}", path.display())));
}

#[test]
fn breaking_a_text_that_would_not_survive_a_mail_is_not_signed() {
    let shop = Shop::new("text");
    let one_line = Err("the text of a license is one line, without spaces around it".to_owned());
    for text in ["", " Ana", "Ana ", "> Ana", "Ana\nBen", "Ana\u{7}"] {
        assert_eq!(shop.issue(text), one_line, "{text:?}");
    }
    let spaces = Err("a mail shows two spaces as one: put a single one in the text".to_owned());
    assert_eq!(shop.issue("Ana  Silva"), spaces);
    let changed = "a mail would change this text: put ordinary spaces, and no >";
    for text in ["Ana\u{a0}Silva", "Ana\u{202f}!", "Ana\u{200b}Silva", "Ana > Ben", "5>4"] {
        assert_eq!(shop.issue(text), Err(changed.to_owned()), "{text:?}");
    }
    // It would end the license in its middle, and use up a short signature for nothing.
    let dashes = Err("the text of a license cannot have five dashes in a row".to_owned());
    assert_eq!(shop.issue(&format!("Ana {LAST_LINE} x")), dashes);
    let too_long = "the text of a license has 72 characters at most".to_owned();
    assert_eq!(shop.issue(&"é".repeat(73)), Err(too_long));
    assert_eq!(shop.check(&shop.issue(&"é".repeat(72)).unwrap()), Ok("é".repeat(72)));
}

/// Quoted in a mail, with the line ends of Windows, and words around.
#[test]
fn neutral_what_a_mail_adds_changes_nothing() {
    let shop = Shop::new("neutral");
    let license = shop.issue(TEXT).unwrap();
    let quoted: String = license.lines().map(|line| format!("> {line}  \r\n\r\n")).collect();
    let mail = format!("Hello,\r\nhere is your license:\r\n{quoted}Best regards\r\n");
    assert_eq!(shop.check(&mail), Ok(TEXT.to_owned()));
    assert_eq!(shop.check(&license.to_uppercase()), Err(CHANGED));
}

/// Pasted in a field of one line, where a line end becomes a space, or nothing. Or copied from a mail in HTML, whose spaces are of another kind.
#[test]
fn neutral_a_license_on_one_line_or_with_other_spaces_is_good() {
    let shop = Shop::new("one-line");
    // The end of these texts looks like the first digits of a signature.
    for text in [TEXT, "Ana Silva, until 2027", "cafe", "Ana 5 a", &"face ".repeat(14)[..69]] {
        let license = shop.issue(text).unwrap();
        for pasted in [
            license.replace('\n', " "),
            license.replace('\n', ""),
            license.replace('\n', " > "),
            license.replace('\n', ">"),
            license.replace(' ', "\u{a0}"),
            license.replace(' ', "\u{a0} ").replace('\n', "\u{202f}"),
            license.replace('\n', "\u{200b}\r\n"),
            format!("\u{feff}{license}"),
        ] {
            assert_eq!(shop.check(&pasted), Ok(text.to_owned()), "{:?}", &pasted[..60]);
        }
    }
}

/// The text ends at another place than the one that was signed: "until 2027" is not "until 20", with "27" among the digits.
#[test]
fn breaking_a_text_cut_in_another_place_is_refused() {
    let shop = Shop::new("cut-text");
    let license = shop.issue("Ana, until 2027").unwrap();
    for changed in ["Ana, until 20 27", "Ana, until 202 7", "Ana, until 20\n27", "Ana,until 2027"] {
        let changed = license.replace("Ana, until 2027", changed);
        assert_eq!(shop.check(&changed), Err(CHANGED), "{:?}", &changed[..50]);
    }
}

#[test]
fn inverse_the_public_key_makes_no_license() {
    let shop = Shop::new("inverse");
    fs::copy(shop.0.join("key.public"), shop.0.join("key.secret")).unwrap();
    let error = shop.issue(TEXT).unwrap_err();
    assert!(error.starts_with(&format!("{}: ", shop.0.join("key.secret").display())), "{error}");
}

/// 693 bytes for each of the 1,024 licenses: twenty lines to paste.
#[test]
fn derived_every_license_has_the_same_size() {
    let shop = Shop::new("derived");
    for _ in 0..3 {
        let license = shop.issue(TEXT).unwrap();
        let digits: String = license.lines().skip(2).filter(|line| *line != LAST_LINE).collect();
        assert_eq!(digits.len(), 2 * 693);
        assert_eq!(license.lines().count(), 23);
        assert!(license.lines().all(|line| line.len() <= LINE_CHARACTERS));
    }
}

/// The state lost, licenses are longer, and still good.
#[test]
fn derived_a_shop_without_its_state_goes_on() {
    let shop = Shop::new("no-state");
    fs::remove_file(shop.0.join("state")).unwrap();
    let license = shop.issue(TEXT).unwrap();
    assert!(license.len() > 2 * 5_777);
    assert_eq!(shop.check(&license), Ok(TEXT.to_owned()));
}

/// Asking how to call it, or checking what somebody signed, made a folder for the counts of this account on Windows.
#[test]
fn neutral_only_a_key_that_signs_asks_where_its_counts_are() {
    let shop = Shop::new("nobody-counts");
    let license = shop.0.join("license.txt");
    fs::write(&license, shop.issue(TEXT).unwrap()).unwrap();
    let nobody_counts = || Err("nothing is counted here".to_owned());
    let public = shop.0.join("key.public").into_os_string();
    let checked = run(&["check".into(), public, license.into()], nobody_counts);
    assert_eq!(checked.unwrap(), TEXT);
    assert_eq!(run(&["--help".into()], nobody_counts).unwrap_err().to_string(), USAGE);
}
