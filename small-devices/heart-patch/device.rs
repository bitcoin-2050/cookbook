//! On the skin: ten seconds of heart in each packet, sealed at once, and kept until the phone says that it has them.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::numbers;
use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Receipt, Saved, Sealer};

/// Each packet has a key of its own, that the patch forgets at once: a patch that is lost says nothing, not even what waits in it.
pub const MESSAGES_PER_KEY: u32 = 1;
/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. The radio does not carry them: the phone puts them back.
const MAGIC_BYTES: usize = 4;

/// How many sectors a packet tries, one after the other: erasing one that is worn out may take half a second, and the next packet comes in ten.
const SECTORS_PER_PACKET: usize = 16;
/// Behind each packet in the chip: the receipt that the phone will give, the time at the end of the packet, then a check of all that comes before it.
const BEHIND_BYTES: usize = Receipt::BYTES + TIME_BYTES + CHECK_BYTES;
pub const TIME_BYTES: usize = 8;
const CHECK_BYTES: usize = 4;

/// The sensor is the clock of the patch: a measure is four thousandths of a second. Yours goes faster? Change this line.
pub const MEASURES_PER_SECOND: u64 = 250;
/// What was in the memory when the battery was changed, at most.
const LOST_WITH_A_BATTERY: u64 = 10 * MEASURES_PER_SECOND;
/// What a packet holds once opened, at most. The phone opens no more, and it would answer nothing to a longer one, that the patch would send for ever.
pub const MOST_OPENED_BYTES: usize = 64 * 1024;

/// Where the packets wait for the phone: a flash chip, with one sector of 4 KB for each packet.
///
/// Sectors wear out, one after the other. Do nothing about it here: when the driver gives an error, give it, and when it gives none, the bytes that
/// come back are wrong, and the patch sees it. It reads back each packet, and one that is not whole goes in the next sector.
pub trait Store {
    type Error;

    /// How many packets it holds. A chip of 16 MB has 4,096 sectors: more than eleven hours without the phone.
    fn packets(&self) -> u32;
    /// The longest packet that fits.
    fn packet_bytes(&self) -> usize;
    /// Writes the packet, and only then its number: a packet that a cut of power left in pieces has none.
    fn write(&mut self, place: u32, number: u32, packet: &[u8]) -> Result<(), Self::Error>;
    fn read(&self, place: u32) -> Result<Vec<u8>, Self::Error>;
    /// The phone has this packet. A few zeros beside its number say so: a flash takes them without an erase.
    fn mark_received(&mut self, place: u32) -> Result<(), Self::Error>;
    /// This sector is worn out: zeros over the number say so, also after a cut of power.
    fn mark_worn_out(&mut self, place: u32) -> Result<(), Self::Error>;
    fn find(&self, place: u32) -> Result<Found, Self::Error>;
}

/// What there is in a sector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// No whole packet: it was erased, or the power went in the middle.
    Nothing,
    Packet {
        number: u32,
        is_received: bool,
    },
    WornOut,
}

/// Why ten seconds were not kept. Their number is taken all the same: the phone sees that they are missing. The patch goes on with the next ones.
#[derive(Debug, PartialEq, Eq)]
pub enum NotKept<S, K> {
    /// The phone has been away for too long. Tell the patient: a lamp, a buzzer.
    NoRoom,
    /// The chip refused.
    Store(S),
    /// What was written does not come back, in many sectors one after the other: this chip was erased too many times.
    WornOut,
    NotSealed(NotSealed<K>),
}

/// Why an answer changed nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum NotHeard<S> {
    /// Not the receipt of the oldest packet: a stranger said it, or it was damaged on the way.
    NoReceipt,
    /// The chip refused.
    Store(S),
}

/// A packet in the chip that the phone does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Waiting {
    number: u32,
    place: u32,
}

/// The same, as the chip gives it back, and what the phone will answer.
struct Whole {
    waiting: Waiting,
    packet: Vec<u8>,
    receipt: Receipt,
    /// How many measures there were at its end.
    measured: u64,
}

pub struct Patch<S, K> {
    pub store: S,
    sealer: Sealer<K>,
    /// The chip is a ring. The packets that wait are in it one after the other, from this one to the next place, with worn sectors in between.
    oldest: Option<Waiting>,
    next_place: u32,
    /// How many sectors from there on were tried since, and took nothing.
    passed: u32,
    /// Each packet has a number, those that were lost too.
    next_number: u32,
    /// How many measures were taken since the patch was put on, those that were lost too: it is the time of the next one. The number of a packet does not
    /// say it, since noise takes two packets for ten seconds.
    measured: u64,
}

