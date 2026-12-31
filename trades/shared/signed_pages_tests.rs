//! The binder of `signed_pages.rs`, whatever the pages say.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use bitcoin2050_shrincs::SecretKey;

use crate::keys::{make_keys, read_secret_key, structure_of_keys};
use crate::signed_pages::{Binder, Page, begin_with_key, each_page, page_file, read_page};
use crate::stage::Stage;

const OWNER: &str = "machine-1";
const CHANGED: &str = "it was changed, or was not signed by this key";

fn new_key(stage: &Stage, name: &str) -> SecretKey {
    let secret = stage.at(&format!("{name}.secret"));
    make_keys(&secret, &stage.at(&format!("{name}.public"))).unwrap();
    read_secret_key(&secret, structure_of_keys().unwrap()).unwrap()
}

/// A binder of four pages, and its key.
fn four_pages(owner: &str) -> (Stage, SecretKey, PathBuf) {
    let stage = Stage::new("signed-pages").unwrap();
    let key = new_key(&stage, "own");
    let folder = stage.at("binder");
    let mut binder = Binder::open(&folder, owner).unwrap();
    for body in ["one", "two\nlines", "", "four"] {
        binder.add(body.as_bytes(), &key).unwrap();
    }
    drop(binder);
    (stage, key, folder)
}

fn told(folder: &Path, key: &SecretKey) -> Vec<String> {
    let mut told = Vec::new();
    each_page(folder, OWNER, &key.public_key().to_bytes(), |number, page| {
        let page = page.map(|page| String::from_utf8(page.body).unwrap());
        told.push(format!("{number}: {}", page.unwrap_or_else(|why| why)));
    })
    .unwrap();
    told
}

#[test]
fn passing_pages_are_read_in_their_order() {
    let (_stage, key, folder) = four_pages(OWNER);
    assert_eq!(told(&folder, &key), ["1: one", "2: two\nlines", "3: ", "4: four"]);
}

#[test]
fn breaking_each_byte_of_a_page_counts() {
    let (_stage, key, folder) = four_pages(OWNER);
    let whole = fs::read(page_file(&folder, 2)).unwrap();
    let public = key.public_key().to_bytes();
    for place in (0..200).chain(whole.len() - 200..whole.len()) {
        let mut changed = whole.clone();
        changed[place] ^= 1;
        assert_eq!(Page::from_bytes(&changed, OWNER, &public).unwrap_err(), CHANGED, "{place}");
    }
    assert_eq!(Page::from_bytes(&whole[..whole.len() - 1], OWNER, &public).unwrap_err(), CHANGED);
    assert_eq!(Page::from_bytes(&whole[..100], OWNER, &public).unwrap_err(), "it was cut");
}

#[test]
fn breaking_a_page_in_the_place_of_another() {
    let (_stage, key, folder) = four_pages(OWNER);
    fs::copy(page_file(&folder, 1), page_file(&folder, 3)).unwrap();
    let expected = ["1: one", "2: two\nlines", "3: it is page 1 in its place", "4: four"];
    assert_eq!(told(&folder, &key), expected);
    fs::remove_file(page_file(&folder, 3)).unwrap();
    assert_eq!(told(&folder, &key)[2], "3: it is missing");
}

#[test]
fn breaking_a_page_of_another_owner_or_key() {
    let (_stage, key, folder) = four_pages("machine-2");
    assert_eq!(told(&folder, &key)[0], "1: it is of machine-2, not of machine-1");
    let (stage, _, folder) = four_pages(OWNER);
    assert_eq!(told(&folder, &new_key(&stage, "stranger"))[0], format!("1: {CHANGED}"));
}

#[test]
fn breaking_a_key_that_signed_none_of_the_pages_signs_no_other() {
    let (stage, key, folder) = four_pages(OWNER);
    let stranger = new_key(&stage, "stranger");
    let mut binder = Binder::open(&folder, OWNER).unwrap();
    let why = binder.add(b"five", &stranger).unwrap_err();
    let told_why = "this is not the key that signs here: signer.public says which one does";
    assert_eq!(why, format!("{}: {told_why}", folder.display()));
    // In a binder of before, or once this file is gone, the pages say it.
    fs::remove_file(folder.join("signer.public")).unwrap();
    let why = binder.add(b"five", &stranger).unwrap_err();
    let told_why = "this is not the key of machine-1: it signed none of the pages that are here";
    assert_eq!(why, format!("{}: {told_why}", folder.display()));
    binder.add(b"five", &key).unwrap();
    assert_eq!(told(&folder, &key)[4..], ["5: five"]);
}

/// A `cron` with the key of another shop signed every evening from the first one on, and nobody was told before the inspector came.
#[test]
fn breaking_the_first_page_asks_for_the_key_that_was_said() {
    let stage = Stage::new("signed-pages").unwrap();
    let (key, stranger) = (new_key(&stage, "own"), new_key(&stage, "stranger"));
    let folder = stage.at("binder");
    begin_with_key(&folder, &key.public_key().to_bytes()).unwrap();
    begin_with_key(&folder, &key.public_key().to_bytes()).unwrap();
    let why = "this is not the key that signs here: signer.public says which one does";
    let refusal = begin_with_key(&folder, &stranger.public_key().to_bytes()).unwrap_err();
    assert!(refusal.ends_with(why), "{refusal}");
    let mut binder = Binder::open(&folder, OWNER).unwrap();
    let refusal = binder.add(b"one", &stranger).unwrap_err();
    assert!(refusal.ends_with(why), "{refusal}");
    assert_eq!(binder.count(), 0);
    binder.add(b"one", &key).unwrap();
    assert_eq!(told(&folder, &key), ["1: one"]);
}

