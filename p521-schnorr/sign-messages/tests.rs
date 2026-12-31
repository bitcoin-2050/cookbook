use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

/// What the page shows to whoever takes the files alone.
#[test]
fn passing_a_program_signs_a_file_and_verifies_it() {
    let desk = Desk::new("page");
    let play = || -> Result<(), Box<dyn Error>> {
        let (secret, public) = (&desk.at("key"), &desk.at("key.pub"));
        let (report, report_sig) = (&desk.at("film"), &desk.at("film.sig"));
        // On the side that signs.
        let key = read_secret_key(secret)?;
        write_signature(report_sig, &sign(&key, &file_to_sign(report)?)?)?;
        // On the side that verifies. An error says why.
        let key = read_public_key(public)?;
        check(&key, &file_to_sign(report)?, report_sig)?;
        Ok(())
    };
    play().unwrap();

    let page = include_str!("../README.md");
    let shown = page.split_once("```rust,ignore\n// On the side that signs.").unwrap().1;
    let shown = shown.split_once("```").unwrap().0;
    let played = include_str!("tests.rs");
    assert!(shown.lines().all(|line| played.contains(line.trim())), "{shown}");
}

const NOT_THIS: &str = "sig: this is not a signature of this message by this key. Spaces do not count, and every other character does: is the text as it was signed, with its quotes and dashes?";

/// A folder with a key and a file, removed at the end.
struct Desk(PathBuf);

