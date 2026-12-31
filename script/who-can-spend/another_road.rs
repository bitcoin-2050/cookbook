//! The ways out of a script, by another road. Thieves try thousands of items on scripts written at random, with the rules of the
//! network alone. What opens for them, the program must have said, or it must have said that it does not know.

use std::collections::BTreeSet;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_script::{
    InputScripts, ScriptError, ScriptFlags, SignatureChecker, SignatureVerifier, SignatureVersion,
    TaprootSpendData, VerificationFlags, verify_script,
};

use super::tests::{SECRET, key, script};
use crate::answers::{hash_with, written_as_a_signature};
use crate::vault::{Age, Date, Signer, Vault, Waits, Way};
use crate::words::{Word, words_of};

const SCRIPTS: usize = 3_000;
/// Each round starts from another item.
const ROUNDS: usize = 3;
const TRIES: usize = 100;

/// Numbers that are the same at each run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ mixed >> 31) % most as u64) as usize
    }

    fn one_of<'list>(&mut self, list: &[&'list str]) -> &'list str {
        list[self.below(list.len())]
    }
}

/// What people write in vaults, whole or in pieces.
const PIECES: [&str; 41] = [
    "k1 CHECKSIG",
    "k2 CHECKSIG",
    "k1 CHECKSIGVERIFY",
    "1 k1 k2 2 CHECKMULTISIG",
    "2 k1 k2 2 CHECKMULTISIGVERIFY",
    "CHECKSIG",
    "DUP HASH160 #1 EQUALVERIFY CHECKSIG",
    "SHA256 s EQUAL",
    "SHA256 s EQUALVERIFY",
    "HASH160 #2 EQUAL",
    "SHA256 #2 EQUAL",
    "SIZE",
    "SIZE 32 EQUALVERIFY",
    "SIZE 50 GREATERTHANOREQUAL",
    "SIZE 0NOTEQUAL",
    "10 CHECKSEQUENCEVERIFY DROP",
    "4194311 CHECKSEQUENCEVERIFY DROP",
    "100 CHECKLOCKTIMEVERIFY DROP",
    "5 EQUAL",
    "5 NUMEQUAL",
    "3 LESSTHAN",
    "2 7 WITHIN",
    "0 GREATERTHAN",
    "DUP 5 EQUAL",
    "k1 EQUALVERIFY",
    "DUP",
    "SWAP",
    "OVER",
    "ROT",
    "TUCK",
    "NIP",
    "DROP",
    "NOT",
    "BOOLAND",
    "BOOLOR",
    "ADD",
    "VERIFY",
    "IFDUP",
    "TOALTSTACK",
    "FROMALTSTACK",
    "NOP1",
];
const ENDS: [&str; 6] = ["k1 CHECKSIG", "k2 CHECKSIG", "1", "2 EQUAL", "", "SHA256 s EQUAL"];

fn some_words(dice: &mut Dice, depth: usize) -> String {
    let mut words = Vec::new();
    for _ in 0..=dice.below(3) {
        if depth > 0 && dice.below(3) == 0 {
            let open = dice.one_of(&["IF", "NOTIF"]);
            let (one, other) = (some_words(dice, depth - 1), some_words(dice, depth - 1));
            let between = if dice.below(4) == 0 { "" } else { "ELSE" };
            words.push(format!("{open} {one} {between} {other} ENDIF"));
        } else {
            words.push(dice.one_of(&PIECES).to_owned());
        }
    }
    words.push(dice.one_of(&ENDS).to_owned());
    words.join(" ")
}

struct Tries {
    dice: Dice,
    verifier: SignatureVerifier,
    items: Vec<Vec<u8>>,
    left: usize,
    /// Whether nodes would pass on what opened.
    opened: BTreeSet<bool>,
}

/// Some people who want the coin, with what they have.
struct Thieves {
    /// Their signatures are good for these.
    keys: Vec<Vec<u8>>,
    /// The secret of the script, or nothing.
    secret: Option<Vec<u8>>,
    waited: Waits,
}

impl Thieves {
    fn some(dice: &mut Dice) -> Self {
        // They have a key of their own besides.
        let mut keys = vec![key("7")];
        keys.extend(["1", "2"].into_iter().filter(|_| dice.below(2) == 0).map(key));
        let secret = (dice.below(2) == 0).then(|| SECRET.to_vec());
        let ages = [None, Some(Age::Blocks(12)), Some(Age::Periods(9))];
        let dates = [None, Some(Date::Height(500)), Some(Date::Seconds(1_700_000_000))];
        let waited = Waits { age: ages[dice.below(3)], date: dates[dice.below(3)] };
        Self { keys, secret, waited }
    }

    /// What they try, for each item that the script takes.
    fn items(&self, script: &[u8]) -> Vec<Vec<u8>> {
        let short = [&[][..], &[1], &[2], &[5], &[6], &[0], &[0x80], &[0x81], &[1, 0]];
        let long = [&[7; 32][..], &[7; 49], &[7; 50], &[7; 81], &[0; 32]];
        let mut items: Vec<Vec<u8>> = short.into_iter().chain(long).map(<[u8]>::to_vec).collect();
        items.extend([71, 40].map(|size_bytes| written_as_a_signature(b"nobody", size_bytes)));
        items.extend(self.keys.iter().map(|key| written_as_a_signature(key, 71)));
        items.extend(self.keys.iter().chain(&self.secret).cloned());
        let words = words_of(script).unwrap();
        items.extend(words.iter().filter_map(Word::data).map(<[u8]>::to_vec));
        items
    }

