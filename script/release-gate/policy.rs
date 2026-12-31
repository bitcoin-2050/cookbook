//! Who may say yes: a policy in a few words, and what it means.
//!
//! Each line is one way to say yes: `2 of alice bob carol`, `1 of founder from 2027-03-01`, or both kinds of people at once,
//! `1 of alice bob and 1 of dave erin`. For anything else, a line is a script: see `Way::of_script`.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::error::Error;

use bitcoin2050_script::{
    InputScripts, ScriptError, ScriptWriter, SignatureChecker, SignatureVerifier, SignatureVersion,
    TaprootSpendData, VerificationFlag, VerificationFlags, operation_named, verify_script,
};

/// Every group of people is tried on each line: a thousand groups for ten names.
const MOST_NAMES: usize = 10;
const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
/// Below, CHECKLOCKTIMEVERIFY counts in blocks, and not in seconds (BIP65). It is in November 1985.
const FIRST_TIME_SECONDS: i64 = 500_000_000;
const FIRST_YEAR: i64 = 1986;

/// One line of the policy, ready to run.
pub struct Way {
    /// As it was written.
    pub line: String,
    /// The people that it asks, in the order of the line.
    pub names: Vec<String>,
    script: Vec<u8>,
}

/// Reads the policy, and tries each line with every group of people. A line that says yes when nobody signs is refused, and so are one where a
/// signature says no, and one that cannot be run: a mistake is seen the first day, and not the day that the line is needed.
pub fn read_policy(text: &str) -> Result<Vec<Way>, Box<dyn Error>> {
    let mut ways = Vec::new();
    for (number, line) in (1..).zip(text.lines().map(str::trim)) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let in_line = |error: Box<dyn Error>| format!("line {number}, {line}: {error}");
        let way = Way::of_line(line).map_err(in_line)?;
        way.groups_that_say_yes().map_err(in_line)?;
        ways.push(way);
    }
    if ways.is_empty() {
        return Err("this policy has no line that says who may say yes".into());
    }
    Ok(ways)
}

impl Way {
    fn of_line(line: &str) -> Result<Self, Box<dyn Error>> {
        let way = if line.split_whitespace().any(|word| word == "of") {
            Self::of_people(line)?
        } else {
            Self::of_script(line)?
        };
        if way.names.len() > MOST_NAMES {
            return Err(format!("{MOST_NAMES} people at most").into());
        }
        Ok(way)
    }

    /// `2 of alice bob carol and 1 of dave erin from 2027-03-01`, turned into a script.
    fn of_people(line: &str) -> Result<Self, Box<dyn Error>> {
        let mut words: Vec<&str> = line.split_whitespace().collect();
        let mut script = ScriptWriter::new();
        let mut names = Vec::new();
        if let [.., "from", day] = *words {
            script.number(seconds_at(day)?).operation("CHECKLOCKTIMEVERIFY")?.operation("DROP")?;
            words.truncate(words.len() - 2);
        }
        if words.contains(&"from") {
            return Err("write the day at the end of the line, once: 1 of alice and 1 of bob from 2027-03-01".into());
        }
        let groups: Vec<&[&str]> = words.split(|word| *word == "and").collect();
        for (place, group) in groups.iter().enumerate() {
            let [count, "of", people @ ..] = group else {
                return Err("write: 2 of alice bob carol".into());
            };
            let count: usize = match (count.parse(), people.len()) {
                (Ok(count), named) if (1..=named).contains(&count) => count,
                (Ok(count), named) if count > named => {
                    return Err(
                        format!("{count} must agree, and {named} can: name more people").into()
                    );
                }
                _ => return Err(format!("{count}: say how many must agree, 1 or more").into()),
            };
            // Each CHECKSIG leaves 1 for a good signature and 0 without one, and ADD counts them.
            for (index, name) in people.iter().enumerate() {
                if index > 0 {
                    script.operation("SWAP")?;
                }
                ask(&mut script, &mut names, name)?;
                if index > 0 {
                    script.operation("ADD")?;
                }
            }
            script.number(count.try_into()?).operation("GREATERTHANOREQUAL")?;
            if place + 1 < groups.len() {
                script.operation("VERIFY")?;
            }
        }
        Ok(Self { line: line.to_owned(), names, script: script.into_script() })
    }

