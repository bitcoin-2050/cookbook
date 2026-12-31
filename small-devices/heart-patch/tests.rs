use std::cell::RefCell;
use std::collections::BTreeMap;

use super::*;
use cut_flash::{CutFlash, FlashError, Wear};
use device::NotHeard;
use sealed::Refusal;

/// A store of four packets.
#[derive(Default)]
struct SmallStore([Option<(u32, bool, Vec<u8>)>; 4]);

impl Store for SmallStore {
    type Error = &'static str;

    fn packets(&self) -> u32 {
        4
    }

    fn packet_bytes(&self) -> usize {
        4_080
    }

    fn write(&mut self, place: u32, number: u32, packet: &[u8]) -> Result<(), &'static str> {
        *self.0.get_mut(place as usize).ok_or("no such place")? =
            Some((number, false, packet.to_vec()));
        Ok(())
    }

    fn read(&self, place: u32) -> Result<Vec<u8>, &'static str> {
        let packet = self.0.get(place as usize).ok_or("no such place")?;
        Ok(packet.as_ref().map(|(_, _, packet)| packet.clone()).unwrap_or_default())
    }

    fn mark_received(&mut self, place: u32) -> Result<(), &'static str> {
        let packet = self.0.get_mut(place as usize).ok_or("no such place")?;
        packet.as_mut().ok_or("no packet there")?.1 = true;
        Ok(())
    }

    fn mark_worn_out(&mut self, _: u32) -> Result<(), &'static str> {
        Err("this one never wears out")
    }

    fn find(&self, place: u32) -> Result<Found, &'static str> {
        let packet = self.0.get(place as usize).ok_or("no such place")?;
        Ok(packet.as_ref().map_or(Found::Nothing, |(number, is_received, _)| Found::Packet {
            number: *number,
            is_received: *is_received,
        }))
    }
}

/// The power of a patch is cut, and is back: what its flash holds is all that it knows.
fn restarted<S: Store<Error: std::fmt::Debug>>(
    patch: Patch<S, Flash>,
    flash: &Flash,
) -> Patch<S, Flash> {
    Patch::new(patch.store, Sealer::new(flash.saved(), flash.clone())).unwrap()
}

fn small_patch(key: &PairingKey) -> Patch<SmallStore, Flash> {
    let first = first_key(key).unwrap();
    let sealer = Sealer::new(first.clone(), Flash::new(first));
    Patch::new(SmallStore::default(), sealer).unwrap()
}

fn first_opened(key: &PairingKey, kept: &Flash) -> Phone<Flash> {
    let mark = mark_of(key).unwrap();
    opened(mark, kept, Heart::of(mark)).unwrap()
}

fn measures_of(phone: &Phone<Flash>) -> Vec<i16> {
    measures_in(&phone.heart().packets)
}

fn measures_in(packets: &BTreeMap<u32, Packet>) -> Vec<i16> {
    packets.values().flat_map(|packet| &packet.measures).copied().collect()
}

fn refusal_of(phone: &mut Phone<Flash>, packet: &[u8]) -> Refusal {
    *phone.receive(packet).unwrap_err().downcast().unwrap()
}

/// Sends all that waits, over a radio that loses nothing.
fn send_all<S: Store<Error: std::fmt::Debug>, K: sealed::Kept>(
    patch: &mut Patch<S, K>,
    phone: &mut Phone<Flash>,
) {
    while let Some(packet) = patch.to_send().unwrap() {
        patch.hear(&phone.receive(&packet).unwrap()).unwrap();
    }
}

#[test]
fn passing_ten_seconds_take_a_third_of_their_room() {
    let heart = heart(1, 2 * MEASURES_PER_PACKET);
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    for measures in heart.chunks(MEASURES_PER_PACKET) {
        patch.add(measures).unwrap();
        assert!(patch.to_send().unwrap().unwrap().len() * 3 < MEASURES_PER_PACKET * 2);
        send_all(&mut patch, &mut phone);
    }
    assert_eq!(measures_of(&phone), heart);
}

#[test]
fn breaking_one_wrong_bit_anywhere_is_refused_without_an_answer() {
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    let heart = heart(1, 200);
    patch.add(&heart).unwrap();
    let packet = patch.to_send().unwrap().unwrap();
    for place in 0..packet.len() {
        let mut damaged = packet.clone();
        damaged[place] ^= 1;
        assert_eq!(refusal_of(&mut phone, &damaged), Refusal::WrongSeal, "at {place}");
    }
    send_all(&mut patch, &mut phone);
    assert_eq!(measures_of(&phone), heart);
}