impl Desk {
    fn new(name: &str) -> Self {
        let name = format!("sign-messages-{}-{name}", std::process::id());
        let desk = Self(std::env::temp_dir().join(name));
        fs::create_dir_all(&desk.0).unwrap();
        desk.run(&["keygen", "key", "key.pub"]).unwrap();
        fs::write(desk.at("film"), "twenty gigabytes").unwrap();
        desk
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Runs a command. Its words are files of this folder, but for the first one and for the text after `sign` or `verify`.
    fn run(&self, words: &[&str]) -> Result<String, String> {
        let is_text =
            |place: usize| place == 0 || place == 2 && ["sign", "verify"].contains(&words[0]);
        let place_of = |(place, word): (usize, &&str)| {
            if is_text(place) { OsString::from(word) } else { self.at(word).into_os_string() }
        };
        let arguments: Vec<OsString> = words.iter().enumerate().map(place_of).collect();
        let folder = format!("{}{}", self.0.display(), std::path::MAIN_SEPARATOR);
        let alone = |text: String| text.replace(&folder, "");
        run(&arguments).map(alone).map_err(|error| alone(error.to_string()))
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_a_text_and_a_file_are_verified_with_the_public_key() {
    let desk = Desk::new("passing");
    assert_eq!(desk.run(&["sign", "key", "hello", "sig"]).unwrap(), "sig: signed");
    assert_eq!(desk.run(&["verify", "key.pub", "hello", "sig"]).unwrap(), "a good signature");
    desk.run(&["sign-file", "key", "film", "film.sig"]).unwrap();
    let verified = desk.run(&["verify-file", "key.pub", "film", "film.sig"]);
    assert_eq!(verified.unwrap(), "a good signature");
}

#[test]
fn breaking_another_text_another_key_or_a_changed_signature_is_refused() {
    let desk = Desk::new("breaking");
    desk.run(&["keygen", "other", "other.pub"]).unwrap();
    desk.run(&["sign", "key", "hello", "sig"]).unwrap();
    assert_eq!(desk.run(&["verify", "key.pub", "goodbye", "sig"]), Err(NOT_THIS.to_owned()));
    assert_eq!(desk.run(&["verify", "other.pub", "hello", "sig"]), Err(NOT_THIS.to_owned()));
    let mut line = fs::read(desk.at("sig")).unwrap();
    line[200] = if line[200] == b'7' { b'8' } else { b'7' };
    fs::write(desk.at("sig"), line).unwrap();
    assert_eq!(desk.run(&["verify", "key.pub", "hello", "sig"]), Err(NOT_THIS.to_owned()));
    fs::write(desk.at("sig"), "not hexadecimal").unwrap();
    let refused = "sig: this is no signature: a line of 262 digits".to_owned();
    assert_eq!(desk.run(&["verify", "key.pub", "hello", "sig"]), Err(refused));
    let no_key = "film: this is no secret key: the word `secret`, then 132 digits".to_owned();
    assert_eq!(desk.run(&["sign", "film", "hello", "new"]), Err(no_key));
    let no_key = "film: this is no key: a line of 132 digits".to_owned();
    assert_eq!(desk.run(&["verify", "film", "hello", "sig"]), Err(no_key));
}

/// Both keys have as many digits. One public key in two would do as a secret one: it signed without a word, and anybody could sign the same.
#[test]
fn breaking_one_key_in_the_place_of_the_other_is_told() {
    let desk = Desk::new("exchanged");
    desk.run(&["sign", "key", "hello", "sig"]).unwrap();
    for pair in 0..12 {
        let (secret, public) = (format!("{pair}.secret"), format!("{pair}.public"));
        desk.run(&["keygen", &secret, &public]).unwrap();
        for verb in ["sign", "sign-file"] {
            let refused = format!("{public}: this is a public key: only the secret one signs");
            assert_eq!(desk.run(&[verb, &public, "film", "new"]), Err(refused));
        }
        let refused = format!(
            "{secret}: this is a secret key: keep it for yourself, and give the public one"
        );
        assert_eq!(desk.run(&["verify", &secret, "hello", "sig"]), Err(refused));
    }
    assert!(!desk.at("new").exists());
}

/// A mail program cuts a line of 262 digits in five, and that of a public key in three.
#[test]
fn neutral_digits_that_a_mail_cut_are_read_as_one_line() {
    let desk = Desk::new("mail");
    desk.run(&["sign", "key", "hello", "sig"]).unwrap();
    for name in ["sig", "key.pub"] {
        let line = fs::read_to_string(desk.at(name)).unwrap();
        for (cut, end) in [("one", "\n"), ("two", "\r\n"), ("three", " \u{a0}\n  ")] {
            let pieces = line.as_bytes().chunks(60).map(|piece| str::from_utf8(piece).unwrap());
            fs::write(desk.at(&format!("{name}.{cut}")), pieces.collect::<Vec<_>>().join(end))
                .unwrap();
        }
    }
    for cut in ["one", "two", "three"] {
        let verified =
            desk.run(&["verify", &format!("key.pub.{cut}"), "hello", &format!("sig.{cut}")]);
        assert_eq!(verified, Ok("a good signature".to_owned()), "{cut}");
    }
    // Digits are missing: that is another matter.
    fs::write(desk.at("sig.one"), &fs::read(desk.at("sig.one")).unwrap()[..200]).unwrap();
    let refused = desk.run(&["verify", "key.pub", "hello", "sig.one"]).unwrap_err();
    assert!(refused.starts_with("sig.one: "), "{refused}");
}

/// The mail of an invoice, as it comes out of the program of the customer. Refused, it would look like the fraud that it is there to prevent.
#[test]
fn neutral_a_text_that_a_mail_cut_in_other_lines_is_the_same() {
    let desk = Desk::new("other-lines");
    let text = "Our account is FR76 3000 4000 0312, at \"Bank of the Port\"";
    desk.run(&["sign", "key", text, "sig"]).unwrap();
    for changed in [
        text.replacen(" is ", " is\r\n", 1),
        text.replace(' ', "  "),
        text.replace(' ', "\u{a0}"),
        format!("\n{text} \n"),
    ] {
        let verified = desk.run(&["verify", "key.pub", &changed, "sig"]);
        assert_eq!(verified, Ok("a good signature".to_owned()), "{changed:?}");
    }
    // Between two digits, a space is one word more: this is another account.
    for changed in [text.replacen("3000 4000", "30004000", 1), text.replace('"', "\u{201d}")] {
        let verified = desk.run(&["verify", "key.pub", &changed, "sig"]);
        assert_eq!(verified, Err(NOT_THIS.to_owned()), "{changed:?}");
    }
}

/// The other party writes the contract: it shows 100 euros, and says 5.
#[test]
fn breaking_a_text_that_does_not_read_as_it_shows_is_not_signed() {
    let desk = Desk::new("hidden");
    for (text, shown) in [
        ("pay 5 \u{20ac}\u{202e}001", "pay 5 \u{20ac}<U+202E>001"),
        ("pay \u{2067}100\u{2069} euros", "pay <U+2067>100<U+2069> euros"),
        ("pay 1\u{200b}00", "pay 1<U+200B>00"),
        // What a Persian word needs shows nothing between two digits, nor after another one of its kind.
        ("pay 1\u{200d}00", "pay 1<U+200D>00"),
        ("\u{645}\u{200c}\u{200c}\u{647}", "\u{645}\u{200c}<U+200C>\u{647}"),
        ("\u{6f1}\u{200c}\u{6f0}", "\u{6f1}<U+200C>\u{6f0}"),
        ("5\u{fe0f}00", "5<U+FE0F>00"),
        ("\u{feff}hello", "<U+FEFF>hello"),
        ("yes\u{e0020}\u{e006e}", "yes<U+E0020><U+E006E>"),
        ("a\u{3164}b\u{2800}c\u{ad}d", "a<U+3164>b<U+2800>c<U+00AD>d"),
    ] {
        let refusal = desk.run(&["sign", "key", text, "sig"]).unwrap_err();
        let expected = format!(
            "this text has characters that nobody sees, or that turn the others around: {shown}. Write it again without them"
        );
        assert_eq!(refusal, expected);
        assert!(!desk.at("sig").exists());
    }
}

/// Words and pictures that are written with these characters, and are seen.
#[test]
fn neutral_the_texts_of_all_languages_are_signed() {
    let desk = Desk::new("languages");
    let texts = [
        "pay 9,000 \u{20ac} \u{2014} \u{ab} d\u{e9}j\u{e0} vu \u{bb}, e\u{301}t\u{e9}",
        "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645} \u{6f1}\u{6f0}\u{6f0}",
        "\u{915}\u{94d}\u{200d}\u{937}",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} 100",
        "\u{845b}\u{e0100}\u{57ce}",
        "\u{2764}\u{fe0f}\u{200d}\u{1f525} \u{1f469}\u{1f3fd}\u{200d}\u{1f33e}",
    ];
    for (number, text) in texts.iter().enumerate() {
        let signature = format!("sig-{number}");
        desk.run(&["sign", "key", text, &signature]).unwrap();
        let verified = desk.run(&["verify", "key.pub", text, &signature]);
        assert_eq!(verified.as_deref(), Ok("a good signature"), "{text}");
    }
}

/// Another program signed it: the signature is good, and whoever reads the text on this screen does not read what it covers.
#[test]
fn inverse_a_signed_text_that_is_not_what_it_shows_is_told_as_it_is() {
    let desk = Desk::new("shown");
    let text = "pay 5 \u{20ac}\u{202e}001";
    let key = read_secret_key(&desk.at("key")).unwrap();
    write_signature(&desk.at("sig"), &sign(&key, &text_to_sign(text)).unwrap()).unwrap();
    let verified = desk.run(&["verify", "key.pub", text, "sig"]).unwrap();
    let expected =
        "a good signature, of a text that is not what it shows: pay 5 \u{20ac}<U+202E>001";
    assert_eq!(verified, expected);
}

/// An order for a pharmacy: the 1 at the start of the second line went to the end of the first one, and the signature was still good.
#[test]
fn breaking_a_list_is_not_signed_as_a_text() {
    let desk = Desk::new("list");
    let refused = "this text has several lines, columns, or two spaces side by side, and its signature would not say where they are: write one line with one space between two words, or put it in a file, and sign the file, or its SHA-256";
    let lists = [
        "oxycodone 5 mg\n1 paracetamol 1 g",
        "a\r\nb",
        "a\rb",
        "one\u{85}two",
        // The ends of a line and of a paragraph, for Unicode.
        "oxycodone 5 mg\u{2028}1 paracetamol 1 g",
        "one\u{2029}two",
        // Columns, with tabs or with spaces: `5` and `1` are the dose and the count, and the empty column between them was lost.
        "lamp\t3",
        "morphine   5      1",
        "morphine 5  1",
        "morphine 5 \u{a0}1",
    ];
    for list in lists {
        assert_eq!(desk.run(&["sign", "key", list, "sig"]), Err(refused.to_owned()), "{list:?}");
    }
    assert!(!desk.at("sig").exists());
    // The end of a line behind a text says nothing.
    desk.run(&["sign", "key", "one line\n", "sig"]).unwrap();
    desk.run(&["verify", "key.pub", "one line", "sig"]).unwrap();
    // Nor does the space that a French text puts in a number.
    desk.run(&["sign", "key", "12\u{202f}000\u{a0}euros", "price"]).unwrap();
    desk.run(&["verify", "key.pub", "12 000 euros", "price"]).unwrap();
    let nothing = desk.run(&["sign", "key", " \n", "nothing"]);
    assert_eq!(nothing, Err("there is no word in this text".to_owned()));
}

/// The end of the answer accused the text, which had nothing to do with it.
#[test]
fn breaking_a_signature_that_is_not_whole_does_not_accuse_the_text() {
    let desk = Desk::new("not-whole");
    desk.run(&["sign", "key", "hello", "sig"]).unwrap();
    let line = fs::read(desk.at("sig")).unwrap();
    for (length, bytes) in [(0, 0), (260, 130)] {
        fs::write(desk.at("cut"), &line[..length]).unwrap();
        let refused = format!("cut: a signature has 131 bytes, not {bytes}");
        assert_eq!(desk.run(&["verify", "key.pub", "hello", "cut"]), Err(refused));
    }
}

/// Both come from somebody else: a film of ten gigabytes in their place filled the memory.
#[test]
fn breaking_a_long_file_in_the_place_of_a_signature_or_of_a_key_is_not_read_whole() {
    let desk = Desk::new("long");
    desk.run(&["sign", "key", "hello", "sig"]).unwrap();
    fs::write(desk.at("long"), "0".repeat(100_000)).unwrap();
    let verify = |key, signature| desk.run(&["verify", key, "hello", signature]);
    let refused = "long: this is no signature: a line of 262 digits";
    assert_eq!(verify("key.pub", "long"), Err(refused.to_owned()));
    let refused = "long: this is no key: a line of 132 digits";
    assert_eq!(verify("long", "sig"), Err(refused.to_owned()));
}

/// A file of the right length that nothing was ever written in: it is a point of the curve too, and no signature would ever be good.
#[test]
fn breaking_a_public_key_that_was_never_written_is_told() {
    let desk = Desk::new("zeros");
    desk.run(&["sign", "key", "hello", "sig"]).unwrap();
    fs::write(desk.at("key.pub"), "0".repeat(132)).unwrap();
    let refused = "key.pub: these are zeros: this key was never written".to_owned();
    assert_eq!(desk.run(&["verify", "key.pub", "hello", "sig"]), Err(refused));
}

/// Somebody signs the SHA-256 of a file as a text, or shows the signature of a file as that of a text.
#[test]
fn breaking_the_signature_of_a_file_is_not_that_of_a_text() {
    let desk = Desk::new("purpose");
    desk.run(&["sign-file", "key", "film", "sig"]).unwrap();
    let (key, bytes) =
        (read_public_key(&desk.at("key.pub")).unwrap(), file_to_sign(&desk.at("film")).unwrap());
    check(&key, &bytes, &desk.at("sig")).unwrap();
    let as_a_text = text_to_sign(&String::from_utf8_lossy(&bytes));
    let refusal = check(&key, &as_a_text, &desk.at("sig")).unwrap_err();
    let expected = "this is not a signature of this message by this key";
    assert!(refusal.ends_with(expected), "{refusal}");
    assert!(!bytes.starts_with(&text_to_sign("")));
}

#[test]
fn neutral_nothing_is_written_over_a_file_that_is_there() {
    let desk = Desk::new("neutral");
    let there = |name: &str| {
        Err(format!("{name}: there is a file of this name already: take another name"))
    };
    let before = fs::read(desk.at("key")).unwrap();
    assert_eq!(desk.run(&["keygen", "key", "key.pub"]), there("key"));
    assert_eq!(desk.run(&["keygen", "new", "key.pub"]), there("key.pub"));
    assert_eq!(desk.run(&["sign", "key", "hello", "film"]), there("film"));
    assert_eq!(fs::read(desk.at("key")).unwrap(), before);
    assert!(!desk.at("new").exists());
}

/// One name for both, or two names that a disk takes for one, `Ana.key` and `ana.key`: the public key took the place of the secret one.
#[test]
fn breaking_a_key_is_never_lost_under_its_public_key() {
    let desk = Desk::new("same-name");
    desk.run(&["keygen", "same", "same"]).unwrap_err();
    assert!(!desk.at("same").exists());
    let made = desk.run(&["keygen", "Ana.key", "ana.key"]);
    assert_eq!(desk.at("Ana.key").exists(), made.is_ok());
    if made.is_ok() {
        assert_ne!(fs::read(desk.at("Ana.key")).unwrap(), fs::read(desk.at("ana.key")).unwrap());
    }
}

/// The power went off between the two files: there was no way to have the public key, and the next try was refused for ever.
#[test]
fn inverse_a_key_half_made_is_finished_by_the_next_try() {
    let desk = Desk::new("half-made");
    let read = |name: &str| fs::read(desk.at(name)).unwrap();
    let (secret, public) = (read("key"), read("key.pub"));
    fs::remove_file(desk.at("key.pub")).unwrap();
    let told = desk.run(&["keygen", "key", "key.pub"]).unwrap();
    let expected = "key: it was there and stays the same, keep it for yourself\nkey.pub: give it to those who verify";
    assert_eq!(told, expected);
    assert_eq!((read("key"), read("key.pub")), (secret.clone(), public));

    // A disk that lost a part of the secret key: no public key goes with it.
    fs::remove_file(desk.at("key.pub")).unwrap();
    for length in [0, 5, 7, 70, 139 - 2] {
        fs::write(desk.at("key"), &secret[..length]).unwrap();
        let refusal = desk.run(&["keygen", "key", "key.pub"]).unwrap_err();
        let advice = ". Its public key cannot be made from it: take another name, or delete this file if it never signed anything";
        assert!(refusal.starts_with("key: ") && refusal.ends_with(advice), "{length}: {refusal}");
        assert!(!desk.at("key.pub").exists());
    }
    fs::remove_file(desk.at("key")).unwrap();
    desk.run(&["keygen", "key", "key.pub"]).unwrap();
    assert_ne!(read("key"), secret);
}

/// A script of installation that runs twice. The second program took the secret key of the first one for one that a power cut had left alone, and made its
/// public key; then the first one, refused, erased the secret key. The public one went to the customers, and nobody could sign.
#[test]
fn breaking_two_programs_that_make_one_pair_at_once_lose_no_key() {
    const PROGRAMS: u32 = 4;
    let desk = Desk::new("at-once");
    for round in 0..40 {
        let (secret, public) = (format!("{round}.secret"), format!("{round}.public"));
        // Each a little after the one before, from nothing to four milliseconds.
        let keygen = |place: u32| {
            thread::sleep(Duration::from_micros(100) * place * round);
            desk.run(&["keygen", &secret, &public])
        };
        let said: Vec<Result<String, String>> = thread::scope(|scope| {
            let start = |place| scope.spawn(move || keygen(place));
            let started: Vec<_> = (0..PROGRAMS).map(start).collect();
            started.into_iter().map(|one| one.join().unwrap()).collect()
        });
        assert_eq!(said.iter().filter(|one| one.is_ok()).count(), 1, "{said:?}");
        let made = read_secret_key(&desk.at(&secret)).unwrap();
        assert_eq!(*made.public_key(), read_public_key(&desk.at(&public)).unwrap());
    }
}

#[test]
fn breaking_a_pair_that_another_program_makes_now_is_not_taken_for_one_half_made() {
    let desk = Desk::new("half-now");
    let key = read_secret_key(&desk.at("key")).unwrap();
    let held = keys::write_secret_key(&desk.at("new"), &key).unwrap();
    let refused = "new: another program writes this file now".to_owned();
    assert_eq!(desk.run(&["keygen", "new", "new.pub"]), Err(refused));
    assert!(!desk.at("new.pub").exists());
    // It was stopped there: what it held is free, and the next one finishes.
    drop(held);
    desk.run(&["keygen", "new", "new.pub"]).unwrap();
    assert_eq!(fs::read(desk.at("new.pub")).unwrap(), fs::read(desk.at("key.pub")).unwrap());
}

/// The secret key was erased then too: it may be in use already, on a disk where nobody can hold a file.
#[test]
fn breaking_a_public_key_that_cannot_be_written_costs_no_secret_key() {
    let desk = Desk::new("no-place");
    let refusal = desk.run(&["keygen", "new", "no-folder/new.pub"]).unwrap_err();
    assert!(refusal.starts_with("no-folder/new.pub: "), "{refusal}");
    let told = desk.run(&["keygen", "new", "new.pub"]).unwrap();
    assert!(told.starts_with("new: it was there and stays the same"), "{told}");
}

/// The same for a key: one more copy of the secret one, beside it.
#[test]
fn breaking_a_second_copy_of_a_key_does_not_stay() {
    let desk = Desk::new("second-copy");
    for name in ["key", "key.pub"] {
        let left = desk.at(&format!("{name}.0123456789abcdef.being-written"));
        fs::copy(desk.at(name), left).unwrap();
    }
    let refused = "key: there is a file of this name already: take another name".to_owned();
    assert_eq!(desk.run(&["keygen", "key", "key.pub"]), Err(refused));
    let left = fs::read_dir(&desk.0).unwrap().filter(|entry| {
        entry.as_ref().unwrap().file_name().to_string_lossy().ends_with("being-written")
    });
    assert_eq!(left.count(), 0);
}

#[test]
fn inverse_a_key_read_back_is_the_same_key() {
    let desk = Desk::new("inverse");
    let secret = read_secret_key(&desk.at("key")).unwrap();
    assert_eq!(*secret.public_key(), read_public_key(&desk.at("key.pub")).unwrap());
}

#[test]
fn derived_two_signatures_of_one_text_differ_and_are_both_good() {
    let desk = Desk::new("derived");
    for name in ["one", "two"] {
        desk.run(&["sign", "key", "hello", name]).unwrap();
        desk.run(&["verify", "key.pub", "hello", name]).unwrap();
    }
    let (one, two) = (fs::read(desk.at("one")).unwrap(), fs::read(desk.at("two")).unwrap());
    assert_ne!(one, two);
    assert_eq!((one.len(), fs::read(desk.at("key.pub")).unwrap().len()), (263, 133));
}

#[test]
fn breaking_arguments_that_are_missing_are_refused() {
    let desk = Desk::new("arguments");
    assert_eq!(run(&[]).unwrap_err().to_string(), USAGE);
    assert_eq!(desk.run(&["burn", "key", "film", "sig"]), Err(USAGE.to_owned()));
}

/// A copy, a restored backup, a `chmod` too many: whoever has an account here can take the key.
#[cfg(unix)]
#[test]
fn breaking_a_secret_key_that_others_can_read_signs_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let desk = Desk::new("open-key");
    let key = desk.at("key");
    let allow = |mode| fs::set_permissions(&key, fs::Permissions::from_mode(mode)).unwrap();
    for mode in [0o644, 0o640, 0o604] {
        allow(mode);
        let refused = Err("key: others can read this key: chmod 600 key".to_owned());
        assert_eq!(desk.run(&["sign", "key", "a text", "sig"]), refused);
    }
    allow(0o400);
    assert_eq!(desk.run(&["sign", "key", "a text", "sig"]).unwrap(), "sig: signed");
}

#[cfg(unix)]
#[test]
fn derived_nobody_else_reads_the_secret_key() {
    use std::os::unix::fs::PermissionsExt;
    let desk = Desk::new("private");
    let mode = fs::metadata(desk.at("key")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| {
        command::answer(|_| Err("prices.csv: line 7 has no price".into()))
    });
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}