    /// The words of a script, for the rules that `of` cannot say: `alice CHECKSIG SWAP bob CHECKSIG BOOLOR`. A name is always
    /// followed by CHECKSIG or CHECKSIGVERIFY: alone, it would count as a yes.
    fn of_script(line: &str) -> Result<Self, Box<dyn Error>> {
        let mut script = ScriptWriter::new();
        let mut names = Vec::new();
        let mut words = line.split_whitespace().peekable();
        while let Some(word) = words.next() {
            if word.ends_with("CHECKSEQUENCEVERIFY") {
                return Err(
                    "CHECKSEQUENCEVERIFY waits for the age of a coin, and there is none here: \
                            write a day, 1 of founder from 2027-03-01"
                        .into(),
                );
            }
            if operation_named(word).is_some() {
                script.operation(word)?;
            } else if let Ok(number) = word.parse() {
                script.number(number);
            } else {
                if !matches!(words.peek(), Some(&("CHECKSIG" | "CHECKSIGVERIFY"))) {
                    return Err(format!("write CHECKSIG after {word}, or 1 of {word}").into());
                }
                add_name(&mut names, word)?;
                script.push(word.as_bytes())?;
            }
        }
        Ok(Self { line: line.to_owned(), names, script: script.into_script() })
    }

    /// Whether the line is satisfied. `has_signed` is asked about a name, once for each person of the line.
    pub fn says_yes(
        &self,
        now_seconds: i64,
        has_signed: impl Fn(&str) -> bool,
    ) -> Result<bool, Box<dyn Error>> {
        self.run(&Names::at(now_seconds), has_signed)
    }

    fn run(
        &self,
        checker: &Names,
        has_signed: impl Fn(&str) -> bool,
    ) -> Result<bool, Box<dyn Error>> {
        // A script takes the last item first, and asks each person in the order of the line. The signature of somebody is their
        // name here: `has_signed` has verified the true one.
        let mut answers = ScriptWriter::new();
        for name in self.names.iter().rev() {
            answers.push(if has_signed(name) { name.as_bytes() } else { b"" })?;
        }
        let scripts = InputScripts {
            script_sig: &answers.into_script(),
            script_pubkey: &self.script,
            witness: &[],
        };
        // An operation that does nothing here would be read as a rule, and is refused.
        let flags = VerificationFlags::new(&[
            VerificationFlag::CheckLockTimeVerify,
            VerificationFlag::DiscourageUpgradableNops,
        ])?;
        let answer = verify_script(&SignatureVerifier::new(), &scripts, flags, checker);
        if checker.asked_times.borrow().iter().any(|time| *time < FIRST_TIME_SECONDS) {
            return Err("CHECKLOCKTIMEVERIFY wants a time, in seconds since 1970".into());
        }
        match answer {
            Ok(()) => Ok(true),
            Err(
                ScriptError::EvalFalse
                | ScriptError::Verify
                | ScriptError::CheckSigVerify
                | ScriptError::EqualVerify
                | ScriptError::NumEqualVerify
                | ScriptError::UnsatisfiedLockTime,
            ) => Ok(false),
            Err(ScriptError::OpReturn) => Err("RETURN ends it there, and it never says yes".into()),
            Err(error) => Err(error.explanation().into()),
        }
    }

    /// The smallest groups of people whose signatures are enough, once every date has come.
    pub fn groups_that_say_yes(&self) -> Result<Vec<Vec<&str>>, Box<dyn Error>> {
        let once_every_date_has_come = Names::at(i64::MAX);
        let enough = self.smallest_groups(&once_every_date_has_come)?;
        if enough.contains(&0) {
            return Err("it says yes when nobody signs".into());
        }
        if enough.is_empty() {
            return Err("it never says yes, even when everybody signs".into());
        }
        // Before a date, the script may go another way, and a signature may count for a no until then.
        for time in once_every_date_has_come.asked_times.take() {
            self.smallest_groups(&Names::at(time - 1))?;
        }
        Ok(enough.iter().map(|group| self.names_of(*group)).collect())
    }

    /// Each number is a group: its bit says whether that person is in it.
    fn smallest_groups(&self, checker: &Names) -> Result<Vec<usize>, Box<dyn Error>> {
        let mut enough: Vec<usize> = Vec::new();
        let mut groups: Vec<usize> = (0..1 << self.names.len()).collect();
        groups.sort_by_key(|group| group.count_ones());
        for group in groups {
            let is_in = |name: &str| {
                let number = self.names.iter().position(|known| known == name);
                number.is_some_and(|number| group >> number & 1 == 1)
            };
            let says_yes = self.run(checker, is_in)?;
            let smaller = enough.iter().copied().find(|smaller| smaller & group == *smaller);
            match smaller {
                None if says_yes => enough.push(group),
                // Without anybody, the line is refused for that.
                Some(smaller) if !says_yes && smaller != 0 => {
                    return Err(self.refusal_of_a_no(smaller, group & !smaller).into());
                }
                _ => {}
            }
        }
        Ok(enough)
    }

