//! Two versions of a program, those who use it, and somebody who took hold of the site where they fetch the updates.

use std::error::Error;

use crate::update::{Version, apply, make, random_key};

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let (ours, theirs) = (random_key()?, random_key()?);
    let (older, newer) = (version(0), version(20));
    let update = make(&older, &Version { number: 2, content: &newer }, &ours)?;
    let mut lines =
        vec![format!("a version of {} bytes, an update of {}", newer.len(), update.len())];

    let mut show = |what: &str, number: u32, content: &[u8], update: &[u8]| {
        let outcome = match apply(&Version { number, content }, update, &ours.public_key()) {
            Ok(version) if version.content == newer => "the new version, whole".to_owned(),
            Ok(_) => "another version".to_owned(),
            Err(refusal) => format!("refused, {refusal}"),
        };
        lines.push(format!("{what:<34}{outcome}"));
    };
    show("the update:", 1, &older, &update);

    let mut changed = update.clone();
    let last = changed.len() - 1;
    changed[last] ^= 1;
    show("they change one bit:", 1, &older, &changed);
    let virus = Version { number: 3, content: &b"a virus"[..] };
    show("they put a program of their own:", 1, &older, &make(&older, &virus, &theirs)?);
    show("they give the old update again:", 2, &newer, &update);
    Ok(lines)
}

/// Eight hundred kilobytes that hardly compress, as a program is, and lines that are new here and there.
pub fn version(changed_lines: usize) -> Vec<u8> {
    let numbers = (1..100_000_u64).map(|line| line.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut version: Vec<u8> = numbers.flat_map(u64::to_le_bytes).collect();
    for line in 0..changed_lines {
        let place = line * 10_007 % version.len();
        version.splice(place..place, *b"a line that is new");
    }
    version
}
