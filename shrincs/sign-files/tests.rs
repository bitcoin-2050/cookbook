use std::fs;
use std::path::PathBuf;

use files::{Readers, write_new};
use keys::make_keys;

use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

const NOT_THIS: &str = "this signature is not that of this message, in this context, by this key";

/// A folder with a key and a file to sign, removed at the end.
struct Desk(PathBuf);

impl Desk {
    fn new(name: &str) -> Desk {
        let folder = std::env::temp_dir().join(format!("sign-files-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let desk = Desk(folder);
        make_keys(&desk.at("key"), &desk.at("key.pub")).unwrap();
        fs::write(desk.at("file"), b"a release").unwrap();
        desk
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Runs a command whose words after the first are files of this folder. The answer has their names alone.
    fn run(&self, words: &[&str]) -> Result<String, String> {
        let (verb, files) = words.split_first().unwrap();
        let mut arguments = vec![OsString::from(verb)];
        arguments.extend(files.iter().map(|name| self.at(name).into_os_string()));
        let folder = format!("{}{}", self.0.display(), std::path::MAIN_SEPARATOR);
        let alone = |text: String| text.replace(&folder, "");
        run(&arguments).map(alone).map_err(|error| alone(error.to_string()))
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_a_file_signed_is_verified_with_the_public_key() {
    let desk = Desk::new("passing");
    assert_eq!(desk.run(&["sign", "key", "file", "sig"]).unwrap(), "sig: signed");
    assert_eq!(desk.run(&["verify", "key.pub", "file", "sig"]).unwrap(), "file: a good signature");
}

#[test]
fn breaking_a_file_or_a_signature_changed_is_refused() {
    let desk = Desk::new("breaking");
    desk.run(&["sign", "key", "file", "sig"]).unwrap();
    let check = || desk.run(&["verify", "key.pub", "file", "sig"]).unwrap_err();
    let good = fs::read(desk.at("sig")).unwrap();
    let mut changed = good.clone();
    changed[3_000] ^= 1;
    fs::write(desk.at("sig"), changed).unwrap();
    assert_eq!(check(), format!("file: {NOT_THIS}"));
    fs::write(desk.at("sig"), &good[..5_776]).unwrap();
    let not_whole = "this is not a whole signature: it was cut, damaged, or is something else";
    assert_eq!(check(), format!("sig: {not_whole}"));
    fs::write(desk.at("sig"), good).unwrap();
    fs::write(desk.at("file"), b"another release").unwrap();
    assert_eq!(check(), format!("file: {NOT_THIS}"));
}

/// Three files are given, and one of them is wrong: a public key that was cut said "file: this is not a public key".
#[test]
fn breaking_a_key_that_is_none_is_named() {
    let desk = Desk::new("named");
    desk.run(&["sign", "key", "file", "sig"]).unwrap();
    let refused = |name: &str| Err(format!("{name}: this is not a public key: one has 48 bytes"));
    fs::write(desk.at("cut.pub"), &fs::read(desk.at("key.pub")).unwrap()[..47]).unwrap();
    for wrong in ["cut.pub", "key", "sig"] {
        assert_eq!(desk.run(&["verify", wrong, "file", "sig"]), refused(wrong));
    }
    let refused = desk.run(&["sign", "key.pub", "file", "new"]).unwrap_err();
    assert!(refused.starts_with("key.pub: "), "{refused}");
}

/// Everybody may read the public key: the advice was to close it to the others, and then it signed nothing all the same.
#[test]
fn breaking_the_public_key_in_the_place_of_the_secret_one_is_told_as_such() {
    let desk = Desk::new("public");
    let refused = "key.pub: this is a public key: only the secret one signs";
    assert_eq!(desk.run(&["sign", "key.pub", "file", "sig"]), Err(refused.to_owned()));
}

#[test]
fn breaking_a_damaged_key_signs_nothing() {
    let desk = Desk::new("damaged");
    let mut key = fs::read(desk.at("key")).unwrap();
    key[60] ^= 1;
    fs::write(desk.at("key"), key).unwrap();
    let refused = desk.run(&["sign", "key", "file", "sig"]);
    assert_eq!(refused, Err("key: this key is damaged".to_owned()));
    assert!(!desk.at("sig").exists());
}

/// The document itself, given by mistake in the place of the signature.
#[test]
fn breaking_nothing_is_written_over_a_file_that_is_there() {
    let desk = Desk::new("over");
    let before = desk.names();
    let there = |name: &str| {
        Err(format!("{name}: there is a file of this name already: take another name"))
    };
    assert_eq!(desk.run(&["sign", "key", "file", "file"]), there("file"));
    assert_eq!(desk.run(&["public", "key", "key.pub"]), there("key.pub"));
    assert_eq!(desk.run(&["keygen", "key", "new"]), there("key"));
    assert_eq!(desk.run(&["keygen", "new", "key.pub"]), there("key.pub"));
    assert_eq!(fs::read(desk.at("file")).unwrap(), b"a release");
    assert_eq!(desk.names(), before);
}

/// One name for both, or two names that a disk takes for one, `Ana.key` and `ana.key`.
#[test]
fn breaking_a_key_is_never_lost_under_its_public_key() {
    let desk = Desk::new("same-name");
    let refusal = desk.run(&["keygen", "same", "same"]).unwrap_err();
    assert_eq!(refusal, "same: there is a file of this name already: take another name");
    assert!(!desk.at("same").exists());
    let made = desk.run(&["keygen", "Ana.key", "ana.key"]);
    let tells_them_apart = made.is_ok();
    assert_eq!(desk.at("Ana.key").exists(), tells_them_apart);
    // A second try, with a folder that exists, is not stopped by what the first one left.
    let nowhere = desk.run(&["keygen", "ben", "nowhere/ben.pub"]).unwrap_err();
    assert!(nowhere.starts_with("nowhere"), "{nowhere}");
    desk.run(&["keygen", "ben", "ben.pub"]).unwrap();
}

#[test]
fn breaking_arguments_that_are_missing_are_refused() {
    let desk = Desk::new("arguments");
    assert_eq!(run(&[]).unwrap_err().to_string(), USAGE);
    assert_eq!(desk.run(&["sign", "key", "file"]), Err(USAGE.to_owned()));
    assert_eq!(desk.run(&["burn", "key", "file", "sig"]), Err(USAGE.to_owned()));
}

/// What a crash left of a first try does not stop the second one, and does not come out in its file.
#[test]
fn neutral_half_a_file_of_before_changes_nothing() {
    let desk = Desk::new("half");
    fs::write(desk.at("sig.being-written"), vec![7; 9_000]).unwrap();
    desk.run(&["sign", "key", "file", "sig"]).unwrap();
    assert_eq!(fs::metadata(desk.at("sig")).unwrap().len(), 5_777);
    assert_eq!(desk.names(), ["file", "key", "key.pub", "sig"]);
}

#[test]
fn inverse_the_public_key_is_found_again_from_the_secret_one() {
    let desk = Desk::new("inverse");
    desk.run(&["public", "key", "again.pub"]).unwrap();
    assert_eq!(fs::read(desk.at("again.pub")).unwrap(), fs::read(desk.at("key.pub")).unwrap());
}

#[test]
fn derived_the_files_have_the_sizes_of_the_scheme() {
    let desk = Desk::new("derived");
    desk.run(&["sign", "key", "file", "sig"]).unwrap();
    let size = |name| fs::metadata(desk.at(name)).unwrap().len();
    assert_eq!((size("key"), size("key.pub"), size("sig")), (82, 48, 5_777));
}

/// Eight programs write the same new file, and try again until it is there: one of them does it, whole, and nobody writes after it.
#[test]
fn derived_writers_at_once_leave_one_whole_file() {
    let desk = Desk::new("at-once");
    for round in 0..150 {
        let path = desk.at(&format!("release-{round}"));
        let try_until_it_is_there = |writer: u8| {
            let mut written = 0;
            loop {
                let done = write_new(&path, Readers::Everybody, |file| {
                    std::io::Write::write_all(file, &[writer; 1_000])
                });
                written += usize::from(done.is_ok());
                if path.exists() {
                    return written;
                }
            }
        };
        let written: usize = std::thread::scope(|scope| {
            let writers: Vec<_> =
                (1..=8).map(|writer| scope.spawn(move || try_until_it_is_there(writer))).collect();
            writers.into_iter().map(|one| one.join().unwrap()).sum()
        });
        let bytes = fs::read(&path).unwrap();
        assert_eq!(written, 1, "round {round}");
        assert!(bytes.len() == 1_000 && bytes.iter().all(|byte| *byte == bytes[0]));
    }
}

/// A script of installation that runs twice.
#[test]
fn breaking_two_programs_that_make_one_pair_at_once_lose_no_key() {
    let desk = Desk::new("pair-at-once");
    for round in 0..15 {
        let (secret, public) = (format!("{round}.secret"), format!("{round}.public"));
        let keygen = || desk.run(&["keygen", &secret, &public]);
        let said = std::thread::scope(|scope| {
            let second = scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(round));
                keygen()
            });
            [keygen(), second.join().unwrap()]
        });
        assert_eq!(said.iter().filter(|one| one.is_ok()).count(), 1, "{said:?}");
        desk.run(&["sign", &secret, "file", &format!("{round}.sig")]).unwrap();
        desk.run(&["verify", &public, "file", &format!("{round}.sig")]).unwrap();
    }
}

#[test]
fn breaking_a_file_that_another_program_writes_is_left_to_it() {
    let desk = Desk::new("busy");
    let theirs = fs::File::create(desk.at("sig.being-written")).unwrap();
    theirs.lock().unwrap();
    let refused = Err("sig: another program writes this file now".to_owned());
    assert_eq!(desk.run(&["sign", "key", "file", "sig"]), refused);
}

#[cfg(unix)]
#[test]
fn derived_nobody_else_reads_the_secret_key() {
    use std::os::unix::fs::PermissionsExt;
    let desk = Desk::new("private");
    let mode = fs::metadata(desk.at("key")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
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
        assert_eq!(desk.run(&["sign", "key", "file", "sig"]), refused);
    }
    allow(0o400);
    assert_eq!(desk.run(&["sign", "key", "file", "sig"]).unwrap(), "sig: signed");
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
