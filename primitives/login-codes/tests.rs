use std::fs;
use std::path::PathBuf;
use std::thread;

use super::*;

/// The secret of the examples of RFC 6238, `12345678901234567890`, in a login that never served.
const SECRET: &str = "3132333435363738393031323334353637383930";
const TIME: u64 = 1_234_567_890;
const ONE_CODE: u64 = 30;

fn login() -> Login {
    Login::from_text(&format!("{SECRET} 0 0 0")).unwrap()
}

/// A folder of its own for each test, removed at the end.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("login-codes-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Whoever may write beside the login leads the next one over a file of the account of the server.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_login_is_not_followed() {
    use std::os::unix::fs::symlink;
    let folder = TestFolder::new("link");
    let (path, letter) = (folder.0.join("alice.login"), folder.0.join("letter"));
    login_file::create(&path, &login()).unwrap();
    fs::write(&letter, "of ours").unwrap();
    symlink("letter", folder.0.join("alice.login.unfinished")).unwrap();
    let right = login().code_at(TIME);
    let answer = login_file::update(&path, |login| login.answer(&right, TIME)).unwrap();
    assert_eq!(answer, Answer::Welcome);
    assert_eq!(fs::read_to_string(&letter).unwrap(), "of ours");
    assert!(!path.is_symlink());
    fs::remove_file(folder.0.join("alice.login.lock")).unwrap();
    symlink("nowhere", folder.0.join("alice.login.lock")).unwrap();
    let refusal = login_file::update(&path, |_| ()).unwrap_err().to_string();
    let lock = folder.0.join("alice.login.lock");
    assert_eq!(refusal, format!("{}: a link is in the place of this file", lock.display()));
    assert!(!folder.0.join("nowhere").exists());
    fs::remove_file(lock).unwrap();
    // The code is used, for good.
    let answer = login_file::update(&path, |login| login.answer(&right, TIME)).unwrap();
    assert_eq!(answer, Answer::UsedAlready);
}

#[test]
fn passing_the_code_of_now_opens() {
    assert_eq!(login().answer("287082", 59), Answer::Welcome);
    assert_eq!(login().answer(" 287 082\n", 59), Answer::Welcome);
}

#[test]
fn breaking_a_wrong_an_old_and_a_used_code_are_refused() {
    let right = login().code_at(TIME);
    for wrong in ["", "00592", "005925", "5924", "+05924"] {
        assert_eq!(login().answer(wrong, TIME), Answer::Wrong, "{wrong:?}");
    }
    assert_eq!(login().answer(&right, TIME + 2 * ONE_CODE), Answer::Wrong);

    let mut login = login();
    assert_eq!(login.answer(&right, TIME), Answer::Welcome);
    assert_eq!(login.answer(&right, TIME), Answer::UsedAlready);
    // Nor may one go back to the code before.
    assert_eq!(login.answer(&login.code_at(TIME - ONE_CODE), TIME), Answer::UsedAlready);
}

/// The phone is at the bottom of a lake.
#[test]
fn passing_each_code_on_paper_opens_once() {
    let mut login = login();
    let codes = login.new_paper_codes().unwrap();
    assert_eq!(codes.len(), 10);
    assert!(!login.to_text().contains(&codes[0]), "whoever reads the table has the codes");
    let mut login = Login::from_text(&login.to_text()).unwrap();
    assert_eq!(login.answer("000000", TIME), Answer::Wrong);
    // Copied from a sheet, with the spaces and the capitals that people put.
    let copied = format!(" {} {}", codes[3][..8].to_uppercase(), &codes[3][8..]);
    assert_eq!(login.answer(&copied, TIME), Answer::Welcome);
    assert_eq!(login.answer(&copied, TIME), Answer::Wrong);
    assert_eq!(login.answer(&codes[4], TIME), Answer::Welcome);
    // The phone still opens, and the sheet that was lost no longer does.
    assert_eq!(login.answer(&login.code_at(TIME), TIME), Answer::Welcome);
    login.new_paper_codes().unwrap();
    assert_eq!(login.answer(&codes[5], TIME), Answer::Wrong);
}

/// Whoever has the password can also close the door on purpose. The true customer changes it, and does not wait an hour.
#[test]
fn inverse_a_closed_login_opens_again_and_forgets_no_used_code() {
    let mut login = login();
    let used = login.code_at(TIME);
    assert_eq!(login.answer(&used, TIME), Answer::Welcome);
    for _ in 0..5 {
        assert_eq!(login.answer("000000", TIME), Answer::Wrong);
    }
    assert_eq!(login.answer(&used, TIME), Answer::Wait { seconds: 30 });
    login.reopen();
    assert_eq!(login.answer(&used, TIME), Answer::UsedAlready);
    let next = login.code_at(TIME + ONE_CODE);
    assert_eq!(login.answer(&next, TIME + ONE_CODE), Answer::Welcome);
}

/// Somebody has the password, and tries every code.
#[test]
fn breaking_whoever_tries_every_code_waits_longer_and_longer() {
    let mut login = login();
    let right = login.code_at(TIME);
    for _ in 0..5 {
        assert_eq!(login.answer("000000", TIME), Answer::Wrong);
    }
    // Even the right code is not looked at.
    assert_eq!(login.answer(&right, TIME), Answer::Wait { seconds: 30 });
    assert_eq!(login.answer("000000", TIME + 30), Answer::Wrong);
    assert_eq!(login.answer("000000", TIME + 31), Answer::Wait { seconds: 59 });

    let (mut time, mut tries) = (TIME, 0);
    let one_day = TIME + 24 * 60 * 60;
    while time < one_day {
        match login.answer("000000", time) {
            Answer::Wait { seconds } => time += seconds,
            Answer::Wrong => tries += 1,
            other => panic!("{other:?}"),
        }
    }
    assert!((20..40).contains(&tries), "{tries} codes in a day");
}