    /// Whoever asks for the yes brings the signatures, and leaves out the one that says no: nobody would know that it was there.
    fn refusal_of_a_no(&self, enough: usize, others: usize) -> String {
        let [enough, others] = [enough, others].map(|group| self.names_of(group).join(" + "));
        format!(
            "it says yes to {enough}, and no when {others} signs too. A signature can only say yes: whoever asks would take this one away"
        )
    }

    fn names_of(&self, group: usize) -> Vec<&str> {
        let people = self.names.iter().enumerate().filter(|(number, _)| group >> number & 1 == 1);
        people.map(|(_, name)| name.as_str()).collect()
    }
}

fn ask(
    script: &mut ScriptWriter,
    names: &mut Vec<String>,
    name: &str,
) -> Result<(), Box<dyn Error>> {
    add_name(names, name)?;
    script.push(name.as_bytes())?.operation("CHECKSIG")?;
    Ok(())
}

/// Somebody who is asked twice would count for two.
fn add_name(names: &mut Vec<String>, name: &str) -> Result<(), String> {
    check_name(name)?;
    if names.iter().any(|known| known == name) {
        return Err(format!("{name} is asked twice"));
    }
    names.push(name.to_owned());
    Ok(())
}

/// A name is that of a file too, and must not be a word of a policy.
pub fn check_name(name: &str) -> Result<(), String> {
    let is_word = ["of", "and", "from"].contains(&name);
    let may_follow =
        |letter: u8| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == b'-';
    let starts_well = name.starts_with(|first: char| first.is_ascii_lowercase());
    if is_word || !starts_well || !name.bytes().all(may_follow) {
        return Err(format!(
            "{name}: a name is made of small letters, digits and dashes, a letter first"
        ));
    }
    Ok(())
}

/// The first second of a day, `2027-03-01`, at Greenwich.
fn seconds_at(day: &str) -> Result<i64, String> {
    let numbers: Vec<i64> = day.split('-').map_while(|part| part.parse().ok()).collect();
    let (&[year, month, day_of_month], 10) = (numbers.as_slice(), day.len()) else {
        return Err(format!("{day}: a day is written 2027-03-01"));
    };
    if !(FIRST_YEAR..=9999).contains(&year) {
        return Err(format!("{day}: write a day from {FIRST_YEAR}-01-01 on"));
    }
    let no_such_day = || format!("{day}: there is no such day");
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let february = if is_leap { 29 } else { 28 };
    let days_of_months = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let index = usize::try_from(month - 1).map_err(|_| no_such_day())?;
    let days_of_month = *days_of_months.get(index).ok_or_else(no_such_day)?;
    if !(1..=days_of_month).contains(&day_of_month) {
        return Err(no_such_day());
    }
    let years_before = year - 1;
    let days_before_the_year =
        years_before * 365 + years_before / 4 - years_before / 100 + years_before / 400 - 719_162; // those before 1970
    let days_before_the_month: i64 = days_of_months[..index].iter().sum();
    Ok((days_before_the_year + days_before_the_month + day_of_month - 1) * SECONDS_PER_DAY)
}

/// Where a script asks whether a signature is good, it compares two names: the true signature was verified before.
struct Names {
    now_seconds: i64,
    /// The times that a line asked for. One that is the height of a block means nothing here.
    asked_times: RefCell<BTreeSet<i64>>,
}

impl Names {
    fn at(now_seconds: i64) -> Self {
        Self { now_seconds, asked_times: RefCell::default() }
    }
}

impl SignatureChecker for Names {
    fn is_valid_ecdsa_signature(
        &self,
        signature: &[u8],
        public_key: &[u8],
        _script_code: &[u8],
        _version: SignatureVersion,
    ) -> bool {
        signature == public_key
    }

    fn is_lock_time_satisfied(&self, required_lock_time: i64) -> bool {
        self.asked_times.borrow_mut().insert(required_lock_time);
        self.now_seconds >= required_lock_time
    }

    fn is_sequence_satisfied(&self, _required_sequence: i64) -> bool {
        false
    }

    fn check_schnorr_signature(
        &self,
        _signature: &[u8],
        _public_key: &[u8; 32],
        _spend: &TaprootSpendData,
    ) -> Result<(), ScriptError> {
        Err(ScriptError::SchnorrSignature)
    }
}