impl<S: Store, K: Kept> Patch<S, K> {
    /// When the patch starts, and after a cut of power: it goes on with what the chip holds. A sector that is not read stops nothing, and a chip
    /// that does not answer at all is an error: nobody knows what waits in it.
    pub fn new(store: S, sealer: Sealer<K>) -> Result<Self, S::Error> {
        let places = 0..store.packets();
        let answers = places.clone().any(|place| store.find(place).is_ok());
        let error = places.clone().find_map(|place| store.find(place).err());
        if let Some(error) = error.filter(|_| !answers) {
            return Err(error);
        }
        let newest = newest_before(&store, None);
        let next_place = newest.map_or(0, |newest| (newest.place + 1) % store.packets());

        // From the oldest sector to the newest. The phone takes the packets in their order: what comes before one that it has, it has too.
        let mut oldest = None;
        for place in (next_place..store.packets()).chain(0..next_place) {
            if let Some((packet, is_received)) = packet_in(&store, place) {
                oldest = if is_received { None } else { oldest.or(Some(packet)) };
            }
        }
        Ok(Self {
            sealer,
            oldest,
            next_place,
            passed: 0,
            // The ten seconds that it measured when the power went are lost: they have a number, and are missing on the phone.
            next_number: newest.map_or(0, |newest| newest.number.saturating_add(2)),
            measured: newest.map_or(0, |newest| time_after(&store, newest)),
            store,
        })
    }

    /// Every ten seconds, what the sensor measured.
    pub fn add(&mut self, measures: &[i16]) -> Result<(), NotKept<S::Error, K::Error>> {
        let content = content_of(self.next_number, self.measured, measures);
        let packed = pack(&content);
        let fits = packed.len() + ADDED_BYTES + BEHIND_BYTES <= self.store.packet_bytes()
            && content.len() <= MOST_OPENED_BYTES;
        if !fits && measures.len() > 1 {
            // An electrode that comes off measures noise, and noise does not get smaller: it takes two packets.
            let (first, second) = measures.split_at(measures.len() / 2);
            let first = self.add(first);
            return self.add(second).and(first);
        }
        let number = self.next_number;
        self.next_number = number.saturating_add(1); // in 1,300 years
        self.measured += measures.len() as u64;
        self.keep(number, &packed)
    }

    /// Writes a packet in the next sector that takes it.
    fn keep(&mut self, number: u32, packed: &[u8]) -> Result<(), NotKept<S::Error, K::Error>> {
        // The sectors whose packet did not stay whole serve again.
        if let Ok(oldest) = self.oldest_whole() {
            self.oldest = oldest.map(|whole| whole.waiting);
        }
        self.next_free().ok_or(NotKept::NoRoom)?;
        let (mut packet, receipt) =
            self.sealer.seal_with_receipt(packed).map_err(NotKept::NotSealed)?;
        // The receipt stays here, behind the packet: it is how the patch knows the answer of the phone.
        packet.extend(receipt.0);
        packet.extend(self.measured.to_be_bytes());
        packet.extend(check_of(&packet));

        let mut refused = NotKept::WornOut;
        for _ in 0..SECTORS_PER_PACKET {
            let step = self.next_free().ok_or(NotKept::NoRoom)?;
            let place = (self.next_place + step) % self.store.packets();
            match self.write_and_read_back(place, number, &packet) {
                Ok(()) => {
                    self.oldest.get_or_insert(Waiting { number, place });
                    (self.next_place, self.passed) = ((place + 1) % self.store.packets(), 0);
                    return Ok(());
                }
                Err(reason) => refused = reason,
            }
            self.passed = step + 1;
            // When the chip refuses this too, the sector stays without a mark, and is tried again in its turn.
            self.store.mark_worn_out(place).ok();
        }
        Err(refused)
    }

    /// The next free sector that is not marked as worn out, counted from the next place. None when the phone is away for too long.
    fn next_free(&self) -> Option<u32> {
        let count = self.store.packets();
        let free =
            self.oldest.map_or(count, |oldest| (oldest.place + count - self.next_place) % count);
        let is_good = |step: &u32| {
            !matches!(self.store.find((self.next_place + step) % count), Ok(Found::WornOut))
        };
        let step = (self.passed..free).chain(0..self.passed.min(free)).find(is_good);
        // The whole chip is marked: the marks are wrong. It was too cold for an hour, or had too little power. It is tried again.
        step.or_else(|| self.oldest.is_none().then_some(self.passed % count))
    }

    fn write_and_read_back(
        &mut self,
        place: u32,
        number: u32,
        packet: &[u8],
    ) -> Result<(), NotKept<S::Error, K::Error>> {
        self.store.write(place, number, packet).map_err(NotKept::Store)?;
        let is_there = self.store.read(place).map_err(NotKept::Store)? == packet
            && packet_in(&self.store, place).is_some_and(|(there, _)| there.number == number);
        if is_there { Ok(()) } else { Err(NotKept::WornOut) }
    }

    /// The packet to send now: the oldest that the phone does not have. None when it has them all.
    pub fn to_send(&self) -> Result<Option<Vec<u8>>, S::Error> {
        Ok(self.oldest_whole()?.map(|whole| whole.packet))
    }