#[test]
fn breaking_the_answer_of_a_stranger_does_not_make_the_patch_forget() {
    let (mut patch, _) = paired(&pairing_key().unwrap()).unwrap();
    let (mut other_patch, mut other_phone) = paired(&pairing_key().unwrap()).unwrap();
    for patch in [&mut patch, &mut other_patch] {
        patch.add(&[1, 2, 3]).unwrap();
    }
    let packet = patch.to_send().unwrap();
    let answer = other_phone.receive(&other_patch.to_send().unwrap().unwrap()).unwrap();
    // The receipt of another phone, what the patch said, its first bytes, and nothing.
    let said = packet.as_deref().unwrap();
    for answer in [&answer[..], said, &said[..16], &[0; 16], b""] {
        assert_eq!(patch.hear(answer), Err(NotHeard::NoReceipt));
    }
    assert_eq!(patch.to_send().unwrap(), packet);
}

#[test]
fn breaking_a_stolen_patch_opens_nothing_even_of_what_waits() {
    let (mut patch, _) = paired(&pairing_key().unwrap()).unwrap();
    let mut packets = Vec::new();
    for measures in heart(1, 1_000).chunks(100) {
        patch.add(measures).unwrap();
        packets.push(patch.sealed_packets().last().unwrap().clone());
    }
    let mut thief = Archive::new(patch.memory().clone());
    assert!(packets.iter().all(|packet| thief.open(packet) == Err(Refusal::WrongSeal)));
}

#[test]
fn breaking_a_full_chip_refuses_and_keeps_what_it_has() {
    let heart = heart(1, 500);
    let key = pairing_key().unwrap();
    let (mut patch, (_, mut phone)) = (small_patch(&key), paired(&key).unwrap());
    for measures in heart.chunks(100).take(4) {
        patch.add(measures).unwrap();
    }
    assert_eq!(patch.add(&heart[400..]), Err(NotKept::NoRoom));
    send_all(&mut patch, &mut phone);
    assert_eq!(measures_of(&phone), &heart[..400]);
    patch.add(&heart[400..]).unwrap();
}

#[test]
fn neutral_a_packet_that_comes_twice_is_taken_once_and_answered_twice() {
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    patch.add(&[1, 2, 3]).unwrap();
    let packet = patch.to_send().unwrap().unwrap();
    let _lost = phone.receive(&packet).unwrap();
    let answer = phone.receive(&packet).unwrap();
    assert_eq!(measures_of(&phone), [1, 2, 3]);
    patch.hear(&answer).unwrap();
    assert_eq!(patch.to_send().unwrap(), None);
}

/// Somebody drowns the answers in noise for three hours: the patch keeps all, and hears the first true one after that.
#[test]
fn neutral_a_thousand_answers_lost_in_a_row_end_nothing() {
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    patch.add(&[1, 2, 3]).unwrap();
    let packet = patch.to_send().unwrap().unwrap();
    for _ in 0..1_000 {
        phone.receive(&packet).unwrap();
    }
    send_all(&mut patch, &mut phone);
    assert_eq!(measures_of(&phone), [1, 2, 3]);
}

/// Twenty bytes that anybody can make, with a number that came already: the phone says nothing, and the patch still hears it after that. The last
/// true packet, sent again by somebody who recorded it, gets the same receipt, and nothing moves.
#[test]
fn breaking_a_stranger_without_a_key_gets_no_answer_and_uses_nothing_up() {
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    patch.add(&[1, 2, 3]).unwrap();
    let packet = patch.to_send().unwrap().unwrap();
    let receipt = phone.receive(&packet).unwrap();
    patch.hear(&receipt).unwrap();
    for _ in 0..70_000 {
        assert_eq!(refusal_of(&mut phone, &[0; 20]), Refusal::AlreadySeen);
        assert_eq!(phone.receive(&packet).unwrap(), receipt);
    }
    patch.add(&[4]).unwrap();
    send_all(&mut patch, &mut phone);
    assert_eq!(measures_of(&phone), [1, 2, 3, 4]);
}

/// An electrode that comes off measures noise, and noise does not get smaller: ten seconds of it take more than a sector of the chip.
#[test]
fn passing_noise_goes_in_two_packets() {
    let mut chance = Simulated::new(1);
    let noise: Vec<i16> = (0..MEASURES_PER_PACKET).map(|_| chance.below(4_096) as i16).collect();
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    for _ in 0..2 {
        patch.add(&noise).unwrap();
    }
    assert_eq!(patch.sealed_packets().count(), 4);
    assert!(patch.sealed_packets().all(|packet| packet.len() <= Chip::default().packet_bytes()));
    send_all(&mut patch, &mut phone);
    assert_eq!(measures_of(&phone), [noise.clone(), noise].concat());
}

