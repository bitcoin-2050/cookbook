use std::collections::BTreeSet;

use bitcoin2050_primitives::{Sha256, ripemd160};
use bitcoin2050_script::{ScriptWriter, SignatureError, SignatureVerifier};

use super::*;
use crate::groups::{People, grouped};
use crate::report::{age_in_words, date_in_words, day_of, in_words};
use crate::vault::{Age, Date, Signer, Way};

/// A script from its words: `k1` to `k20` are keys, `#1` the hash of the key 1, `s` that of a secret of 32 bytes. Long ones are written
/// as they are, in hexadecimal.
pub fn script(words: &str) -> Vec<u8> {
    let mut script = ScriptWriter::new();
    for word in words.split_whitespace() {
        if let Some(number) = word.strip_prefix('k') {
            script.push(&key(number)).unwrap();
        } else if let Some(number) = word.strip_prefix('#') {
            script.push(&ripemd160(&Sha256::digest(&key(number)))).unwrap();
        } else if word == "s" {
            script.push(&Sha256::digest(SECRET)).unwrap();
        } else if word.len() >= 40 {
            script.push(&hex::decode(word).unwrap()).unwrap();
        } else if let Ok(number) = word.parse() {
            script.number(number);
        } else {
            script.operation(word).unwrap();
        }
    }
    script.into_script()
}

pub const SECRET: &[u8; 32] = b"the secret of the buyer, 32 long";

/// Points of the curve that nobody holds: what is tried until it is one starts with the number of the key.
pub fn key(number: &str) -> Vec<u8> {
    let verifier = SignatureVerifier::new();
    let is_a_key = |key: &Vec<u8>| {
        verifier.verify_ecdsa(&[0; 32], &[], key) != Err(SignatureError::MalformedPublicKey)
    };
    let number = number.parse().unwrap();
    let tries = (0..=u8::MAX).map(|last| [&[2], [number; 31].as_slice(), &[last]].concat());
    tries.into_iter().find(is_a_key).unwrap()
}

const TWO_OF_THREE: &str = "2 k1 k2 k3 3 CHECKMULTISIG";
const DIRECTORS: [&str; 3] =
    ["key 1 + key 2: at any time", "key 1 + key 3: at any time", "key 2 + key 3: at any time"];
/// Seven times 512 seconds, an hour.
const AN_HOUR: &str = "4194311";

fn ways_told(words: &str, told: &[Vec<u8>]) -> Vec<String> {
    let vault = Vault::new(script(words), told).unwrap();
    let search = vault.every_way();
    assert!(search.doubts.is_empty(), "{:?}", search.doubts);
    search.ways.iter().map(|way| in_words(&everybody_of(way), way)).collect()
}

/// Each person of the way.
fn everybody_of(way: &Way) -> People {
    vec![(way.signers.len(), way.signers.iter().copied().collect())]
}

fn said_of(words: &str) -> Vec<String> {
    let (said, _) = report(&Vault::new(script(words), &[]).unwrap());
    let said = said
        .lines()
        .filter(|line| line.contains(": at any time") || line.contains("once the coin"));
    said.map(str::to_owned).collect()
}

fn ways_of(words: &str) -> Vec<String> {
    ways_told(words, &[])
}

fn is_good(words: &str) -> bool {
    report(&Vault::new(script(words), &[]).unwrap()).1
}

#[test]
fn passing_every_way_out_of_a_vault_is_found() {
    let vault = format!("IF {TWO_OF_THREE} ELSE 4320 CHECKSEQUENCEVERIFY DROP k4 CHECKSIG ENDIF");
    let heir = "key 4: once the coin is 4320 blocks old, about 30 days";
    assert_eq!(ways_of(&vault), [&DIRECTORS[..], &[heir]].concat());
    assert!(is_good(&vault));

    let shown = read_hex(include_str!("vault.hex")).unwrap();
    let (said, is_good) = report(&Vault::new(shown, &[]).unwrap());
    assert!(is_good && said.ends_with(heir), "{said}");
}