    /// The answer of the phone. The receipt of the oldest packet says that it is there for good. Anything else changes nothing.
    pub fn hear(&mut self, answer: &[u8]) -> Result<(), NotHeard<S::Error>> {
        let sent = self.oldest_whole().map_err(NotHeard::Store)?;
        let sent = sent.filter(|sent| sent.receipt.is(answer)).ok_or(NotHeard::NoReceipt)?.waiting;
        // A chip that refuses this mark loses nothing: the mark of the next packet says that the phone has this one too.
        self.store.mark_received(sent.place).ok();
        self.oldest = self.behind(sent);
        Ok(())
    }

    /// The packet that has waited the longest, and its receipt. One that did not stay whole in the chip would stop all those behind it, since nobody
    /// opens it any more: it is left there, and the phone sees that its number is missing.
    fn oldest_whole(&self) -> Result<Option<Whole>, S::Error> {
        let mut oldest = self.oldest;
        while let Some(waiting) = oldest {
            let next = self.behind(waiting);
            match self.store.read(waiting.place) {
                Ok(bytes) => {
                    if let Some(whole) = whole(waiting, &bytes) {
                        return Ok(Some(whole));
                    }
                }
                // This sector alone, or the whole chip?
                Err(error) if next.is_none_or(|next| self.store.read(next.place).is_err()) => {
                    return Err(error);
                }
                Err(_) => {}
            }
            oldest = next;
        }
        Ok(None)
    }

    /// The packet that waits behind this one.
    fn behind(&self, last: Waiting) -> Option<Waiting> {
        let count = self.store.packets();
        let steps = (self.next_place + count - last.place - 1) % count;
        let mut packets = (1..=steps)
            .filter_map(|step| packet_in(&self.store, (last.place + step) % count))
            .filter(|(_, is_received)| !is_received);
        packets.next().map(|(waiting, _)| waiting)
    }

    /// What a thief finds in the patch.
    pub fn memory(&self) -> &Saved {
        self.sealer.saved()
    }
}

/// The packet of a sector, and whether the phone has it.
fn packet_in<S: Store>(store: &S, place: u32) -> Option<(Waiting, bool)> {
    match store.find(place) {
        Ok(Found::Packet { number, is_received }) => Some((Waiting { number, place }, is_received)),
        _ => None,
    }
}

/// The newest packet of the chip, or the newest of those before this one.
fn newest_before<S: Store>(store: &S, last: Option<Waiting>) -> Option<Waiting> {
    let packets = (0..store.packets()).filter_map(|place| packet_in(store, place));
    let packets = packets.map(|(packet, _)| packet);
    packets.filter(|packet| last.is_none_or(|last| *packet < last)).max()
}

/// Where the clock goes on after a new battery. It never goes back: when the newest packet did not stay whole, an older one tells, and those behind it had
/// ten seconds each.
fn time_after<S: Store>(store: &S, newest: Waiting) -> u64 {
    let mut packet = Some(newest);
    while let Some(waiting) = packet {
        let there = store.read(waiting.place).ok().and_then(|bytes| whole(waiting, &bytes));
        if let Some(Whole { measured, .. }) = there {
            let lost = u64::from(newest.number - waiting.number) + 1;
            return measured.saturating_add(lost * LOST_WITH_A_BATTERY);
        }
        packet = newest_before(store, packet);
    }
    (u64::from(newest.number) + 2) * LOST_WITH_A_BATTERY
}

/// What the chip gives back, if it is what was written there.
fn whole(waiting: Waiting, bytes: &[u8]) -> Option<Whole> {
    let (written, check) = bytes.split_last_chunk::<CHECK_BYTES>()?;
    let (sealed, measured) = written.split_last_chunk::<TIME_BYTES>()?;
    let (packet, receipt) = sealed.split_last_chunk()?;
    (check_of(written) == *check).then(|| Whole {
        waiting,
        packet: packet.to_vec(),
        receipt: Receipt(*receipt),
        measured: u64::from_be_bytes(*measured),
    })
}

/// FNV-1, on 32 bits. It is no seal: it says whether a sector still holds what the patch wrote.
fn check_of(bytes: &[u8]) -> [u8; CHECK_BYTES] {
    const START: u32 = 2_166_136_261;
    const PRIME: u32 = 16_777_619;
    let check =
        bytes.iter().fold(START, |check, byte| check.wrapping_mul(PRIME) ^ u32::from(*byte));
    check.to_be_bytes()
}

/// The number of the packet, how many measures there were before it, and those that it holds.
fn content_of(number: u32, measured: u64, measures: &[i16]) -> Vec<u8> {
    let mut content = number.to_be_bytes().to_vec();
    content.extend(measured.to_be_bytes());
    let rows: Vec<[i32; 1]> = measures.iter().map(|measure| [i32::from(*measure)]).collect();
    content.extend(numbers::to_bytes(&rows));
    content
}

fn pack(content: &[u8]) -> Vec<u8> {
    let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
    // The seal covers everything: no need for a second checksum.
    let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
    compress(content, &options).split_off(MAGIC_BYTES)
}
