//! Who can open a vault, and when. `reading` finds every way out of its script; here, each one is taken, with the rules of the network.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cell::RefCell;
use std::collections::BTreeSet;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_script::{
    InputScripts, ScriptError, ScriptFlags, SignatureChecker, SignatureVersion, TaprootSpendData,
    VerificationFlags, verify_script,
};

use crate::answers::{Answers, Item, Stop, Test, hash_with};
use crate::reading::{Path, Reading, read};
use crate::words::{Word, words_of};

const KEY_BYTES: usize = 33;
/// Where a wait says that it counts by 512 seconds, and not in blocks (BIP68).
const WAIT_IN_TIME: i64 = 1 << 22;
const WAIT_MASK: i64 = 0xffff;
/// Below, a date is the height of a block; above, a number of seconds since 1970 (BIP65).
const FIRST_DATE_SECONDS: i64 = 500_000_000;
/// What nodes pass on: a longer script, more items or longer ones are for a miner alone.
const RELAYED_SCRIPT_BYTES: usize = 3_600;
const RELAYED_ITEMS: usize = 100;
const RELAYED_ITEM_BYTES: usize = 80;

pub struct Vault {
    script: Vec<u8>,
    words: Vec<Word>,
    answers: Answers,
    reading: Reading,
    /// The keys written in the script.
    pub keys: Vec<Vec<u8>>,
    /// The hashes written in it: who has the key, or the secret, that gives this hash?
    pub hashes: Vec<HashedItem>,
}

pub struct HashedItem {
    pub hash: Vec<u8>,
    /// What gives it, when the reader told it, or when anybody finds it.
    pub origin: Option<Vec<u8>>,
}

/// What was found: the ways that no other one makes useless.
pub struct Search {
    pub ways: Vec<Way>,
    /// What this program does not follow to the end. Nothing here means that no way is hidden.
    pub doubts: Vec<String>,
}

/// One way to spend: who has to sign, who has to tell a secret, and what must have passed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Way {
    pub signers: BTreeSet<Signer>,
    /// The hashes whose secret must be told, by their place in the vault.
    pub secrets: BTreeSet<usize>,
    pub waits: Waits,
    /// A block may hold this payment, and nodes do not pass it on: a miner has to take it.
    pub needs_a_miner: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Signer {
    Key(usize),
    /// The key that gives this hash.
    KeyOfHash(usize),
}