/// One letter of that file is damaged: the pages say whose key it is, and the next evening is signed.
#[test]
fn neutral_a_damaged_name_of_the_key_stops_nobody() {
    let (_stage, key, folder) = four_pages(OWNER);
    let signer = folder.join("signer.public");
    let mut digits = fs::read(&signer).unwrap();
    digits[7] = if digits[7] == b'0' { b'1' } else { b'0' };
    for (damaged, body) in [(b"no key\n".to_vec(), "five"), (digits, "six")] {
        fs::write(&signer, damaged).unwrap();
        Binder::open(&folder, OWNER).unwrap().add(body.as_bytes(), &key).unwrap();
    }
    assert_eq!(told(&folder, &key)[4..], ["5: five", "6: six"]);
}

#[test]
fn breaking_an_old_page_that_its_owner_writes_again() {
    let (stage, key, folder) = four_pages(OWNER);
    // The owner has the key: they can sign another second page, and the third one still holds the seal of the true one.
    let other = stage.at("other");
    let mut binder = Binder::open(&other, OWNER).unwrap();
    binder.add(b"one", &key).unwrap();
    binder.add(b"another story", &key).unwrap();
    fs::copy(page_file(&other, 2), page_file(&folder, 2)).unwrap();
    let told = told(&folder, &key);
    assert_eq!(told[1..3], ["2: another story", "3: it does not follow page 2 as it is here"]);
}

#[test]
fn breaking_two_programs_in_one_binder() {
    let (_stage, _key, folder) = four_pages(OWNER);
    let first = Binder::open(&folder, OWNER).unwrap();
    let why = Binder::open(&folder, OWNER).err().unwrap();
    assert!(why.ends_with("another program writes in it"), "{why}");
    // One that leaves soon is waited for.
    thread::scope(|scope| {
        scope.spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(first);
        });
        assert!(Binder::open(&folder, OWNER).is_ok());
    });
}

#[test]
fn neutral_a_damaged_last_page_does_not_stop_the_next_ones() {
    let (_stage, key, folder) = four_pages(OWNER);
    let last = page_file(&folder, 4);
    let mut bytes = fs::read(&last).unwrap();
    bytes[100] ^= 1;
    fs::write(&last, bytes).unwrap();
    Binder::open(&folder, OWNER).unwrap().add(b"five", &key).unwrap();
    assert_eq!(told(&folder, &key)[3..], [format!("4: {CHANGED}"), "5: five".to_owned()]);
}

/// The next page followed the damaged bytes: once the good page was back from a copy, a true page was accused for ever, before a judge or an insurer.
#[test]
fn inverse_a_last_page_that_is_mended_is_followed_by_the_next_one() {
    let (_stage, key, folder) = four_pages(OWNER);
    let last = page_file(&folder, 4);
    let good = fs::read(&last).unwrap();
    // In what is signed: in the signature, the seal would be the same.
    let place = good.windows(4).position(|letters| letters == b"four").unwrap();
    fs::write(&last, [&good[..place], &[good[place] ^ 1], &good[place + 1..]].concat()).unwrap();
    for body in ["five", "six"] {
        Binder::open(&folder, OWNER).unwrap().add(body.as_bytes(), &key).unwrap();
    }
    assert_eq!(told(&folder, &key)[3..], [&format!("4: {CHANGED}"), "5: five", "6: six"]);
    fs::write(&last, &good).unwrap();
    assert_eq!(told(&folder, &key)[3..], ["4: four", "5: five", "6: six"]);
}

/// The note of the last page speaks only when that page does not: one that is old, that somebody changed or that is gone accuses nobody.
#[test]
fn neutral_a_note_that_was_changed_moves_no_page() {
    let (_stage, key, folder) = four_pages(OWNER);
    let note = folder.join("last.seal");
    let old = fs::read_to_string(&note).unwrap();
    let another_seal = format!("6 {}\n", "0".repeat(64));
    for (left, body) in [
        (None, "five"),
        (Some(old), "six"),
        (Some(another_seal), "seven"),
        (Some(String::new()), "eight"),
    ] {
        match left {
            None => fs::remove_file(&note).unwrap(),
            Some(left) => fs::write(&note, left).unwrap(),
        }
        Binder::open(&folder, OWNER).unwrap().add(body.as_bytes(), &key).unwrap();
    }
    assert_eq!(told(&folder, &key)[4..], ["5: five", "6: six", "7: seven", "8: eight"]);
}

#[test]
fn inverse_a_page_gives_back_what_was_put_in_it() {
    let (stage, key, _) = four_pages(OWNER);
    let folder = stage.at("bytes");
    let body: Vec<u8> = (0..=255).cycle().take(10_000).collect();
    let seal = Binder::open(&folder, OWNER).unwrap().add(&body, &key).unwrap();
    let page = read_page(&folder, 1, OWNER, &key.public_key().to_bytes()).unwrap();
    assert_eq!((page.body, page.seal), (body, seal));
}

#[test]
fn derived_the_same_pages_have_the_same_seals() {
    let (stage, key, folder) = four_pages(OWNER);
    let again = stage.at("again");
    let mut binder = Binder::open(&again, OWNER).unwrap();
    for body in ["one", "two\nlines", "", "four"] {
        binder.add(body.as_bytes(), &key).unwrap();
    }
    let public = key.public_key().to_bytes();
    let seal = |folder: &PathBuf| read_page(folder, 4, OWNER, &public).unwrap().seal;
    assert_eq!(seal(&folder), seal(&again));
}