#[test]
fn neutral_a_clock_late_or_early_by_one_code_still_opens() {
    let right = login().code_at(TIME);
    assert_eq!(login().answer(&right, TIME + ONE_CODE), Answer::Welcome);
    assert_eq!(login().answer(&right, TIME - ONE_CODE), Answer::Welcome);
}

#[test]
fn inverse_a_right_code_forgives_the_mistakes_before_it() {
    let mut login = login();
    for hour in 0..10 {
        let time = TIME + hour * 3_600;
        for _ in 0..4 {
            assert_eq!(login.answer("000000", time), Answer::Wrong);
        }
        assert_eq!(login.answer(&login.code_at(time), time), Answer::Welcome);
    }
}

#[test]
fn inverse_a_login_is_read_back_from_its_text() {
    let mut login = login();
    for code in ["1", "2", "3", "4", "5"] {
        login.answer(code, TIME);
    }
    assert_eq!(login.to_text(), format!("{SECRET} 0 5 {}", TIME + 30));
    assert_eq!(Login::from_text(&login.to_text()), Some(login.clone()));
    login.new_paper_codes().unwrap();
    assert_eq!(Login::from_text(&login.to_text()), Some(login.clone()));
    for damaged in ["", "0f 1 0 0", &login.to_text()[1..], &login.to_text()[..300], SECRET] {
        assert_eq!(Login::from_text(damaged), None, "{damaged:?}");
    }
}

/// John Smith and John Doe type their codes at the same moment, twenty times each: each keeps his own secret.
#[test]
fn neutral_two_people_at_once_do_not_mix_their_files() {
    let folder = TestFolder::new("two-people");
    let people = ["john.smith", "john.doe"].map(|name| folder.0.join(name));
    let logins = people.each_ref().map(|path| {
        let login = Login::new().unwrap();
        login_file::create(path, &login).unwrap();
        login
    });
    thread::scope(|scope| {
        for (path, login) in people.iter().zip(&logins) {
            scope.spawn(move || {
                for time in (0..20).map(|step| TIME + step * ONE_CODE) {
                    let code = login.code_at(time);
                    let answer = login_file::update(path, |kept| kept.answer(&code, time));
                    assert_eq!(answer.unwrap(), Answer::Welcome);
                }
            });
        }
    });
}

/// The same code comes from eight browsers at the same moment.
#[test]
fn breaking_a_code_sent_eight_times_at_once_opens_once() {
    let folder = TestFolder::new("eight-times");
    let path = folder.0.join("alice.login");
    login_file::create(&path, &login()).unwrap();
    let code = login().code_at(TIME);
    let answers: Vec<Answer> = thread::scope(|scope| {
        let send = || login_file::update(&path, |login| login.answer(&code, TIME)).unwrap();
        let browsers: Vec<_> = (0..8).map(|_| scope.spawn(send)).collect();
        browsers.into_iter().map(|browser| browser.join().unwrap()).collect()
    });
    assert_eq!(answers.iter().filter(|answer| **answer == Answer::Welcome).count(), 1);
}

#[test]
fn breaking_a_login_that_exists_is_not_replaced_and_a_missing_one_is_named() {
    let folder = TestFolder::new("exists");
    let path = folder.0.join("alice.login");
    login_file::create(&path, &login()).unwrap();
    let error = login_file::create(&path, &Login::new().unwrap()).unwrap_err();
    let words = "there is a file of this name already: take another name";
    assert_eq!(error.to_string(), format!("{}: {words}", path.display()));
    assert_eq!(login_file::read(&path).unwrap(), login());

    let missing = folder.0.join("nobody.login");
    let error = login_file::update(&missing, |_| ()).unwrap_err().to_string();
    assert!(error.starts_with(&missing.display().to_string()), "{error}");
    assert!(!folder.0.join("nobody.login.lock").exists());
}

#[cfg(unix)]
#[test]
fn derived_nobody_else_on_the_machine_reads_the_secret() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("permissions");
    let path = folder.0.join("alice.login");
    login_file::create(&path, &login()).unwrap();
    let mode = || fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(), 0o600);
    login_file::update(&path, |login| login.answer("000000", TIME)).unwrap();
    assert_eq!(mode(), 0o600);
}

/// The table of RFC 6238 (appendix B, SHA-1), whose codes have two digits more; and a link that a phone reads.
#[test]
fn derived_the_codes_and_the_link_are_those_of_the_specifications() {
    for (time, code) in [
        (59, "287082"),
        (1_111_111_109, "081804"),
        (1_111_111_111, "050471"),
        (1_234_567_890, "005924"),
        (2_000_000_000, "279037"),
        (20_000_000_000, "353130"),
    ] {
        assert_eq!(login().code_at(time), code);
    }
    assert_eq!(
        login().link("My shop", "mary@example.com"),
        "otpauth://totp/My%20shop:mary@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=My%20shop"
    );
}