/// A transaction says one age for its coin and one date, each in one unit: a script that wants both units is never satisfied.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Waits {
    pub age: Option<Age>,
    pub date: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Age {
    Blocks(i64),
    /// Of 512 seconds each.
    Periods(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Date {
    Height(i64),
    /// Since 1970.
    Seconds(i64),
}

impl Vault {
    /// `told` holds keys and secrets that somebody has, for a script that knows them by their hash alone.
    pub fn new(script: Vec<u8>, told: &[Vec<u8>]) -> Result<Self, String> {
        let words = words_of(&script)?;
        let data = || words.iter().filter_map(Word::data).map(<[u8]>::to_vec);
        let answers = Answers::new(data(), told);
        let reading = read(&words, &answers);

        let mut keys = Vec::new();
        let mut hashes: Vec<HashedItem> = Vec::new();
        for data in data() {
            let asks_for_it =
                |test: &&Test| matches!(test, Test::HashesTo { hash, .. } if *hash == data);
            let tests =
                || reading.paths.iter().flat_map(|path| &path.asked).map(|asked| &asked.test);
            if let Some(Test::HashesTo { operations, hash }) = tests().find(asks_for_it) {
                if !hashes.iter().any(|item| item.hash == *hash) {
                    let origin = answers.origin(operations, hash).cloned();
                    hashes.push(HashedItem { hash: data, origin });
                }
            } else if looks_like_a_key(&data) && !keys.contains(&data) {
                keys.push(data);
            }
        }
        let is_behind = |item| hashes.iter().any(|hash| hash.origin.as_ref() == Some(item));
        if let Some(useless) = told.iter().find(|item| !is_behind(item)) {
            return Err(format!("{}: no hash of this script comes from it", hex::encode(useless)));
        }
        Ok(Self { script, words, answers, reading, keys, hashes })
    }

    /// What the address holds.
    pub fn script_hash(&self) -> [u8; 32] {
        Sha256::digest(&self.script)
    }

    /// What the script takes for a key, and is none: nobody can sign for it.
    pub fn wrong_keys(&self) -> impl Iterator<Item = &Vec<u8>> {
        self.reading.wrong_keys.iter()
    }

    /// Every way to open the vault.
    pub fn every_way(&self) -> Search {
        let mut found = BTreeSet::new();
        let not_followed = self.reading.not_followed.iter();
        let mut doubts: Vec<String> = not_followed
            .map(|name| format!("it uses {name} in a way that this program does not follow"))
            .collect();
        let mut is_unsure = false;
        for path in &self.reading.paths {
            match self.take(path) {
                Ok(way) => _ = found.insert(way),
                Err(stop) => is_unsure |= stop != Stop::Closed,
            }
        }
        if is_unsure {
            doubts
                .push("it has a way out, and this program cannot tell who may take it".to_owned());
        }
        if !self.reading.is_complete {
            doubts.push("it has more ways out than this program follows".to_owned());
        }
        let is_needed = |way: &&Way| !found.iter().any(|other| other.makes_useless(way));
        Search { ways: found.iter().filter(is_needed).cloned().collect(), doubts }
    }

    /// Gives the script what this way asks, and lets the rules of the network say whether it opens, and what it took.
    fn take(&self, path: &Path) -> Result<Way, Stop> {
        let items: Result<Vec<Vec<u8>>, Stop> =
            (0..path.given).map(|given| self.answers.item(given, &path.asked)).collect();
        let items = items?;
        let mut script = self.script.clone();
        let mut signatures = Vec::new();
        let mut secrets = Vec::new();
        for asked in path.asked.iter().filter(|asked| asked.answer) {
            let item = &items[asked.given];
            match &asked.test {
                Test::IsSignedBy(Item::Known(key)) => signatures.push((item, key)),
                Test::IsSignedBy(Item::Given(key)) => signatures.push((item, &items[*key])),
                Test::HashesTo { operations, hash } => {
                    if self.answers.public_origin(operations, hash).is_none() {
                        let place = self.hashes.iter().position(|item| item.hash == *hash);
                        secrets.push((place.ok_or(Stop::NotFollowed)?, item));
                    }
                    // Where another key or secret takes the place of the true one, its hash does too.
                    self.replace(&mut script, hash, &hash_with(operations, item));
                }
                _ => {}
            }
        }
        let signer_of = |key: &Vec<u8>| {
            // Whoever signs for a key signs for the opposite one too: the same number, behind another first byte.
            let is_the_same = |other: &Vec<u8>| other.get(1..KEY_BYTES) == key.get(1..KEY_BYTES);
            let behind_a_hash = || secrets.iter().find(|(_, secret)| is_the_same(secret));
            let written = self.keys.iter().position(is_the_same).map(Signer::Key);
            written.or_else(|| behind_a_hash().map(|(place, _)| Signer::KeyOfHash(*place)))
        };

        let witness: Vec<Vec<u8>> = items.iter().rev().cloned().chain([script]).collect();
        let (waits, needs_a_miner) = self.open(&witness, &signatures)?;
        let signers: BTreeSet<Signer> =
            signatures.iter().filter_map(|(_, key)| signer_of(key)).collect();
        // A key shown with its signature is no secret.
        let is_a_secret = |secret: &Vec<u8>| !signatures.iter().any(|(_, key)| *key == secret);
        let secrets = secrets.iter().filter(|(_, secret)| is_a_secret(secret));
        let secrets = secrets.map(|(place, _)| *place).collect();
        Ok(Way { signers, secrets, waits, needs_a_miner })
    }

    fn replace(&self, script: &mut [u8], old: &[u8], new: &[u8]) {
        for word in &self.words {
            match word {
                Word::Data { bytes, end } if bytes == old => {
                    script[end - old.len()..*end].copy_from_slice(new);
                }
                _ => {}
            }
        }
    }

    /// Spends a coin with these items, then the script. A good signature is one of the list, each with the key that made it.
    fn open(
        &self,
        witness: &[Vec<u8>],
        signatures: &[(&Vec<u8>, &Vec<u8>)],
    ) -> Result<(Waits, bool), Stop> {
        let Some((script, items)) = witness.split_last() else { return Err(Stop::Closed) };
        let program = [&[0, 32], Sha256::digest(script).as_slice()].concat();
        let scripts = InputScripts { script_sig: &[], script_pubkey: &program, witness };
        let run = |flags| {
            let payment = Payment { signatures, waits: RefCell::default() };
            verify_script(&self.answers.verifier, &scripts, flags, &payment)?;
            Ok(payment.waits.into_inner().without_zeros())
        };
        let is_relayed_size = script.len() <= RELAYED_SCRIPT_BYTES
            && items.len() <= RELAYED_ITEMS
            && items.iter().all(|item| item.len() <= RELAYED_ITEM_BYTES);
        let relayed = is_relayed_size.then(|| run(VerificationFlags::STANDARD));
        if let Some(Ok(waits)) = relayed {
            return Ok((waits, false));
        }
        match run(ScriptFlags::POST_TAPROOT.into()) {
            Ok(waits) => Ok((waits, true)),
            // Whatever the items are: the script is too long, or wants what no payment can say.
            Err(
                ScriptError::ScriptSize
                | ScriptError::PushSize
                | ScriptError::OpCount
                | ScriptError::StackSize
                | ScriptError::NegativeLockTime
                | ScriptError::UnsatisfiedLockTime,
            ) => Err(Stop::Closed),
            Err(_) => Err(Stop::NotFollowed),
        }
    }
}

impl Way {
    /// Whether everybody who can take the other way can take this one, as early.
    fn makes_useless(&self, other: &Self) -> bool {
        self != other
            && self.needs_a_miner <= other.needs_a_miner
            && self.signers.is_subset(&other.signers)
            && self.secrets.is_subset(&other.secrets)
            && self.waits.end_no_later_than(&other.waits)
    }
}

impl Waits {
    /// To wait for nothing is no wait.
    fn without_zeros(self) -> Self {
        let age = self.age.filter(|age| !matches!(age, Age::Blocks(0) | Age::Periods(0)));
        Self { age, date: self.date.filter(|date| *date != Date::Height(0)) }
    }

    /// Blocks and seconds are not compared: nobody knows which come first.
    pub fn end_no_later_than(&self, other: &Self) -> bool {
        let is_age_earlier = match (self.age, other.age) {
            (None, _) => true,
            (Some(Age::Blocks(one)), Some(Age::Blocks(other)))
            | (Some(Age::Periods(one)), Some(Age::Periods(other))) => one <= other,
            _ => false,
        };
        let is_date_earlier = match (self.date, other.date) {
            (None, _) => true,
            (Some(Date::Height(one)), Some(Date::Height(other)))
            | (Some(Date::Seconds(one)), Some(Date::Seconds(other))) => one <= other,
            _ => false,
        };
        is_age_earlier && is_date_earlier
    }
}

/// 33 bytes, the first one 2 or 3; or 65, for a key as they were before.
fn looks_like_a_key(bytes: &[u8]) -> bool {
    matches!((bytes.len(), bytes.first()), (KEY_BYTES, Some(2 | 3)) | (65, Some(4 | 6 | 7)))
}

/// Says yes to what one payment can satisfy, and writes down how long it has to wait.
struct Payment<'way> {
    /// Each with the key that made it.
    signatures: &'way [(&'way Vec<u8>, &'way Vec<u8>)],
    waits: RefCell<Waits>,
}

impl SignatureChecker for Payment<'_> {
    fn is_valid_ecdsa_signature(
        &self,
        signature: &[u8],
        public_key: &[u8],
        _script_code: &[u8],
        _version: SignatureVersion,
    ) -> bool {
        self.signatures.iter().any(|(good, key)| *good == signature && *key == public_key)
    }

    fn is_lock_time_satisfied(&self, required_lock_time: i64) -> bool {
        let date = &mut self.waits.borrow_mut().date;
        let asked = if required_lock_time < FIRST_DATE_SECONDS {
            Date::Height(required_lock_time)
        } else {
            Date::Seconds(required_lock_time)
        };
        let latest = match (*date, asked) {
            (None, asked) => asked,
            (Some(Date::Height(one)), Date::Height(other)) => Date::Height(one.max(other)),
            (Some(Date::Seconds(one)), Date::Seconds(other)) => Date::Seconds(one.max(other)),
            _ => return false,
        };
        *date = Some(latest);
        // A transaction writes its date on 32 bits.
        u32::try_from(required_lock_time).is_ok()
    }

    fn is_sequence_satisfied(&self, required_sequence: i64) -> bool {
        let age = &mut self.waits.borrow_mut().age;
        let count = required_sequence & WAIT_MASK;
        let asked = if required_sequence & WAIT_IN_TIME == 0 {
            Age::Blocks(count)
        } else {
            Age::Periods(count)
        };
        let oldest = match (*age, asked) {
            (None, asked) => asked,
            (Some(Age::Blocks(one)), Age::Blocks(other)) => Age::Blocks(one.max(other)),
            (Some(Age::Periods(one)), Age::Periods(other)) => Age::Periods(one.max(other)),
            _ => return false,
        };
        *age = Some(oldest);
        true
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
