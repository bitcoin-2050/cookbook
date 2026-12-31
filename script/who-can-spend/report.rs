//! The answer, in words: the address of the vault, its keys, then a line for each way out.

use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::hex;

use crate::groups::{People, grouped};
use crate::vault::{Age, Date, HashedItem, Search, Signer, Vault, Waits, Way};

const SECONDS_PER_PERIOD: i64 = 512;
const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;
const SECONDS_PER_HOUR: i64 = MINUTES_PER_HOUR * SECONDS_PER_MINUTE;
const HOURS_PER_DAY: i64 = 24;
const SECONDS_PER_DAY: i64 = HOURS_PER_DAY * SECONDS_PER_HOUR;
const BLOCKS_PER_HOUR: i64 = 6;
const BLOCKS_PER_DAY: i64 = HOURS_PER_DAY * BLOCKS_PER_HOUR;

/// What to read before any money leaves, and whether the vault is one: opened by somebody, not by anybody, and wholly understood.
pub fn report(vault: &Vault) -> (String, bool) {
    let address = Destination::WitnessV0ScriptHash(vault.script_hash());
    let mut lines =
        vec![format!("vault: {}", encode_destination(&address, &AddressPrefixes::MAINNET))];
    for (number, key) in (1..).zip(&vault.keys) {
        lines.push(format!("key {number}: {}", hex::encode(key)));
    }
    for (number, HashedItem { hash, origin }) in (1..).zip(&vault.hashes) {
        let origin = origin.as_ref().map(|origin| format!(", that of {}", hex::encode(origin)));
        lines.push(format!("hash {number}: {}{}", hex::encode(hash), origin.unwrap_or_default()));
    }
    let Search { ways, doubts } = vault.every_way();
    lines.extend(grouped(&ways).iter().map(|(people, way)| in_words(people, way)));
    if ways.is_empty() && doubts.is_empty() {
        lines.push("NOBODY: what goes there is lost".to_owned());
    }
    let wrong_keys = vault.wrong_keys().map(|key| {
        let key = if key.is_empty() { "nothing".to_owned() } else { hex::encode(key) };
        format!("{key} stands where a key should, and is none: nobody can sign for it")
    });
    let doubts: Vec<String> = wrong_keys.chain(doubts).collect();
    lines.extend(doubts.iter().map(|doubt| format!("LOOK CLOSER: {doubt}")));
    let is_a_way_of_the_vault = |way: &Way| {
        let is_guarded = !way.signers.is_empty() || !way.secrets.is_empty();
        is_guarded && !way.needs_a_miner
    };
    let is_good = doubts.is_empty() && !ways.is_empty() && ways.iter().all(is_a_way_of_the_vault);
    (lines.join("\n"), is_good)
}

/// `key 1 + key 2: once the coin is 144 blocks old, about 24 hours`.
pub fn in_words(people: &People, way: &Way) -> String {
    let signers = people.iter().map(|(count, people)| {
        let names: Vec<String> = people.iter().map(name_of).collect();
        if *count == names.len() {
            return names.join(" + ");
        }
        format!("any {count} of {} ({})", names.len(), names.join(", "))
    });
    let signers = signers.filter(|signers| !signers.is_empty());
    let secrets = way.secrets.iter().map(|hash| format!("the secret of hash {}", hash + 1));
    let who: Vec<String> = signers.chain(secrets).collect();
    let who = if who.is_empty() { "ANYBODY".to_owned() } else { who.join(" + ") };
    let Waits { age, date } = way.waits;
    let when: Vec<String> =
        [age.map(age_in_words), date.map(date_in_words)].into_iter().flatten().collect();
    let when = if when.is_empty() { "at any time".to_owned() } else { when.join(" and ") };
    let how = if way.needs_a_miner { ", if a miner takes it" } else { "" };
    format!("{who}: {when}{how}")
}

fn name_of(signer: &Signer) -> String {
    match signer {
        Signer::Key(key) => format!("key {}", key + 1),
        Signer::KeyOfHash(hash) => format!("the key of hash {}", hash + 1),
    }
}

/// `once the coin is 144 blocks old, about 24 hours`.
pub fn age_in_words(age: Age) -> String {
    match age {
        Age::Blocks(count) => {
            let blocks = if count == 1 { "block" } else { "blocks" };
            let span = if count < 2 * BLOCKS_PER_DAY {
                counted((count + BLOCKS_PER_HOUR - 1) / BLOCKS_PER_HOUR, "hour")
            } else {
                counted((count + BLOCKS_PER_DAY / 2) / BLOCKS_PER_DAY, "day")
            };
            format!("once the coin is {count} {blocks} old, about {span}")
        }
        Age::Periods(count) => {
            // Never too short: who comes an hour early is refused.
            let hours = (count * SECONDS_PER_PERIOD + SECONDS_PER_HOUR - 1) / SECONDS_PER_HOUR;
            format!("once the coin is {} old", hours_in_words(hours))
        }
    }
}

/// `5 hours`, `65 days`, `65 days and 10 hours`.
fn hours_in_words(hours: i64) -> String {
    let (days, hours_left) = (hours / HOURS_PER_DAY, hours % HOURS_PER_DAY);
    if days < 2 {
        counted(hours, "hour")
    } else if hours_left == 0 {
        counted(days, "day")
    } else {
        format!("{} and {}", counted(days, "day"), counted(hours_left, "hour"))
    }
}

fn counted(count: i64, unit: &str) -> String {
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

/// `from 2027-03-01, 09:00 at Greenwich`, never too early.
pub fn date_in_words(date: Date) -> String {
    match date {
        Date::Height(height) => format!("after block {height}"),
        Date::Seconds(seconds) => {
            let minutes = (seconds + SECONDS_PER_MINUTE - 1) / SECONDS_PER_MINUTE;
            let hour = minutes / MINUTES_PER_HOUR % HOURS_PER_DAY;
            let minute = minutes % MINUTES_PER_HOUR;
            let day = day_of(minutes * SECONDS_PER_MINUTE);
            if (hour, minute) == (0, 0) {
                format!("from {day}")
            } else {
                format!("from {day}, {hour:02}:{minute:02} at Greenwich")
            }
        }
    }
}

/// The day at Greenwich, `2027-03-01`: years of 365 or 366 days are counted from 1970.
pub fn day_of(seconds: i64) -> String {
    let mut days = seconds / SECONDS_PER_DAY;
    let mut year = 1970;
    let days_in = |year: i64| {
        let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        if is_leap { 366 } else { 365 }
    };
    while days >= days_in(year) {
        days -= days_in(year);
        year += 1;
    }
    let february = days_in(year) - 337;
    let mut month = 1;
    for days_in_month in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if days < days_in_month {
            break;
        }
        days -= days_in_month;
        month += 1;
    }
    format!("{year}-{month:02}-{:02}", days + 1)
}