/// The heir is known by the hash of their key: the usual form of an address, and nothing of the key is in the script.
#[test]
fn passing_an_heir_known_by_a_hash_is_not_forgotten() {
    let vault = format!(
        "IF {TWO_OF_THREE} ELSE 144 CHECKSEQUENCEVERIFY DROP DUP HASH160 #4 EQUALVERIFY CHECKSIG ENDIF"
    );
    let heir = "the key of hash 1: once the coin is 144 blocks old, about 24 hours";
    assert_eq!(ways_of(&vault), [&DIRECTORS[..], &[heir]].concat());
    // Told, or written elsewhere in the script, the key is the same one.
    assert_eq!(ways_told(&vault, &[key("4")]), [&DIRECTORS[..], &[heir]].concat());
    let owner = "IF k4 CHECKSIG ELSE DUP HASH160 #4 EQUALVERIFY CHECKSIG ENDIF";
    assert_eq!(ways_of(owner), ["key 1: at any time"]);
}

/// Blocks are not seconds. After fifteen months of blocks, or after one hour: both are said.
#[test]
fn breaking_the_two_units_of_a_wait_are_not_compared() {
    let vault = format!(
        "IF 65535 CHECKSEQUENCEVERIFY DROP k1 CHECKSIG ELSE {AN_HOUR} CHECKSEQUENCEVERIFY DROP k1 CHECKSIG ENDIF"
    );
    assert_eq!(
        ways_of(&vault),
        [
            "key 1: once the coin is 65535 blocks old, about 455 days",
            "key 1: once the coin is 1 hour old"
        ]
    );
    let dates = "IF 499999999 CHECKLOCKTIMEVERIFY DROP k1 CHECKSIG ELSE 1700000000 CHECKLOCKTIMEVERIFY DROP k1 CHECKSIG ENDIF";
    assert_eq!(
        ways_of(dates),
        ["key 1: after block 499999999", "key 1: from 2023-11-14, 22:14 at Greenwich"]
    );
}

/// A transaction has one date, a height or a time. A node refuses each of these, whatever the transaction says.
#[test]
fn breaking_a_vault_that_wants_both_units_is_opened_by_nobody() {
    for words in [
        "100 CHECKLOCKTIMEVERIFY DROP 1700000000 CHECKLOCKTIMEVERIFY DROP k1 CHECKSIG",
        &format!("10 CHECKSEQUENCEVERIFY DROP {AN_HOUR} CHECKSEQUENCEVERIFY DROP k1 CHECKSIG"),
        // A date that no transaction can write.
        "4294967296 CHECKLOCKTIMEVERIFY DROP k1 CHECKSIG",
        "3 k1 k2 2 CHECKMULTISIG",
        "k1 CHECKSIG VERIFY RETURN",
        "HASH160 SWAP k1 CHECKSIG",
        // The hash is that of another operation, 20 bytes in the place of 32.
        "SHA256 #1 EQUALVERIFY k1 CHECKSIG",
        // A DROP was forgotten.
        "1000 CHECKLOCKTIMEVERIFY k1 CHECKSIG",
    ] {
        assert_eq!(ways_of(words), [""; 0], "{words}");
        assert!(!is_good(words), "{words}");
    }
    // To wait for nothing is no wait.
    let zero = "0 CHECKLOCKTIMEVERIFY DROP 0 CHECKSEQUENCEVERIFY DROP k1 CHECKSIG";
    assert_eq!(ways_of(zero), ["key 1: at any time"]);
    let both = "100 CHECKLOCKTIMEVERIFY DROP 10 CHECKSEQUENCEVERIFY DROP k1 CHECKSIG";
    let words = "key 1: once the coin is 10 blocks old, about 2 hours and after block 100";
    assert_eq!(ways_of(both), [words]);
}

