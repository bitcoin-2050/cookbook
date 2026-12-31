//! On each machine: its folder against the list that the maker signed, and the report of what is no longer as it was.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::path::Path;

use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::list::{content_of, differences, read_signed};

/// Both ends say it: another program with the same keys is not this one.
pub const PURPOSE: &str = "watch of the fleet of my-company v1";
/// A file of the folder, signed with the others: which release this is, and until when it is good.
const RELEASE: &str = "RELEASE";
const VERSION: &str = "version ";
const GOOD_UNTIL: &str = "good until ";
const DAY_MODEL: &str = "2027-08-31";
/// What a report tells at most. A folder where everything has changed needs no longer one.
const MOST_FAULTS: usize = 20;
const MOST_FAULT_BYTES: usize = 300;

/// What a machine says of itself. A line for the release, then one for each fault.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The release that is there, or nothing when its file has changed too.
    pub version: Option<u32>,
    /// `2027-09-01`.
    pub good_until: Option<String>,
    pub faults: Vec<String>,
}

impl Report {
    pub fn text(&self) -> String {
        let version = self.version.map_or("unknown".to_owned(), |version| version.to_string());
        let until = self.good_until.as_deref().unwrap_or("unknown");
        let faults: String = self.faults.iter().map(|fault| format!("{fault}\n")).collect();
        format!("{version} {until}\n{faults}")
    }

    /// From a machine that may be in other hands: nothing of it goes on a screen as it came.
    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let (version, until) = lines.next()?.split_once(' ')?;
        let faults = lines.take(MOST_FAULTS + 1).map(|fault| {
            let plain = fault.chars().map(|letter| if letter.is_control() { '?' } else { letter });
            plain.take(MOST_FAULT_BYTES).collect()
        });
        Some(Self {
            version: version.parse().ok(),
            good_until: is_a_day(until).then(|| until.to_owned()),
            faults: faults.collect(),
        })
    }
}

/// Reads the whole folder, and compares it with the signed list. `maker` is the public key that the machine was born with.
pub fn inspect(folder: &Path, signed_list: &Path, maker: &[u8]) -> Report {
    let mut report = Report::default();
    let signed = match read_signed(maker, signed_list) {
        Ok(signed) => signed,
        Err(why) => {
            report.faults.push(format!("the list: {why}"));
            return report;
        }
    };
    let found = match content_of(folder) {
        Ok(found) => found.files,
        // A link or a pipe in the folder: nobody signed that, and nothing more is read.
        Err(why) => {
            report.faults.push(why.to_string());
            return report;
        }
    };
    let differences = differences(&signed, &found);
    report.faults.extend(differences.contents.into_iter().chain(differences.rights));
    match open_to_everybody(folder) {
        Ok(names) => {
            let told = names.iter().map(|name| format!("everybody may write it: {name}"));
            report.faults.extend(told);
        }
        Err(why) => report.faults.push(format!("{}: {why}", folder.display())),
    }
    if report.faults.len() > MOST_FAULTS {
        let more = report.faults.len() - MOST_FAULTS;
        report.faults.truncate(MOST_FAULTS);
        report.faults.push(format!("and {more} more"));
    }
    // Believed only when it is the file that was signed.
    let is_as_signed = signed.get(RELEASE).is_some_and(|file| found.get(RELEASE) == Some(file));
    if is_as_signed {
        (report.version, report.good_until) = release_in(folder);
    }
    report
}

/// The files and the folders that every account of this machine may write. Nothing in them has changed yet: whoever is there tonight puts another
/// program in their place, and the machine starts it tomorrow.
#[cfg(unix)]
fn open_to_everybody(folder: &Path) -> std::io::Result<Vec<String>> {
    use std::os::unix::fs::PermissionsExt as _;
    const EVERYBODY_WRITES: u32 = 0o002;
    let (mut open, mut to_visit) = (Vec::new(), vec![(folder.to_owned(), ".".to_owned())]);
    while let Some((path, name)) = to_visit.pop() {
        let metadata = std::fs::symlink_metadata(&path)?;
        if metadata.is_symlink() {
            continue; // Linux gives every right to every link, and looks at the file that it shows
        }
        if metadata.permissions().mode() & EVERYBODY_WRITES != 0 {
            open.push(name.clone());
        }
        if metadata.is_dir() {
            for entry in std::fs::read_dir(&path)? {
                let entry = entry?;
                let inside = entry.file_name().to_string_lossy().into_owned();
                let inside = if name == "." { inside } else { format!("{name}/{inside}") };
                to_visit.push((entry.path(), inside));
            }
        }
    }
    open.sort();
    Ok(open)
}

/// Windows has no such right.
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "elsewhere, the folder may not be read")]
fn open_to_everybody(_folder: &Path) -> std::io::Result<Vec<String>> {
    Ok(Vec::new())
}

/// `2027-08-31`: in this form, the order of the letters is that of time.
fn is_a_day(text: &str) -> bool {
    let is_like = |(letter, model): (u8, u8)| {
        if model == b'-' { letter == model } else { letter.is_ascii_digit() }
    };
    text.len() == DAY_MODEL.len() && text.bytes().zip(DAY_MODEL.bytes()).all(is_like)
}

/// What the two lines of `RELEASE` say: the number of the release, and the last day when it is good.
fn release_in(folder: &Path) -> (Option<u32>, Option<String>) {
    let text = std::fs::read_to_string(folder.join(RELEASE)).unwrap_or_default();
    let (version, until) = text.split_once('\n').unwrap_or_default();
    let version = version.trim_end().strip_prefix(VERSION).and_then(|number| number.parse().ok());
    let until = until.trim_end().strip_prefix(GOOD_UNTIL).filter(|day| is_a_day(day));
    (version, until.map(str::to_owned))
}

/// Before you sign: without these two lines, every machine that has this release would be told NOT SOUND the next morning, as if somebody had been there.
pub fn check_release(folder: &Path) -> Result<(), String> {
    if let (Some(_), Some(_)) = release_in(folder) {
        return Ok(());
    }
    let file = folder.join(RELEASE);
    Err(format!(
        "{}: two lines are expected, `{VERSION}7` and `{GOOD_UNTIL}{DAY_MODEL}`, with your number and your day. Nothing is signed",
        file.display()
    ))
}

/// Tells the report, and comes back once the watch has it on its disk.
pub fn tell(mut watch: KnownPeer, report: &Report) -> Result<(), CallError> {
    watch.say("report", report.text().as_bytes())?;
    watch.hear("written")?;
    watch.hang_up().ok(); // it is written: a goodbye that is lost changes nothing
    Ok(())
}