/// Ten minutes of noise take 120 numbers. For whoever counts ten seconds for each number, what the heart did at the minute 50 was at the minute 60.
#[test]
fn breaking_the_time_of_a_packet_is_true_after_noise() {
    let mut chance = Simulated::new(1);
    let calm = heart(1, MEASURES_PER_PACKET);
    let noise: Vec<i16> = (0..MEASURES_PER_PACKET).map(|_| chance.below(4_096) as i16).collect();
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    for ten_seconds in 0..300 {
        patch.add(if ten_seconds < 60 { &noise } else { &calm }).unwrap();
        send_all(&mut patch, &mut phone);
    }
    let (number, last) = phone.heart().packets.last_key_value().unwrap();
    assert_eq!((*number, last.began()), (359, Duration::from_secs(2_990)));
    assert_eq!(phone.heart().packets[&1].began(), Duration::from_secs(5));
    assert_eq!(phone.holes(), []);
}

/// Four channels that measure faster, one of them unplugged: a flat line took 41 bytes, that the phone refused at each try, and nothing passed behind it.
#[test]
fn breaking_a_packet_that_the_phone_would_not_open_does_not_leave() {
    for count in [65_520, 65_532, 300_000] {
        let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
        let flat = vec![7; count];
        patch.add(&flat).unwrap();
        patch.add(&[8]).unwrap();
        send_all(&mut patch, &mut phone);
        assert!(measures_of(&phone) == [flat, vec![8]].concat(), "{count}");
    }
}

/// The disk of the phone is full: there is no receipt, and the same packet is taken once there is room.
#[test]
fn breaking_a_file_that_refuses_keeps_the_packet_on_the_patch() {
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    let mut file = Vec::new();
    for measure in 0..3 {
        patch.add(&[measure]).unwrap();
        let packet = patch.to_send().unwrap().unwrap();
        for _ in 0..2 {
            let refused = phone.receive_in_file(&packet, |_, _| Err("no room".into()));
            assert_eq!(refused.unwrap_err().to_string(), "no room");
        }
        let write = |number: u32, packet: &Packet| {
            file.push((number, packet.began(), packet.measures.clone()));
            Ok(())
        };
        patch.hear(&phone.receive_in_file(&packet, write).unwrap()).unwrap();
        // It did not hear the receipt: the measures are written once.
        phone.receive_in_file(&packet, |_, _| Err("again".into())).unwrap();
    }
    let expected = [(0, 0, 0), (1, 4, 1), (2, 8, 2)];
    let expected = expected
        .map(|(number, began, measure)| (number, Duration::from_millis(began), vec![measure]));
    assert_eq!(file, expected);
    assert_eq!((phone.missing(), phone.holes(), measures_of(&phone)), (0, vec![], vec![]));
}

/// The application is closed when the receipt has left, before it wrote its heart: the measures were in its file, and it told the doctor of a hole.
#[test]
fn derived_an_application_closed_after_a_receipt_tells_no_false_hole() {
    let key = pairing_key().unwrap();
    let (mark, kept) = (mark_of(&key).unwrap(), Flash::new(first_key(&key).unwrap()));
    let mut patch = paired(&key).unwrap().0;
    let mut rows = BTreeMap::new();
    for measure in 0..6 {
        patch.add(&[measure]).unwrap();
        // A heart of its own from the rows, and no receipt: `kept` has the last one.
        let packets = rows.clone();
        let mut phone = opened(mark, &kept, Heart { packets, ..Heart::of(mark) }).unwrap();
        let packet = patch.to_send().unwrap().unwrap();
        let write = |number: u32, packet: &Packet| {
            rows.insert(number, packet.clone());
            Ok(())
        };
        let receipt = phone.receive_in_file(&packet, write).unwrap();
        let packets = rows.clone();
        let mut phone = opened(mark, &kept, Heart { packets, ..Heart::of(mark) }).unwrap();
        assert_eq!(phone.receive_in_file(&packet, |_, _| Err("again".into())).unwrap(), receipt);
        assert_eq!((phone.missing(), phone.holes()), (0, vec![]));
        patch.hear(&receipt).unwrap();
    }
    assert_eq!(measures_in(&rows), [0, 1, 2, 3, 4, 5]);
}