/// The mistakes that give the money away: a branch without a key, a secret whose hash was forgotten, a number to guess.
#[test]
fn breaking_a_vault_open_to_anybody_is_said() {
    let after_ten = "ANYBODY: once the coin is 10 blocks old, about 2 hours";
    for (end, expected) in [
        ("1", "ANYBODY: at any time"),
        ("2 EQUAL", "ANYBODY: at any time"),
        ("2 NUMEQUAL", "ANYBODY: at any time"),
        ("SIZE 32 EQUALVERIFY DROP 1", "ANYBODY: at any time"),
        // The hash of the secret was forgotten: any 32 bytes do.
        ("10 CHECKSEQUENCEVERIFY DROP SIZE 32 EQUALVERIFY", after_ten),
    ] {
        let vault = format!("IF {TWO_OF_THREE} ELSE {end} ENDIF");
        assert!(ways_of(&vault).iter().any(|way| way == expected), "{end}: {:?}", ways_of(&vault));
        assert!(!is_good(&vault), "{end}");
    }
}

/// What the script asks of an item may be about its size, or about a number: anybody tries all of them.
#[test]
fn breaking_an_item_of_the_right_size_or_number_is_found() {
    let relayed = "ANYBODY: at any time";
    // Nodes want 1 or nothing in front of an IF, and a block takes any number.
    let by_a_miner = "ANYBODY: at any time, if a miner takes it";
    for (words, expected) in [
        ("SIZE 50 GREATERTHANOREQUAL IF DROP 1 ELSE k1 CHECKSIG ENDIF", relayed),
        ("SIZE SWAP DROP 46 NUMEQUAL IF 1 ELSE k1 CHECKSIG ENDIF", relayed),
        ("SIZE DUP 46 EQUAL IF 2DROP 1 ELSE DROP k1 CHECKSIG ENDIF", relayed),
        ("SIZE 3 4 WITHIN NOTIF k1 CHECKSIG ELSE 5 GREATERTHAN ENDIF", relayed),
        ("SIZE 81 EQUAL IF DROP 1 ELSE k1 CHECKSIG ENDIF", by_a_miner),
        ("DUP IF 5 EQUAL ELSE DROP k1 CHECKSIG ENDIF", by_a_miner),
        // One number alone, and 5 written with one more zero.
        ("DUP 5 GREATERTHAN VERIFY 7 LESSTHAN", relayed),
        ("DUP 5 EQUAL NOT VERIFY 5 NUMEQUAL", by_a_miner),
        // A signature that is not good, in the place of nothing.
        ("SIZE 0NOTEQUAL VERIFY k1 CHECKSIG NOT", by_a_miner),
        // The hash of nothing at all, and that of a word of the script.
        ("HASH160 b472a266d0bd89c13706a4132ccfb16f7c3b9fcb EQUAL", relayed),
        ("SHA256 5 SHA256 EQUAL", relayed),
    ] {
        let (said, is_good) = report(&Vault::new(script(words), &[]).unwrap());
        assert!(said.lines().any(|line| line == expected), "{words}: {said}");
        assert!(!is_good, "{words}");
    }
}

/// The owners themselves would have to find a miner for each payment.
#[test]
fn breaking_a_vault_that_only_a_miner_opens_is_not_good() {
    assert_eq!(ways_of("NOP1 k1 CHECKSIG"), ["key 1: at any time, if a miner takes it"]);
    assert!(!is_good("NOP1 k1 CHECKSIG") && is_good("NOP k1 CHECKSIG"));
}

/// A key without its curve, by one mistyped letter, or one of another kind of address: nobody can sign for it.
#[test]
fn breaking_a_key_that_is_none_is_said() {
    let mistyped = "020000000000000000000000000000000000000000000000000000000000000005";
    let of_taproot = "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
    let old = format!("04{}", "11".repeat(64));
    for wrong in [mistyped, of_taproot, &old] {
        let doubt = format!(
            "LOOK CLOSER: {wrong} stands where a key should, and is none: nobody can sign for it"
        );
        let (said, is_good) =
            report(&Vault::new(script(&format!("{wrong} CHECKSIG")), &[]).unwrap());
        assert!(
            !is_good && said.ends_with(&format!("NOBODY: what goes there is lost\n{doubt}")),
            "{said}"
        );
        // The others open it, and the third one never will.
        let three = script(&format!("2 k1 k2 {wrong} 3 CHECKMULTISIG"));
        let (said, is_good) = report(&Vault::new(three, &[]).unwrap());
        assert!(!is_good && said.contains("\nkey 1 + key 2: at any time"), "{said}");
        assert!(said.ends_with(&doubt) && !said.contains("key 3: at"), "{said}");
    }
}

