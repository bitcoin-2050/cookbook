use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;
use std::{fs, thread};

use bitcoin2050_primitives::hex;
use keys::{read_secret_key, write_public_key};

use super::*;

const NOON: u64 = 1_800_000_000;
const ONE_O_CLOCK: u64 = NOON + 3_600;

/// A folder with its first key, removed at the end.
struct Keys(PathBuf);

impl Keys {
    fn new(name: &str) -> Self {
        let name = format!("api-tokens-{}-{name}", std::process::id());
        let keys = Self(std::env::temp_dir().join(name));
        assert_eq!(new_key(&keys.0).unwrap(), 1);
        keys
    }

    fn issue(&self, user: &str) -> String {
        Issuer::open(&self.0).unwrap().issue(user, ONE_O_CLOCK).unwrap()
    }

    fn check(&self, token: &str, now: u64) -> Result<String, String> {
        Checker::open(&self.0)?.check(token, now)
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_a_token_says_its_user() {
    let keys = Keys::new("passing");
    for user in ["ana", "ana@example.org", "a.b.c", "film-42.mp4", "ana+shop@example.org", "+"] {
        assert_eq!(keys.check(&keys.issue(user), NOON), Ok(user.to_owned()));
    }
}

/// What a server makes of the end of an address: `+` is a space there, and `%2B` a `+`.
fn read_in_a_link(text: &str) -> String {
    let text = text.replace('+', " ");
    let mut parts = text.split('%');
    let mut read = parts.next().unwrap().to_owned();
    for part in parts {
        let (digits, rest) = part.split_at(2);
        read.push(char::from(u8::from_str_radix(digits, 16).unwrap()));
        read.push_str(rest);
    }
    read
}

/// The token of `ana+shop@example.org` was false once it had gone in a link.
#[test]
fn breaking_a_plus_in_a_name_is_not_lost_in_a_link() {
    let keys = Keys::new("link");
    let token = keys.issue("ana+shop@example.org");
    assert_eq!(keys.check(&read_in_a_link(&token), NOON), Ok("ana+shop@example.org".to_owned()));
    // A program that writes links with care says these letters in another way: they come back the same.
    let written = token.replace('@', "%40").replace('~', "%7E");
    assert_eq!(read_in_a_link(&written), token);
    sign_out(&keys.0, "ana+shop@example.org").unwrap();
    assert_eq!(keys.check(&token, NOON), Err("this user was signed out".to_owned()));
}

#[test]
fn breaking_no_character_of_a_token_can_be_changed() {
    let keys = Keys::new("changed");
    let token = keys.issue("ana");
    let checker = Checker::open(&keys.0).unwrap();
    let mut refusals = BTreeSet::new();
    for place in 0..token.len() {
        let mut changed = token.clone().into_bytes();
        changed[place] = if changed[place] == b'7' { b'8' } else { b'7' };
        let changed = String::from_utf8(changed).unwrap();
        refusals.insert(checker.check(&changed, NOON).unwrap_err());
    }
    // A capital letter: a list of the tokens that were taken back would not find this one.
    let capitals = (0..token.len()).filter(|place| token.as_bytes()[*place].is_ascii_lowercase());
    for place in capitals {
        let mut changed = token.clone();
        changed[place..=place].make_ascii_uppercase();
        refusals.insert(checker.check(&changed, NOON).unwrap_err());
    }
    // Nor can anything be added: the token is what it was, with another name.
    for added in [" ", "\n", "\r\n", "\u{a0}"] {
        let refusal = checker.check(&format!("{token}{added}"), NOON).unwrap_err();
        assert_eq!(refusal, "this is not a token", "{added:?}");
    }
    let expected =
        ["the key of this token is not accepted", "this is not a token", "this token is false"];
    assert!(refusals.iter().eq(&expected), "{refusals:?}");
    for (from, to) in [("ana", "bob"), ("1800003600", "1800003601"), ("1.0.", "1.1.")] {
        let forged = token.replacen(from, to, 1);
        assert_ne!(forged, token);
        assert_eq!(keys.check(&forged, NOON), Err("this token is false".to_owned()), "{to}");
    }
}

#[test]
fn breaking_a_token_that_is_over_is_refused() {
    let keys = Keys::new("over");
    let token = keys.issue("ana");
    assert_eq!(keys.check(&token, ONE_O_CLOCK - 1), Ok("ana".to_owned()));
    assert_eq!(keys.check(&token, ONE_O_CLOCK), Err("this token is over".to_owned()));
}

#[test]
fn breaking_what_is_not_a_token_is_refused() {
    let keys = Keys::new("not-a-token");
    let token = keys.issue("ana");
    for text in
        ["", ".", "1.2.3.ana", "1.2.3.ana.+f", "x.2.3.ana.00", "-1.2.3.ana.00", "1.2.ana.00"]
    {
        assert_eq!(keys.check(text, 0), Err("this is not a token".to_owned()), "{text}");
    }
    assert_eq!(keys.check(&token[..100], 0), Err("this is not a token".to_owned()));
    assert_eq!(keys.check(&token[..101], 0), Err("this token is false".to_owned()));
    let issuer = Issuer::open(&keys.0).unwrap();
    for user in ["", "ana; Path=/", "ana\n", "été"] {
        let error = issuer.issue(user, ONE_O_CLOCK).unwrap_err().to_string();
        assert_eq!(error, "a user is made of letters, digits and @ . _ + -", "{user}");
    }
    // A browser keeps 4,096 bytes for a cookie, and forgets a longer one without a word.
    let longest = "a".repeat(254);
    let token = issuer.issue(&longest, ONE_O_CLOCK).unwrap();
    assert_eq!(keys.check(&token, 0), Ok(longest.clone()));
    let refused = "a user has 254 characters at most, as the address of a mail";
    let too_long = longest + "a";
    assert_eq!(issuer.issue(&too_long, ONE_O_CLOCK).unwrap_err().to_string(), refused);
    assert_eq!(sign_out(&keys.0, &too_long).unwrap_err().to_string(), refused);
    assert_eq!(run(&["issue".into()]).unwrap_err().to_string(), USAGE);
    for minutes in ["0", "-5", "an hour", "4294967296"] {
        let words = ["issue", keys.0.to_str().unwrap(), "ana", minutes];
        let error = run(&words.map(OsString::from)).unwrap_err().to_string();
        assert_eq!(error, "the minutes are a whole number, from 1 to 4294967295", "{minutes}");
    }
}

/// The same key may sign other things: none of them is a token.
#[test]
fn breaking_a_signature_made_for_something_else_is_no_token() {
    let keys = Keys::new("purpose");
    let claims = format!("1.0.{ONE_O_CLOCK}.ana");
    let secret_key = read_secret_key(&keys.0.join("1.secret")).unwrap();
    let signature = secret_key.sign(claims.as_bytes(), &[0; 32]).unwrap();
    let token = format!("{claims}.{}", hex::encode(&signature));
    assert_eq!(keys.check(&token, NOON), Err("this token is false".to_owned()));
}

/// The service was started before the new key: the tokens of this key were all refused until it was started again.
#[test]
fn passing_a_service_that_runs_takes_a_key_made_after_it() {
    let keys = Keys::new("running");
    let checker = Checker::open(&keys.0).unwrap();
    let before = keys.issue("ana");
    assert_eq!(checker.check(&before, NOON), Ok("ana".to_owned()));
    assert_eq!(new_key(&keys.0).unwrap(), 2);
    let after = keys.issue("bob");
    assert!(after.starts_with("2."));
    thread::sleep(Duration::from_millis(250));
    assert_eq!(checker.check(&after, NOON), Ok("bob".to_owned()));
    assert_eq!(checker.check(&before, NOON), Ok("ana".to_owned()));
}

/// Somebody signs up as `film-42`, and there is a link for the film 42. Each use has its folder, and the token of one opens nothing in the other.
#[test]
fn breaking_a_token_of_another_folder_opens_nothing() {
    let (logins, films) = (Keys::new("logins"), Keys::new("films"));
    let of_somebody = logins.issue("film-42");
    assert_eq!(films.check(&of_somebody, NOON), Err("this token is false".to_owned()));
    assert_eq!(films.check(&films.issue("film-42"), NOON), Ok("film-42".to_owned()));
}

/// `BOB` was typed for `bob`: it read "BOB: signed out", and the thief of his telephone stayed in.
#[test]
fn breaking_a_name_that_was_never_signed_out_is_told_as_new() {
    let keys = Keys::new("mistyped");
    let sign_out = |user: &str| {
        let folder = keys.0.clone().into_os_string();
        run(&["sign-out".into(), folder, user.into()]).unwrap()
    };
    let copy = format!("Copy {}/signed-out to your services", keys.0.display());
    let is_new = "This name is new in the list, and capitals count: is it written as in the token?";
    assert_eq!(sign_out("bob"), format!("bob: signed out. {is_new} {copy}"));
    assert_eq!(sign_out("bob"), format!("bob: signed out. {copy}"));
    assert_eq!(sign_out("BOB"), format!("BOB: signed out. {is_new} {copy}"));
}

/// The first two services are started at the same second: both draw a key, and the list of one was written over that of the other.
#[test]
fn neutral_keys_drawn_at_once_have_each_their_number() {
    let keys = Keys::new("drawn-at-once");
    let mut numbers: Vec<u32> = thread::scope(|scope| {
        let drawn: Vec<_> = (0..4).map(|_| scope.spawn(|| new_key(&keys.0).unwrap())).collect();
        drawn.into_iter().map(|one| one.join().unwrap()).collect()
    });
    numbers.sort_unstable();
    assert_eq!(numbers, [2, 3, 4, 5]);
}

/// Half a file, while it is copied: the service goes on with what it knew.
#[test]
fn neutral_a_key_that_is_being_copied_refuses_nobody() {
    let keys = Keys::new("half-copied");
    let checker = Checker::open(&keys.0).unwrap();
    let token = keys.issue("ana");
    fs::write(keys.0.join("2.public"), "80ab").unwrap();
    thread::sleep(Duration::from_millis(250));
    let of_key_2 = token.replacen("1.", "2.", 1);
    let refused = "the key of this token is not accepted".to_owned();
    assert_eq!(checker.check(&of_key_2, NOON), Err(refused));
    assert_eq!(checker.check(&token, NOON), Ok("ana".to_owned()));
}

/// Somebody who may write in the folder makes the lock a link to another file of ours: it was emptied once, and is not even opened now.
#[cfg(unix)]
#[test]
fn breaking_a_lock_that_is_a_link_is_refused_and_touches_no_file() {
    let keys = Keys::new("lock");
    let lock = keys.0.join("signed-out.lock");
    fs::remove_file(&lock).ok();
    let before = fs::read(keys.0.join("1.secret")).unwrap();
    let refused = format!("{}: a link is in the place of this file", lock.display());
    for target in ["1.secret", "not-there"] {
        std::os::unix::fs::symlink(keys.0.join(target), &lock).unwrap();
        assert_eq!(sign_out(&keys.0, "ana").unwrap_err().to_string(), refused);
        fs::remove_file(&lock).unwrap();
    }
    assert_eq!(fs::read(keys.0.join("1.secret")).unwrap(), before);
    assert!(!keys.0.join("not-there").exists());
}

/// The telephone of Ana was stolen, with her token in it. She logs in again at once, and once more: she was refused within the same second.
#[test]
fn breaking_a_user_who_was_signed_out_has_to_come_in_again() {
    let keys = Keys::new("signed-out");
    let (stolen, bob) = (keys.issue("ana"), keys.issue("bob"));
    let refused = Err("this user was signed out".to_owned());
    let mut before = vec![stolen];
    for _ in 0..3 {
        sign_out(&keys.0, "ana").unwrap();
        sign_out(&keys.0, "eve").unwrap();
        let again = keys.issue("ana");
        assert_eq!(keys.check(&again, NOON), Ok("ana".to_owned()));
        for token in &before {
            assert_eq!(keys.check(token, NOON), refused);
        }
        before.push(again);
    }
    assert_eq!(keys.check(&bob, NOON), Ok("bob".to_owned()));
}

/// A token of a key that it does not know makes a service read its folder again.
fn make_it_look(checker: &Checker, token: &str) {
    thread::sleep(Duration::from_millis(250));
    let refused = "the key of this token is not accepted".to_owned();
    assert_eq!(checker.check(&token.replacen("1.", "2.", 1), NOON), Err(refused));
}

/// A copy that stopped in the middle, at whatever byte, or that never came: the thief was let in again.
#[test]
fn breaking_a_list_that_was_cut_or_lost_lets_nobody_back_in() {
    let keys = Keys::new("cut-list");
    let stolen = keys.issue("ana");
    sign_out(&keys.0, "ana").unwrap();
    sign_out(&keys.0, "eve").unwrap();
    let list = keys.0.join("signed-out");
    let whole = fs::read(&list).unwrap();
    let running = Checker::open(&keys.0).unwrap();
    let was_cut = Err(format!("{}: this list was cut or changed", list.display()));
    for length in 0..whole.len() - 1 {
        fs::write(&list, &whole[..length]).unwrap();
        assert_eq!(keys.check(&stolen, NOON), was_cut, "{length} bytes");
    }
    let mut changed = whole.clone();
    changed[4] = b'0'; // `ana 1` becomes `ana 0`
    fs::write(&list, changed).unwrap();
    assert_eq!(keys.check(&stolen, NOON), was_cut);
    let error = Issuer::open(&keys.0).err().unwrap().to_string();
    assert_eq!(Err(error), was_cut);

    fs::remove_file(&list).unwrap();
    let error = Checker::open(&keys.0).err().unwrap();
    assert!(error.contains("signed-out: this list is missing. Copy it from "), "{error}");
    assert_eq!(sign_out(&keys.0, "bob").unwrap_err().to_string(), error);
    assert!(!list.exists());

    // A service that runs goes on with the list that it had.
    make_it_look(&running, &stolen);
    assert_eq!(running.check(&stolen, NOON), Err("this user was signed out".to_owned()));
}

/// The list of last week, copied over that of today: a service that runs keeps the most that it knew of each user.
#[test]
fn neutral_an_older_list_lets_nobody_back_in() {
    let keys = Keys::new("older-list");
    let (ana, bob) = (keys.issue("ana"), keys.issue("bob"));
    let list = keys.0.join("signed-out");
    let last_week = fs::read(&list).unwrap();
    sign_out(&keys.0, "ana").unwrap();
    let checker = Checker::open(&keys.0).unwrap();
    fs::write(&list, last_week).unwrap();
    sign_out(&keys.0, "bob").unwrap();
    make_it_look(&checker, &ana);
    for token in [&ana, &bob] {
        assert_eq!(checker.check(token, NOON), Err("this user was signed out".to_owned()));
    }
}

/// One server alone had the list, and lost it: `new-key` said that the key 2 signs, and nothing signed any more.
#[test]
fn inverse_a_list_that_nobody_has_any_more_is_begun_again() {
    let keys = Keys::new("start-over");
    let (list, service) = (keys.0.join("signed-out"), Checker::open(&keys.0).unwrap());
    sign_out(&keys.0, "ana").unwrap();
    let stolen = keys.issue("ana");
    sign_out(&keys.0, "ana").unwrap();
    make_it_look(&service, &stolen);
    assert_eq!(service.check(&stolen, NOON), Err("this user was signed out".to_owned()));

    let yesterday = fs::read(&list).unwrap();
    fs::remove_file(&list).unwrap();
    let missing = Issuer::open(&keys.0).err().unwrap().to_string();
    assert!(missing.ends_with("`start-over` ends every token, and begins a new list"), "{missing}");
    assert_eq!(new_key(&keys.0).unwrap_err().to_string(), missing);
    assert!(!keys.0.join("2.public").exists());

    assert_eq!(start_over(&keys.0).unwrap(), 2);
    // The file `1.public` is still there: its tokens are over all the same, in a service that runs and in one that starts.
    let not_accepted = Err("the key of this token is not accepted".to_owned());
    let again = keys.issue("ana");
    assert!(again.starts_with("2.0."));
    thread::sleep(Duration::from_millis(250));
    for checker in [&service, &Checker::open(&keys.0).unwrap()] {
        assert_eq!(checker.check(&again, NOON), Ok("ana".to_owned()));
        assert_eq!(checker.check(&stolen, NOON), not_accepted);
    }

    // The list of yesterday, found on another computer and copied over the new one, brings nobody back.
    let new_list = fs::read(&list).unwrap();
    fs::write(&list, yesterday).unwrap();
    thread::sleep(Duration::from_millis(250));
    assert_eq!(service.check(&again.replacen("2.", "3.", 1), NOON), not_accepted); // it looks at its folder
    assert_eq!(service.check(&stolen, NOON), not_accepted);
    assert_eq!(service.check(&again, NOON), Ok("ana".to_owned()));
    fs::write(&list, new_list).unwrap();
    sign_out(&keys.0, "ana").unwrap();
    assert_eq!(keys.check(&again, NOON), Err("this user was signed out".to_owned()));
}

/// The power goes between the list and the key: no token leaves before the next key is drawn.
#[test]
fn breaking_a_start_over_that_was_cut_signs_nothing_with_the_old_key() {
    let keys = Keys::new("start-over-cut");
    assert_eq!(start_over(&keys.0).unwrap(), 2);
    for file in ["2.secret", "2.public"] {
        fs::remove_file(keys.0.join(file)).unwrap();
    }
    let error = Issuer::open(&keys.0).err().unwrap().to_string();
    assert_eq!(error, "the next key is not drawn yet: run new-key");
    assert_eq!(new_key(&keys.0).unwrap(), 2);
    assert_eq!(keys.check(&keys.issue("ana"), NOON), Ok("ana".to_owned()));
}

#[test]
fn inverse_a_public_key_taken_away_ends_its_tokens_alone() {
    let keys = Keys::new("taken-away");
    let before = keys.issue("ana");
    new_key(&keys.0).unwrap();
    fs::remove_file(keys.0.join("1.public")).unwrap();
    let refused = "the key of this token is not accepted".to_owned();
    assert_eq!(keys.check(&before, NOON), Err(refused));
    assert_eq!(keys.check(&keys.issue("bob"), NOON), Ok("bob".to_owned()));
}

/// The power went off between the two files of the key: the server of the logins gave tokens that every service refused.
#[test]
fn breaking_a_key_without_its_public_side_signs_nothing() {
    let keys = Keys::new("half-drawn");
    new_key(&keys.0).unwrap();
    let public = keys.0.join("2.public");
    fs::remove_file(&public).unwrap();
    let error = Issuer::open(&keys.0).err().unwrap().to_string();
    let advice = "it is not there, so no service would take a token: run new-key";
    assert_eq!(error, format!("{}: {advice}", public.display()));
    // It may have been taken away on purpose, after a theft: the next key is another one.
    assert_eq!(new_key(&keys.0).unwrap(), 3);
    assert!(!public.exists());
    assert_eq!(keys.check(&keys.issue("ana"), NOON), Ok("ana".to_owned()));
}

#[test]
fn derived_a_service_that_checks_holds_no_secret() {
    let keys = Keys::new("service");
    let token = keys.issue("ana");
    fs::remove_file(keys.0.join("1.secret")).unwrap();
    assert_eq!(keys.check(&token, NOON), Ok("ana".to_owned()));
    let error = Issuer::open(&keys.0).err().unwrap().to_string();
    assert_eq!(error, "no key yet: run new-key");
    // The number of a key that is gone is not used again.
    assert_eq!(new_key(&keys.0).unwrap(), 2);
    let another = keys::random_key().unwrap();
    write_public_key(&keys.0.join("3.public"), another.public_key()).unwrap();
    assert_eq!(new_key(&keys.0).unwrap(), 4);
}

#[test]
fn derived_a_token_fits_in_a_cookie() {
    let keys = Keys::new("cookie");
    let token = keys.issue("ana@example.org");
    assert_eq!(token.len(), "1.0.1800003600.ana@example.org.".len() + 262);
    assert!(token.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"@._-".contains(&byte)));
}

#[cfg(unix)]
#[test]
fn derived_nobody_else_reads_the_secret_key() {
    use std::os::unix::fs::PermissionsExt;
    let keys = Keys::new("private");
    let mode = fs::metadata(keys.0.join("1.secret")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