/// At home a small computer takes the place of the phone, with its files beside the pairing key, and starts again after each packet.
#[test]
fn passing_a_computer_takes_the_place_of_the_phone() {
    use key_files::{KeptLine, make_folder, new_key};
    let folder = std::env::temp_dir().join(format!("heart-patch-{}", std::process::id()));
    make_folder(&folder).unwrap();
    let key_file = folder.join("patch.key");
    let key = new_key(&key_file).unwrap();
    let mark = mark_of(&key).unwrap();
    let mut patch = started(Chip::default(), &Flash::new(first_key(&key).unwrap())).unwrap();
    let mut heart = Heart::of(mark);
    for measure in 0..5 {
        let line = KeptLine::beside(&key_file, Direction::FromDevice, MESSAGES_PER_KEY);
        let (saved, kept) = line.unwrap();
        let mut phone = Phone::new(mark, saved, kept, heart).unwrap();
        patch.add(&[measure]).unwrap();
        patch.hear(&phone.receive(&patch.to_send().unwrap().unwrap()).unwrap()).unwrap();
        heart = phone.heart().clone();
    }
    let measures = heart.packets.values().flat_map(|packet| &packet.measures);
    assert!(measures.eq(&[0, 1, 2, 3, 4]));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Two hearts are on the page: this one is as most are, and packs less well.
#[test]
fn derived_an_ordinary_heart_takes_two_fifths_of_its_room() {
    let heart = ordinary_heart(1, HEART_TO_WEIGH);
    assert_eq!(heart.len(), HEART_TO_WEIGH);
    assert!(heart.iter().all(|measure| (0..4_096).contains(measure)));
    assert!(sealed_bytes_of(&heart).unwrap() * 5 < MEASURES_PER_PACKET * 2 * 2);
}

/// The application is closed by the system at each moment, before or after its receipt left, and starts again from its two files.
#[test]
fn inverse_an_application_that_starts_again_goes_on() {
    let heart = heart(1, 3_000);
    let key = pairing_key().unwrap();
    let kept = Flash::new(first_key(&key).unwrap());
    let (mut patch, mut phone) = (paired(&key).unwrap().0, first_opened(&key, &kept));
    for (place, measures) in heart.chunks(100).enumerate() {
        patch.add(measures).unwrap();
        if place % 3 > 0 {
            let packet = patch.to_send().unwrap().unwrap();
            let _lost = phone.receive(&packet).unwrap();
            phone = opened(mark_of(&key).unwrap(), &kept, phone.heart().clone()).unwrap();
        }
        send_all(&mut patch, &mut phone);
    }
    assert_eq!((measures_of(&phone), phone.missing()), (heart, 0));
}

/// The patch is changed after a week, and the new one is paired under the name of the old one. Its first packets have the numbers of those of
/// last week.
#[test]
fn breaking_a_new_patch_does_not_write_over_the_heart_of_the_old_one() {
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    for measure in 0..3 {
        patch.add(&[measure]).unwrap();
        send_all(&mut patch, &mut phone);
    }
    let heart = phone.heart().clone();
    let new_key = pairing_key().unwrap();
    let (mark, new_patch) = (mark_of(&new_key).unwrap(), Flash::new(first_key(&new_key).unwrap()));
    assert_eq!(opened(mark, &new_patch, heart.clone()).err(), Some(OtherPatch));
    assert!(opened(mark, &new_patch, Heart::of(mark)).is_ok());

    // The same once the new patch has spoken for longer than the old one: a heart of three packets passed for one of its own.
    let mut phone = opened(mark, &new_patch, Heart::of(mark)).unwrap();
    let mut patch = paired(&new_key).unwrap().0;
    for measure in 0..9 {
        patch.add(&[measure]).unwrap();
        send_all(&mut patch, &mut phone);
    }
    assert_eq!(opened(mark, &new_patch, heart).err(), Some(OtherPatch));
}

/// The application is closed just after it wrote the measures, and before it wrote that they came.
#[test]
fn neutral_a_heart_that_is_ahead_of_its_key_is_still_its_own() {
    let key = pairing_key().unwrap();
    let kept = Flash::new(first_key(&key).unwrap());
    let (mut patch, mut phone) = (paired(&key).unwrap().0, first_opened(&key, &kept));
    for measure in 0..5 {
        patch.add(&[measure]).unwrap();
        let before = Flash::new(phone.kept.saved());
        phone.receive(&patch.to_send().unwrap().unwrap()).unwrap();
        phone = opened(mark_of(&key).unwrap(), &before, phone.heart().clone()).unwrap();
        send_all(&mut patch, &mut phone);
    }
    assert_eq!(measures_of(&phone), [0, 1, 2, 3, 4]);
}

/// Another telephone, that has the key and nothing else: it says what it does not have.
#[test]
fn inverse_a_new_phone_takes_the_rest_and_says_what_is_missing() {
    let key = pairing_key().unwrap();
    let (mut patch, mut phone) = paired(&key).unwrap();
    for measure in 0..5 {
        patch.add(&[measure]).unwrap();
        send_all(&mut patch, &mut phone);
    }
    let (_, mut new_phone) = paired(&key).unwrap();
    patch.add(&[5]).unwrap();
    send_all(&mut patch, &mut new_phone);
    assert_eq!((measures_of(&new_phone), new_phone.missing()), (vec![5], 5));
}

#[test]
fn inverse_the_chip_is_used_again_once_the_phone_has_the_packets() {
    let heart = heart(1, 5_000);
    let key = pairing_key().unwrap();
    let (mut patch, (_, mut phone)) = (small_patch(&key), paired(&key).unwrap());
    for measures in heart.chunks(100) {
        patch.add(measures).unwrap();
        send_all(&mut patch, &mut phone);
    }
    assert_eq!(measures_of(&phone), heart);
}

#[test]
fn inverse_after_a_cut_of_power_the_patch_goes_on_with_what_the_chip_holds() {
    let heart = heart(1, 1_200);
    let key = pairing_key().unwrap();
    let (_, mut phone) = paired(&key).unwrap();
    let start = first_key(&key).unwrap();
    let flash = Flash::new(start.clone());
    let sealer = Sealer::new(start, flash.clone());
    let mut patch = Patch::new(SmallStore::default(), sealer).unwrap();
    for (place, measures) in heart.chunks(100).enumerate() {
        patch.add(measures).unwrap();
        patch = restarted(patch, &flash);
        // Three packets wait at most, and the chip is used again.
        if place % 3 == 2 {
            send_all(&mut patch, &mut phone);
            patch = restarted(patch, &flash);
        }
    }
    assert_eq!(measures_of(&phone), heart);
    assert_eq!(patch.to_send().unwrap(), None);
}

#[test]
fn derived_a_receipt_is_for_its_packet_alone() {
    let (mut patch, mut phone) = paired(&pairing_key().unwrap()).unwrap();
    patch.add(&[1, 2, 3]).unwrap();
    let packet = patch.to_send().unwrap().unwrap();
    let receipt = phone.receive(&packet).unwrap();
    assert_eq!(receipt.len(), 16);
    patch.hear(&receipt).unwrap();
    assert_eq!(patch.hear(&receipt), Err(NotHeard::NoReceipt)); // nothing waits
    patch.add(&[4, 5, 6]).unwrap();
    let waits = patch.to_send().unwrap();
    assert_eq!(patch.hear(&receipt), Err(NotHeard::NoReceipt));
    assert_eq!(patch.to_send().unwrap(), waits);
}

impl Patch<Chip, Flash> {
    fn sealed_packets(&self) -> impl Iterator<Item = &Vec<u8>> {
        self.store.sectors.values().map(|(_, packet)| packet)
    }
}

const EXPECTED_OF_A_BOARD: [&str; 4] = [
    "900000 measures went through the board",
    "390 packets sent, 1629 bytes each, sealed",
    "a patch on the computer says the same, to the last byte",
    "missing on the phone: 0",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(114, None, |cable, flash| {
        let places = firmware::Places { keys_start: 0, packets_start: 2 * 4096, packets: 112 };
        firmware::run(cable, flash, &places)
    });
    let told = on_a_board::one_hour(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}

/// The power goes while the chip is erased, while a packet is written, while it is marked. The sensor measures again what was cut.
#[test]
fn passing_a_patch_whose_power_is_cut_loses_no_packet_that_it_kept() {
    let heart = heart(1, 60 * 100);
    let key = pairing_key().unwrap();
    let first = first_key(&key).unwrap();
    let mut phone = first_opened(&key, &Flash::new(first.clone()));
    let flash = RefCell::new(CutFlash::new(2 + 8));
    let mut chance = Simulated::new(5);
    let packets = || firmware::Packets { flash: &flash, start: 2 * 4096, count: 8 };
    let restarted = || {
        let (keys, present) = key_sectors::KeySectors::open(&flash, 0).unwrap();
        Patch::new(packets(), Sealer::new(present.unwrap_or(first.clone()), keys)).unwrap()
    };
    let mut patch = restarted();
    let mut cuts = 0;
    for measures in heart.chunks(100) {
        flash.borrow_mut().steps_before_the_cut = Some(1 + chance.below(150).cast_unsigned());
        while measures_of(&phone).len() < heart.len() && patch.add(measures).is_err() {
            cuts += 1;
            flash.borrow_mut().steps_before_the_cut = None;
            patch = restarted();
            // It was written, or it was not: the phone knows.
            send_all(&mut patch, &mut phone);
            if measures_of(&phone).ends_with(measures) {
                break;
            }
        }
        if chance.below(3) == 0 {
            flash.borrow_mut().steps_before_the_cut = None;
            send_all(&mut patch, &mut phone);
        }
    }
    flash.borrow_mut().steps_before_the_cut = None;
    send_all(&mut restarted(), &mut phone);
    assert_eq!(measures_of(&phone), heart);
    assert!(cuts > 10, "{cuts}");
}

/// What stays of a patch when its power goes.
struct Kept {
    flash: RefCell<CutFlash>,
    numbers: Flash,
}

impl Kept {
    fn started(
        &self,
    ) -> Result<Patch<firmware::Packets<'_, CutFlash>, Flash>, cut_flash::FlashError> {
        let count = (self.flash.borrow().bytes.len() / 4096) as u32;
        let packets = firmware::Packets { flash: &self.flash, start: 0, count };
        Patch::new(packets, Sealer::new(self.numbers.saved(), self.numbers.clone()))
    }
}

/// A patch whose chip has so many sectors, some of them worn out, and its phone.
fn on_a_flash(sectors: usize, worn: &[usize], wear: Wear) -> (Kept, Phone<Flash>) {
    paired_on_a_flash(&pairing_key().unwrap(), sectors, worn, wear)
}

fn paired_on_a_flash(
    key: &PairingKey,
    sectors: usize,
    worn: &[usize],
    wear: Wear,
) -> (Kept, Phone<Flash>) {
    let first = first_key(key).unwrap();
    let mut flash = CutFlash::new(sectors);
    flash.wear = worn.iter().map(|sector| (*sector, wear)).collect();
    let phone = first_opened(key, &Flash::new(first.clone()));
    (Kept { flash: RefCell::new(flash), numbers: Flash::new(first) }, phone)
}

/// From the first worn sector on, nothing was recorded any more, and the doctor read that nothing was missing.
#[test]
fn breaking_a_worn_sector_is_left_for_the_next_one() {
    let heart = heart(1, 120 * MEASURES_PER_PACKET);
    for wear in Wear::ALL {
        // One alone, a row of them, and the last one.
        let (kept, mut phone) = on_a_flash(20, &[3, 7, 8, 9, 19], wear);
        let mut patch = kept.started().unwrap();
        for (place, measures) in heart.chunks(MEASURES_PER_PACKET).enumerate() {
            patch.add(measures).unwrap();
            if place % 9 == 0 {
                send_all(&mut patch, &mut phone);
            }
        }
        send_all(&mut patch, &mut phone);
        assert!(measures_of(&phone) == heart && phone.missing() == 0, "{wear:?}");
    }
}

/// Its mark is in the chip: a worn sector is not tried again at each turn, nor after a cut of power. The key is always the same one: with one of 256,
/// the byte that stays is the one to write, the packet is whole, and the sector serves until the next turn.
#[test]
fn derived_a_worn_sector_is_tried_once() {
    let key: [u8; KEY_BYTES] = std::array::from_fn(|place| place as u8);
    let key = PairingKey::new(&key).unwrap();
    for wear in [Wear::NotErased, Wear::BitsStay, Wear::OneByteStays] {
        let (kept, mut phone) = paired_on_a_flash(&key, 6, &[2], wear);
        for _ in 0..10 {
            let mut patch = kept.started().unwrap();
            for measures in heart(1, 6 * MEASURES_PER_PACKET).chunks(MEASURES_PER_PACKET) {
                patch.add(measures).unwrap();
                send_all(&mut patch, &mut phone);
            }
        }
        let flash = kept.flash.borrow();
        assert!(flash.erases[&2] == 1 && flash.erases[&3] >= 10, "{wear:?}: {:?}", flash.erases);
    }
}

/// One bit turns while the phone is away: it refused this packet, and the patch sent it again for ever, in front of all the others.
#[test]
fn breaking_a_packet_that_did_not_stay_whole_does_not_stop_those_behind_it() {
    for wear in [None, Some(Wear::NotRead)] {
        let (kept, mut phone) = on_a_flash(20, &[], Wear::Dead);
        let mut patch = kept.started().unwrap();
        for measure in 0..9 {
            patch.add(&[measure]).unwrap();
        }
        for sector in [0, 2, 3, 6] {
            kept.flash.borrow_mut().bytes[sector * 4096 + 20] ^= 0x10;
            kept.flash.borrow_mut().wear.extend(wear.map(|wear| (sector, wear)));
        }
        send_all(&mut patch, &mut phone);
        assert_eq!((measures_of(&phone), phone.missing()), (vec![1, 4, 5, 7, 8], 4), "{wear:?}");
    }
}

/// All that waited is lost, in a chip that is full: its sectors serve again, without waiting for the phone.
#[test]
fn inverse_a_sector_whose_packet_was_lost_serves_again() {
    let (kept, mut phone) = on_a_flash(4, &[], Wear::Dead);
    let mut patch = kept.started().unwrap();
    for sector in 0..4 {
        patch.add(&[7]).unwrap();
        kept.flash.borrow_mut().bytes[sector * 4096 + 20] ^= 0x10;
    }
    assert_eq!(patch.to_send(), Ok(None));
    patch.add(&[4]).unwrap();
    send_all(&mut patch, &mut phone);
    assert_eq!((measures_of(&phone), phone.missing()), (vec![4], 4));
}

/// The phone was away for too long, or the chip was at its end. The doctor read a heart without a hole, and all that came later was shifted.
#[test]
fn breaking_the_ten_seconds_that_were_not_kept_are_missing_on_the_phone() {
    let (kept, mut phone) = on_a_flash(4, &[], Wear::Dead);
    let mut patch = kept.started().unwrap();
    let kept_ones = (0..7).filter(|measure| patch.add(&[*measure]) != Err(NotKept::NoRoom));
    assert!(kept_ones.eq(0..4));
    send_all(&mut patch, &mut phone);
    kept.flash.borrow_mut().wear = (0..4).map(|sector| (sector, Wear::Dead)).collect();
    assert_eq!(patch.add(&[7]), Err(NotKept::Store(FlashError::WornOut)));
    kept.flash.borrow_mut().wear = (0..4).map(|sector| (sector, Wear::BitsStay)).collect();
    assert_eq!(patch.add(&[8]), Err(NotKept::WornOut));
    kept.flash.borrow_mut().wear.clear();
    patch.add(&[9]).unwrap();
    send_all(&mut patch, &mut phone);
    assert_eq!((measures_of(&phone), phone.missing()), (vec![0, 1, 2, 3, 9], 5));
}

/// The ten seconds that were in the memory when the battery was changed: nobody told the doctor.
#[test]
fn derived_a_new_battery_leaves_a_hole_of_ten_seconds() {
    let (kept, mut phone) = on_a_flash(8, &[], Wear::Dead);
    for measure in 0..4 {
        let mut patch = kept.started().unwrap();
        patch.add(&[measure]).unwrap();
        send_all(&mut patch, &mut phone);
    }
    assert_eq!((measures_of(&phone), phone.missing()), (vec![0, 1, 2, 3], 3));
}

/// The clock of the patch is what it measured: it goes on behind the last packet that is whole, and never back, or two moments would have one time.
#[test]
fn derived_the_time_goes_on_after_a_new_battery() {
    let (kept, mut phone) = on_a_flash(8, &[], Wear::Dead);
    let add = |count: usize| {
        let mut patch = kept.started().unwrap();
        patch.add(&vec![1; count]).unwrap();
        patch
    };
    send_all(&mut add(500), &mut phone);
    send_all(&mut add(500), &mut phone);
    let seconds = |start, end| Duration::from_secs(start)..Duration::from_secs(end);
    assert_eq!(phone.holes(), [seconds(2, 12)]);

    // The newest packet did not stay whole.
    add(500);
    kept.flash.borrow_mut().bytes[2 * 4096 + 20] ^= 0x10;
    send_all(&mut add(500), &mut phone);
    assert_eq!(phone.holes(), [seconds(2, 12), seconds(14, 44)]);
    // Nor any of them.
    for sector in 0..8 {
        kept.flash.borrow_mut().bytes[sector * 4096 + 20] ^= 0x10;
    }
    send_all(&mut add(500), &mut phone);
    let packets: Vec<Duration> = phone.heart().packets.values().map(Packet::began).collect();
    assert!(
        packets.is_sorted_by(|one, next| *next >= *one + Duration::from_secs(2)),
        "{packets:?}"
    );
}

/// The chip takes the packets, and refuses the mark that says that the phone has them. After a new battery the patch sends again the last one, that
/// the phone answers, and none of those before, that it would refuse for ever.
#[test]
fn inverse_a_packet_without_its_mark_is_not_sent_for_ever() {
    let (kept, mut phone) = on_a_flash(20, &[], Wear::Dead);
    let mut patch = kept.started().unwrap();
    for measure in 0..9 {
        patch.add(&[measure]).unwrap();
        let without_marks = [1, 2, 5, 8].map(|sector| (sector, Wear::Dead));
        kept.flash.borrow_mut().wear = without_marks.into();
        send_all(&mut patch, &mut phone);
        kept.flash.borrow_mut().wear.clear();
    }
    let mut patch = kept.started().unwrap();
    patch.add(&[9]).unwrap();
    let mut sent = 0;
    while let Some(packet) = patch.to_send().unwrap() {
        patch.hear(&phone.receive(&packet).unwrap()).unwrap();
        sent += 1;
    }
    assert_eq!((measures_of(&phone), sent), (Vec::from_iter(0..10), 2));
}

/// For some minutes the chip refuses everything, with the phone away: what waits in it stays, and the patch goes on once it answers again.
#[test]
fn neutral_a_chip_that_is_away_for_a_while_loses_only_these_minutes() {
    let (kept, mut phone) = on_a_flash(64, &[], Wear::Dead);
    let mut patch = kept.started().unwrap();
    for measure in 0..90 {
        let is_away = (30..60).contains(&measure);
        let sectors = if is_away { 0..64 } else { 0..0 };
        kept.flash.borrow_mut().wear = sectors.map(|sector| (sector, Wear::Dead)).collect();
        assert_eq!(patch.add(&[measure]).is_err(), is_away);
    }
    send_all(&mut patch, &mut phone);
    assert_eq!((measures_of(&phone), phone.missing()), ((0..30).chain(60..90).collect(), 30));
}

/// It was too cold for an hour, and the chip took the marks alone: it is not lost for that.
#[test]
fn neutral_a_chip_whose_sectors_are_all_marked_is_used_again() {
    let (kept, mut phone) = on_a_flash(8, &[], Wear::Dead);
    kept.flash.borrow_mut().bytes.fill(0);
    let mut patch = kept.started().unwrap();
    for measure in 0..20 {
        patch.add(&[measure]).unwrap();
        send_all(&mut patch, &mut phone);
    }
    assert_eq!((measures_of(&phone), phone.missing()), (Vec::from_iter(0..20), 0));
}

/// Nobody knows what waits in a chip that does not answer: a patch that started again from zero would write over it.
#[test]
fn breaking_a_chip_that_does_not_answer_starts_no_patch() {
    let (kept, _) = on_a_flash(4, &[0, 1, 2, 3], Wear::NotRead);
    assert_eq!(kept.started().err(), Some(FlashError::WornOut));
}

/// Sectors that wear out one after the other, bits that turn, a power that goes at any moment, a phone that comes and goes: the phone has only what
/// was measured, in its order, and no hole is hidden from the doctor. Nothing stops the patch for good.
#[test]
fn derived_no_wear_nor_cut_stops_the_patch() {
    for seed in 0..60 {
        let mut chance = Simulated::new(seed);
        let mut below = |limit: usize| chance.below(limit as u32).unsigned_abs() as usize;
        let sectors = 6 + below(20);
        let (kept, mut phone) = on_a_flash(sectors, &[], Wear::Dead);
        let mut patch = kept.started().unwrap();
        for measure in 0..400 {
            match below(40) {
                0 if kept.flash.borrow().wear.len() < sectors / 3 => {
                    let wear = Wear::ALL[below(Wear::ALL.len())];
                    kept.flash.borrow_mut().wear.insert(below(sectors), wear);
                }
                1 => kept.flash.borrow_mut().bytes[below(sectors) * 4096 + 16 + below(30)] ^= 4,
                2..5 => {
                    kept.flash.borrow_mut().steps_before_the_cut = Some(1 + below(30) as u32);
                    patch.add(&[measure]).ok();
                    kept.flash.borrow_mut().steps_before_the_cut = None;
                    patch = kept.started().unwrap();
                    continue;
                }
                5..20 => send_all(&mut patch, &mut phone),
                _ => {}
            }
            patch.add(&[measure]).ok();
        }
        send_all(&mut patch, &mut phone);
        for measure in 400..403 {
            patch.add(&[measure]).unwrap();
            send_all(&mut patch, &mut phone);
        }
        let measured = measures_of(&phone);
        assert!(measured.is_sorted_by(|one, next| one < next), "{seed}: {measured:?}");
        assert!(measured.ends_with(&[400, 401, 402]), "{seed}: {measured:?}");
        let packets: Vec<(&u32, &Vec<i16>)> = phone
            .heart()
            .packets
            .iter()
            .map(|(number, packet)| (number, &packet.measures))
            .collect();
        for pair in packets.windows(2) {
            let [(number, measured), (next_number, next_measured)] = [pair[0], pair[1]];
            let has_a_hole = next_measured[0] > measured[0] + 1;
            assert!(!has_a_hole || *next_number > number + 1, "{seed}: after {}", measured[0]);
        }
    }
}