/// A key given for a hash that is not its own: the one who asks would believe that it was checked.
#[test]
fn breaking_what_is_told_must_be_behind_a_hash() {
    let vault = |told: Vec<u8>| Vault::new(script("DUP HASH160 #4 EQUALVERIFY CHECKSIG"), &[told]);
    let wrong = hex::encode(&key("5"));
    let words = format!("{wrong}: no hash of this script comes from it");
    assert_eq!(vault(key("5")).err(), Some(words));
    let (said, is_good) = report(&vault(key("4")).unwrap());
    assert!(is_good && said.contains(&format!(", that of {}\n", hex::encode(&key("4")))), "{said}");
}

/// Some words forgotten at the end, and the script leaves nothing: anybody adds the yes that the network wants, without a signature.
#[test]
fn breaking_a_vault_that_ends_without_an_answer_is_open_to_anybody() {
    for words in [
        "IF k1 CHECKSIG ENDIF",
        "NOTIF k1 CHECKSIG ENDIF",
        "k1 CHECKSIG IF k2 CHECKSIG ENDIF",
        "k1 CHECKSIG IF 2 ENDIF",
        "k1 CHECKSIG TOALTSTACK",
        // A number to find, and the script says it, further on.
        "2 GREATERTHANOREQUAL",
        "NOTIF k1 CHECKSIGVERIFY k1 CHECKSIG ELSE 2 ENDIF GREATERTHANOREQUAL",
    ] {
        assert!(ways_of(words).contains(&"ANYBODY: at any time".to_owned()), "{words}");
        assert!(!is_good(words), "{words}");
    }
}

/// The same, where the one who adds the yes had to sign before.
#[test]
fn passing_who_signed_may_add_the_answer_that_is_missing() {
    assert_eq!(ways_of("k1 CHECKSIGVERIFY"), ["key 1: at any time"]);
    let either = ["key 1: at any time", "key 2: at any time"];
    assert_eq!(ways_of("k1 CHECKSIG NOTIF k2 CHECKSIG ENDIF"), either);
}

/// `02…` and `03…` before the same number are two opposite keys, and one secret: it signs for both.
#[test]
fn breaking_two_opposite_keys_are_one_person() {
    let mut opposite = key("1");
    opposite[0] = 3;
    let words = format!("2 k1 {} 2 CHECKMULTISIG", hex::encode(&opposite));
    assert_eq!(ways_of(&words), ["key 1: at any time"]);
    let hash = hex::encode(&ripemd160(&Sha256::digest(&opposite)));
    let words = format!("k1 CHECKSIGVERIFY DUP HASH160 {hash} EQUALVERIFY CHECKSIG");
    assert_eq!(ways_told(&words, &[opposite]), ["key 1: at any time"]);
}

#[test]
fn breaking_a_script_that_nobody_can_run_is_refused() {
    let whole = script(&format!("IF {TWO_OF_THREE} ELSE k4 CHECKSIG ENDIF"));
    let words = |script: &[u8]| Vault::new(script.to_vec(), &[]).err().unwrap();
    assert_eq!(words(&whole[..60]), "the script is cut at byte 36: nobody could ever spend");
    assert_eq!(words(&whole[..105]), "an IF has no ENDIF: nobody could ever spend");
    assert_eq!(words(&script("ENDIF k1 CHECKSIG")), "an ENDIF closes nothing");
    assert_eq!(words(&script("ELSE 1")), "an ELSE belongs to no IF: nobody could ever spend");
    let refused = "it uses CAT, that no node runs: nobody could ever spend";
    assert_eq!(words(&script("1 IF k1 CHECKSIG ELSE CAT ENDIF")), refused);
    assert_eq!(words(&[0xff]), "byte 0 is no operation");
    assert_eq!(read_hex("\n"), Err("there is nothing in it".to_owned()));
    assert_eq!(read_hex("6x"), Err("character 2 is not a hexadecimal digit".to_owned()));
}

