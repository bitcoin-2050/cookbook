use core::cell::RefCell;
use std::collections::BTreeSet;

use crate::cut_flash::{CutFlash, FlashError, Wear};
use crate::key_sectors::{KeySectors, NotKept, SECTORS};
use crate::sealed::*;
use crate::simulated::Simulated;

const SECTOR_BYTES: usize = 4096;
/// The first sectors belong to somebody else.
const START: usize = 2 * SECTOR_BYTES;
const WHOLE_BYTES: usize = START + 3 * SECTOR_BYTES;
const RECORD_BYTES: usize = 288;
const RECORDS_PER_SECTOR: usize = SECTOR_BYTES / RECORD_BYTES;
/// The flash writes a word at once.
const STEPS_PER_RECORD: u32 = RECORD_BYTES as u32 / 4;

type Sectors<'flash> = KeySectors<'flash, CutFlash>;

fn flash() -> RefCell<CutFlash> {
    RefCell::new(CutFlash::new(WHOLE_BYTES / SECTOR_BYTES))
}

fn open(flash: &RefCell<CutFlash>) -> (Sectors<'_>, Option<Saved>) {
    KeySectors::open(flash, START as u32).unwrap()
}

fn first(messages_per_key: u32) -> Saved {
    let bytes: Vec<u8> = (1..=32).collect();
    let key = PairingKey::new(&bytes).unwrap();
    key.start(Direction::FromDevice, messages_per_key).unwrap()
}

/// The keys of a line, one after the other.
fn line(count: usize) -> Vec<Saved> {
    let mut sealer = Sealer::new(first(1), Nowhere);
    let mut keys = vec![first(1)];
    while keys.len() < count {
        sealer.seal(b"").unwrap();
        keys.push(sealer.saved().clone());
    }
    keys
}

fn bytes_of(saved: Option<&Saved>) -> Option<Vec<u8>> {
    saved.map(|saved| saved.to_bytes().to_vec())
}

fn holds(flash: &RefCell<CutFlash>, saved: &Saved) -> bool {
    let present_key = &saved.to_bytes()[17..][..KEY_BYTES];
    flash.borrow().bytes.windows(KEY_BYTES).any(|bytes| bytes == present_key)
}

#[test]
fn passing_the_last_key_comes_back_after_a_restart() {
    let flash = flash();
    let (mut sectors, present) = open(&flash);
    assert!(present.is_none());
    for saved in line(400) {
        sectors.write(&saved).unwrap();
        assert_eq!(bytes_of(open(&flash).1.as_ref()), bytes_of(Some(&saved)));
    }
}

#[test]
fn passing_a_cut_at_any_moment_leaves_a_whole_key_and_the_line_goes_on() {
    let keys = line(1_000);
    let flash = flash();
    let mut chance = Simulated::new(7);
    let (mut sectors, _) = open(&flash);
    sectors.write(&keys[0]).unwrap();
    let (mut written, mut cuts) = (0, 0);
    while written + 1 < keys.len() {
        flash.borrow_mut().steps_before_the_cut =
            Some(1 + chance.below(3 * STEPS_PER_RECORD + 20).cast_unsigned());
        while written + 1 < keys.len() && sectors.write(&keys[written + 1]).is_ok() {
            written += 1;
        }
        cuts += 1;
        assert!(cuts < 10 * keys.len(), "the line does not go on after the key {written}");
        flash.borrow_mut().steps_before_the_cut = None;
        let (opened, present) = open(&flash);
        let present = bytes_of(present.as_ref());
        // The key that was being written, or the one before: never an older one, and never a piece.
        let expected = [written, written + 1].into_iter().filter(|place| *place < keys.len());
        written = expected
            .rev()
            .find(|place| present == bytes_of(Some(&keys[*place])))
            .expect("neither the last key nor the one before");
        sectors = opened;
        assert!(keys[..written].iter().rev().take(3).all(|old| !holds(&flash, old)));
    }
    assert!(cuts > 500, "{cuts}");
}

#[test]
fn passing_a_cut_while_the_flash_is_put_in_order_changes_nothing() {
    let keys = line(3);
    for steps in 1..2 * STEPS_PER_RECORD {
        let flash = flash();
        let (mut sectors, _) = open(&flash);
        sectors.write(&keys[0]).unwrap();
        // The next key is there, and the power goes before the last one is wiped.
        flash.borrow_mut().steps_before_the_cut = Some(STEPS_PER_RECORD + 1);
        assert_eq!(sectors.write(&keys[1]), Err(NotKept::Flash(FlashError::NoPower)));
        flash.borrow_mut().steps_before_the_cut = Some(steps);
        let _cut_again = KeySectors::open(&flash, START as u32).is_err();
        flash.borrow_mut().steps_before_the_cut = None;
        let (mut sectors, present) = open(&flash);
        assert_eq!(bytes_of(present.as_ref()), bytes_of(Some(&keys[1])), "{steps}");
        assert!(!holds(&flash, &keys[0]));
        sectors.write(&keys[2]).unwrap();
        assert_eq!(bytes_of(open(&flash).1.as_ref()), bytes_of(Some(&keys[2])));
    }
}

