//! The decision itself: the policy of a folder, the signatures beside a file, and what went out before.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use bitcoin2050_shrincs::PublicKey;

use crate::policy::{Way, read_policy};
use crate::release::{Copy, Release, Released, SecondTime, read_public_key, read_signature};

/// What the folder of a gate holds: the policy, and the key of each person that it names.
pub struct Gate {
    pub policy: Vec<Way>,
    keys: BTreeMap<String, PublicKey>,
}

impl Gate {
    pub fn open(folder: &str) -> Result<Self, Box<dyn Error>> {
        let folder = Path::new(folder);
        let path = folder.join("policy.txt");
        let text =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let policy = read_policy(&text).map_err(|error| format!("{}, {error}", path.display()))?;
        let mut keys = BTreeMap::new();
        for name in policy.iter().flat_map(|way| &way.names) {
            let key = read_public_key(&folder.join(format!("{name}.public")))?;
            let same = keys.iter().find(|(other, known)| *other != name && **known == key);
            if let Some((other, _)) = same {
                return Err(format!(
                    "{other}.public and {name}.public are the same key: one person would count for two"
                )
                .into());
            }
            keys.insert(name.clone(), key);
        }
        Ok(Self { policy, keys })
    }
}

/// `app.tar.12.alice.signature`
pub fn signature_file(file: &str, release: &Release, name: &str) -> String {
    format!("{file}.{}.{name}.signature", release.number)
}

/// The line that says yes, or why it is no. An error is neither: the policy or a key must be mended.
pub type Decision = Result<Result<String, String>, Box<dyn Error>>;

/// Whether this release may go out. The same one gets a second "yes": its deployment may have been cut.
pub fn decide(folder: &str, file: &str, release: &Release, now_seconds: i64) -> Decision {
    decide_and(folder, file, release, now_seconds, SecondTime::Allowed, || Ok(()))
}

/// The same. With a yes, `copy` holds the bytes that were judged.
pub fn publish(
    folder: &str,
    file: &str,
    release: &Release,
    copy: &Path,
    now_seconds: i64,
) -> Decision {
    copy_and_decide(folder, file, release, copy, now_seconds, SecondTime::Allowed)
}

/// For an order, that must be obeyed once: whoever kept it sends it again, with its true signatures, and gets a no. With a yes, obey what `copy`
/// holds. A machine that stops between the two has not obeyed: sign the order again, under a new number.
pub fn allow_once(
    folder: &str,
    file: &str,
    release: &Release,
    copy: &Path,
    now_seconds: i64,
) -> Decision {
    copy_and_decide(folder, file, release, copy, now_seconds, SecondTime::Refused)
}

fn copy_and_decide(
    folder: &str,
    file: &str,
    release: &Release,
    copy: &Path,
    now_seconds: i64,
    second_time: SecondTime,
) -> Decision {
    // Nothing is copied that nobody signed: whoever may only ask would fill the disk.
    if way_that_says_yes(folder, file, release, now_seconds)?.is_none() {
        return Ok(Err(NOBODY.to_owned()));
    }
    let (copy, sha256) = Copy::of(file, copy)?;
    // The file may have changed since: the copy is what counts.
    let release = Release { sha256, ..release.clone() };
    decide_and(folder, file, &release, now_seconds, second_time, || copy.keep())
}

pub const NOBODY: &str = "no line of the policy is satisfied";

/// With a yes, does the work of `and_then` while no other deployment decides: the copy of an older release never comes after that of a newer one.
pub fn decide_and(
    folder: &str,
    file: &str,
    release: &Release,
    now_seconds: i64,
    second_time: SecondTime,
    and_then: impl FnOnce() -> Result<(), String>,
) -> Decision {
    let Some(line) = way_that_says_yes(folder, file, release, now_seconds)? else {
        return Ok(Err(NOBODY.to_owned()));
    };
    let mut released = Released::open(&Path::new(folder).join("released.txt"))?;
    if let Some(refusal) = released.refusal_of(release, second_time) {
        return Ok(Err(refusal));
    }
    released.remember(release)?;
    and_then()?;
    Ok(Ok(line))
}

/// Every line is tried, so that one that cannot be run is seen before the day when it is needed.
fn way_that_says_yes(
    folder: &str,
    file: &str,
    release: &Release,
    now_seconds: i64,
) -> Result<Option<String>, Box<dyn Error>> {
    let gate = Gate::open(folder)?;
    let has_signed = |name: &str| {
        let signature = read_signature(&signature_file(file, release, name)).unwrap_or_default();
        gate.keys.get(name).is_some_and(|key| release.is_signed_by(key, &signature))
    };
    let mut yes = None;
    for way in &gate.policy {
        if way.says_yes(now_seconds, has_signed)? {
            yes = yes.or(Some(&way.line));
        }
    }
    Ok(yes.cloned())
}