/// A signature so short takes years of work, and a secret so short an hour: whoever does it may open the vault.
#[test]
fn breaking_a_way_that_depends_on_work_is_not_called_closed() {
    for words in [
        "SIZE 60 LESSTHAN VERIFY k1 CHECKSIG",
        "SIZE 4 EQUALVERIFY SHA256 s EQUALVERIFY k1 CHECKSIG",
    ] {
        let search = Vault::new(script(words), &[]).unwrap().every_way();
        let doubt = "it has a way out, and this program cannot tell who may take it";
        assert_eq!((search.ways.len(), search.doubts), (0, vec![doubt.to_owned()]), "{words}");
    }
}

/// Puzzles that this program does not follow: it says so, and does not call the vault good.
#[test]
fn breaking_what_is_not_followed_to_the_end_is_said() {
    for (words, name) in [
        ("IF k1 CHECKSIG ELSE ADD 5 EQUAL ENDIF", "ADD"),
        ("DEPTH 3 EQUALVERIFY k1 CHECKSIG", "DEPTH"),
        // Two items that give the same hash: any item, twice.
        ("HASH160 SWAP HASH160 EQUALVERIFY k1 CHECKSIG", "EQUALVERIFY"),
        ("IF k1 CHECKSIG ELSE CHECKLOCKTIMEVERIFY ENDIF", "CHECKLOCKTIMEVERIFY"),
    ] {
        let vault = Vault::new(script(words), &[]).unwrap();
        let doubt = format!("it uses {name} in a way that this program does not follow");
        assert_eq!(vault.every_way().doubts, [doubt.as_str()], "{words}");
        let (said, is_good) = report(&vault);
        assert!(!is_good && said.contains(&format!("LOOK CLOSER: {doubt}")), "{said}");
    }
}

#[test]
fn neutral_a_way_that_needs_more_people_or_more_time_is_left_out() {
    let more_people = "IF k1 CHECKSIG ELSE k1 CHECKSIGVERIFY k2 CHECKSIG ENDIF";
    assert_eq!(ways_of(more_people), ["key 1: at any time"]);
    let day_later = "IF k1 CHECKSIG ELSE 144 CHECKSEQUENCEVERIFY DROP k1 CHECKSIG ENDIF";
    assert_eq!(ways_of(day_later), ["key 1: at any time"]);
    // One key a day later, or two at once: both count.
    let both =
        "IF k1 CHECKSIGVERIFY k2 CHECKSIG ELSE 144 CHECKSEQUENCEVERIFY DROP k1 CHECKSIG ENDIF";
    assert_eq!(
        ways_of(both),
        ["key 1: once the coin is 144 blocks old, about 24 hours", "key 1 + key 2: at any time"]
    );
}

/// Seven directors out of ten, then one less each month: a long script, of 47 operations.
#[test]
fn neutral_a_vault_that_asks_for_less_each_month_is_open() {
    let keys: String = (1..=10).map(|key| format!("k{key} ")).collect();
    let step = |month: usize| {
        let wait = format!("{} CHECKSEQUENCEVERIFY DROP", month * 4_320);
        format!("{} {} {keys} 10 CHECKMULTISIG", if month == 0 { "" } else { &wait }, 7 - month)
    };
    let words = (1..7).rev().fold(String::new(), |after, month| {
        if after.is_empty() {
            step(month)
        } else {
            format!("IF {} ELSE {after} ENDIF", step(month))
        }
    });
    let ways = ways_of(&format!("IF {} ELSE {words} ENDIF", step(0)));
    // The groups of seven, then those of six, and so on to one.
    assert_eq!(ways.len(), 120 + 210 + 252 + 210 + 120 + 45 + 10);
    let first = "key 1: once the coin is 25920 blocks old, about 180 days";
    assert!(ways.iter().any(|way| way == first), "{ways:?}");
}