    /// Whether these items open the vault. If they do, whether nodes pass the payment on.
    fn open(&self, verifier: &SignatureVerifier, witness: &[Vec<u8>]) -> Result<bool, ScriptError> {
        let (script, items) = witness.split_last().unwrap();
        let program = [&[0, 32], Sha256::digest(script).as_slice()].concat();
        let scripts = InputScripts { script_sig: &[], script_pubkey: &program, witness };
        verify_script(verifier, &scripts, ScriptFlags::POST_TAPROOT.into(), self)?;
        let relayed = verify_script(verifier, &scripts, VerificationFlags::STANDARD, self);
        Ok(relayed.is_ok() && items.iter().all(|item| item.len() <= 80))
    }

    /// The last item is read first. One more is added in front each time that the script wanted one, and each is tried there.
    fn try_from(&self, witness: &mut Vec<Vec<u8>>, tries: &mut Tries) {
        if tries.left == 0 {
            return;
        }
        tries.left -= 1;
        match self.open(&tries.verifier, witness) {
            Ok(is_relayed) => _ = tries.opened.insert(is_relayed),
            Err(ScriptError::InvalidStackOperation | ScriptError::CleanStack) => {
                let first = tries.dice.below(tries.items.len());
                for index in 0..tries.items.len() {
                    let item = tries.items[(first + index) % tries.items.len()].clone();
                    witness.insert(0, item);
                    self.try_from(witness, tries);
                    witness.remove(0);
                }
            }
            Err(_) => {}
        }
    }

    fn can_take(&self, vault: &Vault, way: &Way, is_relayed: bool) -> bool {
        let gives = |place: usize, item: &Vec<u8>| {
            let hash = &vault.hashes[place].hash;
            hash_with(&["HASH160"], item) == *hash || hash_with(&["SHA256"], item) == *hash
        };
        let has_the_key = |signer: &Signer| match signer {
            Signer::Key(place) => self.keys.contains(&vault.keys[*place]),
            Signer::KeyOfHash(place) => self.keys.iter().any(|key| gives(*place, key)),
        };
        let has_the_secret =
            |place: &usize| self.keys.iter().chain(&self.secret).any(|item| gives(*place, item));
        way.signers.iter().all(has_the_key)
            && way.secrets.iter().all(has_the_secret)
            && way.waits.end_no_later_than(&self.waited)
            && !(way.needs_a_miner && is_relayed)
    }
}

impl SignatureChecker for Thieves {
    fn is_valid_ecdsa_signature(
        &self,
        signature: &[u8],
        public_key: &[u8],
        _script_code: &[u8],
        _version: SignatureVersion,
    ) -> bool {
        let is_theirs = self.keys.iter().any(|key| key == public_key);
        is_theirs && signature == written_as_a_signature(public_key, 71)
    }

    fn is_lock_time_satisfied(&self, required_lock_time: i64) -> bool {
        match self.waited.date {
            Some(Date::Height(height)) => required_lock_time <= height,
            Some(Date::Seconds(seconds)) => (500_000_000..=seconds).contains(&required_lock_time),
            None => required_lock_time == 0,
        }
    }

    fn is_sequence_satisfied(&self, required_sequence: i64) -> bool {
        match self.waited.age {
            Some(Age::Blocks(count)) => required_sequence <= count,
            Some(Age::Periods(count)) => (1 << 22..=1 << 22 | count).contains(&required_sequence),
            None => required_sequence == 0,
        }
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

#[test]
fn derived_no_way_of_a_script_written_at_random_is_hidden() {
    let verifier = SignatureVerifier::new();
    let mut tries =
        Tries { dice: Dice(1), verifier, items: vec![], left: 0, opened: BTreeSet::new() };
    let (mut opened_count, mut sure_count) = (0, 0);
    for _ in 0..SCRIPTS {
        let words = some_words(&mut tries.dice, 2);
        let script = script(&words);
        let vault = Vault::new(script.clone(), &[]).unwrap();
        let search = vault.every_way();
        sure_count += usize::from(search.doubts.is_empty());

        let thieves = Thieves::some(&mut tries.dice);
        tries.items = thieves.items(&script);
        for _ in 0..ROUNDS {
            tries.left = TRIES;
            thieves.try_from(&mut vec![script.clone()], &mut tries);
        }
        for is_relayed in std::mem::take(&mut tries.opened) {
            opened_count += 1;
            let is_said = search.ways.iter().any(|way| thieves.can_take(&vault, way, is_relayed));
            assert!(
                is_said || !search.doubts.is_empty(),
                "{words}: opened, relayed: {is_relayed}, and the program says {:?}",
                search.ways
            );
        }
    }
    // Enough of them open, and the program knows enough of them, for this to mean something.
    assert!(opened_count > SCRIPTS / 8 && sure_count > SCRIPTS / 2, "{opened_count}, {sure_count}");
}