#[test]
fn breaking_a_key_in_pieces_is_not_taken() {
    let keys = line(2);
    let flash = flash();
    let (mut sectors, _) = open(&flash);
    sectors.write(&keys[0]).unwrap();
    // The number of the message is there, and all its keys but the end of the last one: 64 words of 72.
    flash.borrow_mut().steps_before_the_cut = Some(65);
    assert_eq!(sectors.write(&keys[1]), Err(NotKept::Flash(FlashError::NoPower)));
    flash.borrow_mut().steps_before_the_cut = None;
    let place = START + RECORD_BYTES;
    let piece = flash.borrow().bytes[place..place + Saved::BYTES].to_vec();
    assert_eq!(piece[..256], keys[1].to_bytes()[..256]);
    assert!(Saved::from_bytes(&piece).is_ok(), "nothing in these bytes says that they are a piece");
    assert_eq!(bytes_of(open(&flash).1.as_ref()), bytes_of(Some(&keys[0])));
}

#[test]
fn breaking_a_worn_flash_is_told_before_a_message_leaves() {
    let flash = flash();
    let (sectors, _) = open(&flash);
    let mut sealer = Sealer::new(first(1), sectors);
    flash.borrow_mut().is_worn = true;
    assert_eq!(sealer.seal(b"hello"), Err(NotSealed::Kept(NotKept::WornOut)));
}

/// One of the two sectors wears out, or a part of it: the device stopped there, and so did all that it recorded.
#[test]
fn breaking_a_worn_sector_does_not_stop_the_line() {
    let keys = line(120);
    for wear in [Wear::NotErased, Wear::Dead, Wear::BitsStay, Wear::OneByteStays] {
        for (sector, since) in [(2, 0), (3, 0), (2, 5), (3, 20), (2, 40)] {
            let flash = flash();
            let mut stops = 0;
            let (mut sectors, _) = open(&flash);
            for (place, key) in keys.iter().enumerate() {
                if place == since {
                    flash.borrow_mut().wear.insert(sector, wear);
                }
                // Once, the sector that wears out may refuse to forget the last key: the device starts again, and goes on.
                if let Err(reason) = sectors.write(key) {
                    assert_eq!(reason, NotKept::Flash(FlashError::WornOut));
                    stops += 1;
                }
                let (opened, present) = open(&flash);
                let present = bytes_of(present.as_ref());
                assert_eq!(present, bytes_of(Some(key)), "{wear:?} {sector} {since}: {place}");
                sectors = opened;
            }
            assert!(stops <= u32::from(wear == Wear::Dead), "{wear:?} {sector} {since}: {stops}");
        }
    }
}

#[test]
fn breaking_a_place_outside_of_the_flash_is_refused() {
    let flash = flash();
    let opened = KeySectors::open(&flash, (WHOLE_BYTES - SECTOR_BYTES) as u32);
    assert_eq!(opened.err(), Some(FlashError::OutOfBounds));
}

#[test]
fn neutral_the_rest_of_the_flash_does_not_change() {
    let flash = flash();
    flash.borrow_mut().bytes[..START].fill(0x5A);
    flash.borrow_mut().bytes[START + 2 * SECTOR_BYTES..].fill(0xA5);
    let (mut sectors, _) = open(&flash);
    for saved in line(200) {
        sectors.write(&saved).unwrap();
    }
    let _again = open(&flash);
    assert!(flash.borrow().bytes[..START].iter().all(|byte| *byte == 0x5A));
    assert!(flash.borrow().bytes[START + 2 * SECTOR_BYTES..].iter().all(|byte| *byte == 0xA5));
}

#[test]
fn neutral_opening_a_flash_that_is_in_order_writes_nothing() {
    let flash = flash();
    let (mut sectors, _) = open(&flash);
    sectors.write(&first(1)).unwrap();
    let before = flash.borrow().bytes.clone();
    flash.borrow_mut().steps_before_the_cut = Some(0); // any write would fail
    let _again = open(&flash);
    assert_eq!(flash.borrow().bytes, before);
}

#[test]
fn inverse_a_sealer_goes_on_after_each_restart_and_never_says_a_number_twice() {
    let flash = flash();
    let (mut sectors, _) = open(&flash);
    sectors.write(&first(3)).unwrap();
    let mut opener = Opener::at_home(first(3));
    let mut chance = Simulated::new(4);
    let mut numbers = BTreeSet::new();
    for _ in 0..500 {
        let (sectors, present) = open(&flash);
        let mut sealer = Sealer::new(present.unwrap(), sectors);
        flash.borrow_mut().steps_before_the_cut =
            Some(1 + chance.below(7 * STEPS_PER_RECORD).cast_unsigned());
        while let Ok(message) = sealer.seal(b"hello") {
            assert!(numbers.insert(number_of(&message).unwrap()));
            assert_eq!(opener.open(&message).as_deref(), Ok(b"hello".as_slice()));
        }
        flash.borrow_mut().steps_before_the_cut = None;
    }
}

#[test]
fn derived_a_sector_is_erased_once_for_14_records() {
    let flash = flash();
    let (mut sectors, _) = open(&flash);
    for saved in line(10 * RECORDS_PER_SECTOR) {
        sectors.write(&saved).unwrap();
    }
    assert_eq!((flash.borrow().erased_sectors, RECORDS_PER_SECTOR, SECTORS), (10, 14, 2));
}

#[test]
fn derived_what_is_erased_or_wiped_is_no_key() {
    for byte in [0, 0xFF] {
        let flash = flash();
        flash.borrow_mut().bytes.fill(byte);
        assert!(open(&flash).1.is_none());
    }
}