/// The same rule in three forms: a count of signatures, CHECKMULTISIG, and signatures that are added up.
#[test]
fn neutral_the_form_of_the_script_does_not_count() {
    let added = "k1 CHECKSIG SWAP k2 CHECKSIG ADD SWAP k3 CHECKSIG ADD 2 NUMEQUAL";
    let verified = "2 k1 k2 k3 3 CHECKMULTISIGVERIFY 1";
    for words in [TWO_OF_THREE, added, verified] {
        assert_eq!(ways_of(words), DIRECTORS, "{words}");
    }
}

/// A payment against a secret, as Lightning makes them: with the secret for one, after a date for the other.
#[test]
fn inverse_who_knows_the_secret_has_a_way_too() {
    let payment = "IF SIZE 32 EQUALVERIFY SHA256 s EQUALVERIFY k1 CHECKSIG ELSE 900000 CHECKLOCKTIMEVERIFY DROP k2 CHECKSIG ENDIF";
    let expected = ["key 1 + the secret of hash 1: at any time", "key 2: after block 900000"];
    assert_eq!(ways_of(payment), expected);
    assert_eq!(ways_told(payment, &[SECRET.to_vec()]), expected);
    // A key that somebody shows, and does not sign with: nodes pass it on, as long as it is a key.
    let shown = "DUP HASH160 #1 EQUALVERIFY CHECKSIG NOT";
    assert_eq!(ways_of(shown), ["the secret of hash 1: at any time"]);
    // Without its size and without a key, the hash may be that of anything.
    assert_eq!(ways_of("SHA256 s EQUAL"), ["the secret of hash 1: at any time"]);
}

#[test]
fn derived_the_address_is_that_of_the_script() {
    // The example of BIP 173: the script is a key and CHECKSIG.
    let example = "210279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798ac";
    let (said, _) = report(&Vault::new(read_hex(example).unwrap(), &[]).unwrap());
    let address = "bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3";
    assert!(said.starts_with(&format!("vault: {address}\nkey 1: 0279be")), "{said}");
}

#[test]
fn derived_a_day_is_written_as_everybody_does() {
    for (seconds, day) in [
        (500_000_000, "1985-11-05"),
        (951_782_400, "2000-02-29"),
        (951_868_799, "2000-02-29"),
        (951_868_800, "2000-03-01"),
        (1_803_859_200, "2027-03-01"),
        (1_798_761_599, "2026-12-31"),
        (4_294_967_295, "2106-02-07"),
    ] {
        assert_eq!(day_of(seconds), day);
    }
}

/// An age of 65 days and ten hours was said to be 65 days, and a date at three in the afternoon the whole day: who came that morning was refused.
#[test]
fn breaking_a_wait_is_never_said_shorter_than_it_is() {
    for (age, said) in [
        (Age::Periods(1), "once the coin is 1 hour old"),
        (Age::Periods(168), "once the coin is 24 hours old"),
        (Age::Periods(338), "once the coin is 2 days and 1 hour old"),
        (Age::Periods(675), "once the coin is 4 days old"),
        (Age::Periods(11_037), "once the coin is 65 days and 10 hours old"),
        (Age::Blocks(4_320), "once the coin is 4320 blocks old, about 30 days"),
    ] {
        assert_eq!(age_in_words(age), said);
    }
    for (seconds, said) in [
        (1_803_859_200, "from 2027-03-01"),
        (1_803_859_201, "from 2027-03-01, 00:01 at Greenwich"),
        (1_803_913_200, "from 2027-03-01, 15:00 at Greenwich"),
        (1_803_945_599, "from 2027-03-02"),
    ] {
        assert_eq!(date_in_words(Date::Seconds(seconds)), said);
    }
}

/// Eight people out of sixteen were 12,870 lines, that nobody reads aloud.
#[test]
fn passing_a_large_group_is_one_line() {
    let keys = |numbers: std::ops::RangeInclusive<u8>| {
        numbers.map(|key| format!("k{key} ")).collect::<String>()
    };
    let names = |numbers: std::ops::RangeInclusive<u8>| {
        numbers.map(|key| format!("key {key}")).collect::<Vec<_>>().join(", ")
    };
    let sixteen = format!("8 {} 16 CHECKMULTISIG", keys(1..=16));
    assert_eq!(said_of(&sixteen), [format!("any 8 of 16 ({}): at any time", names(1..=16))]);
    // The president, and two kinds of people; or, a month later, the people of the first kind alone.
    let kinds = format!(
        "IF k1 CHECKSIGVERIFY 2 {} 6 CHECKMULTISIGVERIFY 1 {} 3 CHECKMULTISIG \
         ELSE 4320 CHECKSEQUENCEVERIFY DROP 3 {} 6 CHECKMULTISIG ENDIF",
        keys(2..=7),
        keys(8..=10),
        keys(2..=7)
    );
    let first = names(2..=7);
    let expected = [
        format!("key 1 + any 2 of 6 ({first}) + any 1 of 3 ({}): at any time", names(8..=10)),
        format!("any 3 of 6 ({first}): once the coin is 4320 blocks old, about 30 days"),
    ];
    assert_eq!(said_of(&kinds), expected);
}

/// What the lines say, written in full again, is every way and nothing more: people who are not of one kind are never put together.
#[test]
fn inverse_the_lines_of_groups_hold_every_way_and_no_other() {
    let mut seed = 7_u64;
    let mut draw = |most: u64| {
        seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (seed >> 33) % most
    };
    let set_of = |bits: u32| -> BTreeSet<Signer> {
        (0..7).filter(|person| bits >> person & 1 == 1).map(Signer::Key).collect()
    };
    let mut lines = 0;
    for turn in 0..300 {
        // Seven people of two kinds, and what is asked of each kind: every set that has as many of both. Then, one time out of two, one set
        // more or less, so that the kinds are not what they seem.
        let kind = draw(128) as u32;
        let asked = [draw(256), draw(256), draw(256)];
        let is_asked = |bits: u32| {
            let (one, other) = ((bits & kind).count_ones(), (bits & !kind).count_ones());
            asked.iter().any(|asked| *asked == u64::from(one * 8 + other))
                || (bits.count_ones() == 3 && turn % 3 == 0)
        };
        let mut sets: BTreeSet<_> = (0..128).filter(|bits| is_asked(*bits)).map(set_of).collect();
        let odd = set_of(draw(128) as u32);
        if turn % 2 == 0 && !sets.remove(&odd) {
            sets.insert(odd);
        }
        let ways: Vec<Way> =
            sets.iter().map(|set| Way { signers: set.clone(), ..Way::default() }).collect();
        let groups = grouped(&ways);
        lines += groups.len();
        let is_said = |set: &BTreeSet<Signer>| {
            groups.iter().any(|(people, _)| {
                let there =
                    |kind: &Vec<Signer>| kind.iter().filter(|who| set.contains(who)).count();
                people.iter().all(|(count, kind)| *count == there(kind))
                    && people.iter().map(|(count, _)| count).sum::<usize>() == set.len()
            })
        };
        let said: BTreeSet<_> = (0..128).map(set_of).filter(is_said).collect();
        assert_eq!(said, sets, "turn {turn}");
    }
    assert!(lines < 5_000, "{lines}");
}

/// Eight directors out of ten: 45 groups of eight, all found. Twenty keys are too many, and then the program does not say that nobody can.
#[test]
fn derived_large_groups_are_found_and_too_large_ones_are_said() {
    let keys = |count: u8| (1..=count).map(|key| format!("k{key} ")).collect::<String>();
    let ways = ways_of(&format!("8 {} 10 CHECKMULTISIG", keys(10)));
    assert_eq!(ways.len(), 45);
    assert!(ways.iter().all(|way| way.matches("key ").count() == 8), "{ways:?}");

    let twenty = script(&format!("10 {} 20 CHECKMULTISIG", keys(20)));
    let (said, is_good) = report(&Vault::new(twenty, &[]).unwrap());
    assert!(!is_good && !said.contains("NOBODY"), "{said}");
    assert!(said.ends_with("LOOK CLOSER: it has more ways out than this program follows"));
}
