//! Messages that only the two ends of a radio can read and write.
//!
//! Nobody reads them on the way, nobody speaks in the place of the device or of the station, and a true message that somebody recorded
//! is refused the second time. The key moves forward with the messages, and nothing goes back: who opens a stolen device finds the
//! present key, and cannot read what was said under those before. However long a silence was, the next message opens.
//!
//! Each message is encrypted and sealed with ChaCha20-Poly1305 (RFC 8439). The next key comes out of the cipher under the present
//! one, as in BIP 324. It needs no operating system.

#![allow(dead_code, reason = "each device takes what it needs")]

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::convert::Infallible;
use core::fmt;
use core::ops::Range;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce, XChaCha20Poly1305, XNonce};
use zeroize::{Zeroize, Zeroizing};

pub const KEY_BYTES: usize = 32;
const NUMBER_BYTES: usize = 4;
const SEAL_BYTES: usize = 16;
/// What a sealed message takes more than what it holds: its number and its seal.
pub const ADDED_BYTES: usize = NUMBER_BYTES + SEAL_BYTES;
/// What `seal_salted` draws at random for each message: all that the nonce has left.
pub const SALT_BYTES: usize = 7;
/// What `branch` takes, drawn at random too: the nonce of XChaCha20, long enough never to come twice.
pub const BRANCH_SALT_BYTES: usize = 24;
/// A radio loses and mixes messages: a device still takes one that comes late among the last 64 (RFC 4303, 3.4.3).
const WINDOW: u32 = 64;
/// A device writes its flash once for that many keys.
const RESERVED_KEYS: u32 = 16;

/// Wiped from the memory when it goes. It has a place of its own there, so that it leaves no copy behind when it is passed on.
#[derive(Clone)]
pub struct KeyBytes(Box<[u8; KEY_BYTES]>);

impl KeyBytes {
    pub fn copied_from(bytes: &[u8; KEY_BYTES]) -> Self {
        let mut key = Self(Box::new([0; KEY_BYTES]));
        key.0.copy_from_slice(bytes);
        key
    }
}

impl Drop for KeyBytes {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// What a key is used for. Under one key, no two messages have the same use and the same number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    FromDevice = 1,
    ToDevice = 2,
    Answer = 3,
    NextKey = 4,
    Sessions = 5,
    /// The first of the sixteen keys that a wheel gives to the one before it.
    FirstOfATurn = 6,
    /// No key: the name of a pairing.
    Mark = 7,
    /// Mixed with a salt, the first key of another line.
    Branch = 8,
}

/// Who speaks. What one end says is never taken for what the other says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    FromDevice,
    ToDevice,
}

impl Direction {
    pub fn other(self) -> Self {
        match self {
            Self::FromDevice => Self::ToDevice,
            Self::ToDevice => Self::FromDevice,
        }
    }

    fn key_use(self) -> Use {
        match self {
            Self::FromDevice => Use::FromDevice,
            Self::ToDevice => Use::ToDevice,
        }
    }
}

/// These bytes are no key: there must be 32 of them, taken at random. A chip whose key was never written gives the same byte 32 times.
#[derive(Debug, PartialEq, Eq)]
pub struct NotAKey;

/// What both ends receive by cable, once. One for each device, so that a stolen one says nothing of the others.
#[derive(Clone)]
pub struct PairingKey(KeyBytes);

impl PairingKey {
    pub fn new(bytes: &[u8]) -> Result<Self, NotAKey> {
        Ok(Self(key_bytes(bytes)?))
    }

    /// The first key of a direction, for a device that has no way back to agree on a new one. The device keeps what this gives and
    /// erases the pairing key: from then on, its keys only go forward.
    pub fn start(&self, direction: Direction, messages_per_key: u32) -> Option<Saved> {
        Saved::new(&derived(&self.0, direction.key_use())?, direction, messages_per_key)
    }

    /// For a device that has sessions too: another pairing key, that says nothing of this one. The device keeps both this and `start`, and
    /// erases the pairing key.
    pub fn for_sessions(&self) -> Option<Self> {
        derived(&self.0, Use::Sessions).map(Self)
    }

    /// Says which pairing this is, and nothing of its keys. Write it beside what you keep of a device: the one that takes its name later has
    /// another mark, and must not go on from there.
    pub fn mark(&self) -> Option<[u8; KEY_BYTES]> {
        derived(&self.0, Use::Mark).map(|mark| *mark.0)
    }

    pub fn bytes(&self) -> &[u8; KEY_BYTES] {
        &self.0.0
    }
}

/// The number of a key is read as a mileage counter: eight wheels, of sixteen positions each.
const WHEELS: usize = 8;
const POSITION_BITS: u32 = 4;

/// A key that goes forward, and never back.
///
/// The first wheel holds the present key. Each other one holds the key of its next position, that gives the first key of the wheel before
/// it. So a million keys further is a hundred steps away, and not a million: anybody may write any number in a false message, and it
/// costs little to find out that it is false. Nobody goes from the wheels to a key of before.
#[derive(Clone)]
struct Chain {
    wheels: [KeyBytes; WHEELS],
    /// How many keys came before the present one.
    place: u32,
}

impl Chain {
    /// All the wheels are at zero.
    fn new(key: &KeyBytes) -> Option<Self> {
        let mut chain = Self { wheels: core::array::from_fn(|_| key.clone()), place: 0 };
        chain.turn(WHEELS - 1, 0, 0)?;
        Some(chain)
    }

    fn key(&self) -> &KeyBytes {
        &self.wheels[0]
    }

    /// The keys on the way are wiped, and this one replaces the last. It gives nothing for a place that is behind.
    fn move_to(&mut self, place: u32) -> Option<()> {
        if place <= self.place {
            return (place == self.place).then_some(());
        }
        // The last of the wheels that turn. It holds the key of its next position, and the first wheel the one of its present position.
        let wheel = ((place ^ self.place).ilog2() / POSITION_BITS) as usize;
        let position = position_of(self.place, wheel) + u32::from(wheel > 0);
        self.turn(wheel, position, place)
    }

    /// Turns this wheel, that holds the key of `position`, then all those before it.
    fn turn(&mut self, wheel: usize, mut position: u32, place: u32) -> Option<()> {
        let mut key = self.wheels[wheel].clone();
        for wheel in (0..=wheel).rev() {
            for _ in position..position_of(place, wheel) {
                key = derived(&key, Use::NextKey)?;
            }
            if wheel > 0 {
                self.wheels[wheel] = derived(&key, Use::NextKey)?;
                key = derived(&key, Use::FirstOfATurn)?;
            }
            position = 0;
        }
        self.wheels[0] = key;
        self.place = place;
        Some(())
    }
}

/// Where this wheel is, for the key of this place.
fn position_of(place: u32, wheel: usize) -> u32 {
    (place >> (wheel as u32 * POSITION_BITS)) % (1 << POSITION_BITS)
}

/// What a cut of power must not take back: the number of the next message, and its key. For the end that listens, it is also what did not
/// come yet, and the last answer.
#[derive(Clone)]
pub struct Saved {
    chain: Chain,
    direction: Direction,
    messages_per_key: u32,
    number: u32,
    late: Option<Late>,
    /// Some of these numbers never came, and their keys are gone: nobody knows which ones any more.
    given_up: Range<u32>,
    answered: Option<Answered>,
}

/// The numbers that did not come, and that still may.
#[derive(Clone)]
struct Late {
    /// The key of the first one. Those before it are gone.
    chain: Chain,
    /// In order. There is one at least, and none is empty.
    numbers: Vec<Range<u32>>,
}

/// The last message that got an answer.
#[derive(Clone)]
struct Answered {
    message: Vec<u8>,
    answer: Vec<u8>,
}

impl Saved {
    /// What a device keeps: its flash has room for this, and no more.
    pub const BYTES: usize = 1 + 4 * 4 + WHEELS * KEY_BYTES;

    pub fn new(key: &KeyBytes, direction: Direction, messages_per_key: u32) -> Option<Self> {
        Some(Self {
            chain: Chain::new(key)?,
            direction,
            messages_per_key: messages_per_key.max(1),
            number: 0,
            late: None,
            given_up: 0..0,
            answered: None,
        })
    }

    /// For the flash of the device, or a file at home. It holds a key: put it where nobody reads.
    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(self.length()));
        bytes.push(self.direction.key_use() as u8);
        let Range { start, end } = self.given_up;
        for number in [self.messages_per_key, self.number, start, end] {
            bytes.extend(number.to_be_bytes());
        }
        bytes.extend(self.chain.wheels.iter().flat_map(|key| key.0.iter()));
        if self.late.is_none() && self.answered.is_none() {
            return bytes;
        }
        let late = self.late.as_ref().map_or(&[][..], |late| &late.numbers);
        bytes.extend((late.len() as u32).to_be_bytes());
        for Range { start, end } in late {
            bytes.extend([start.to_be_bytes(), end.to_be_bytes()].iter().flatten());
        }
        bytes.extend(
            self.late.iter().flat_map(|late| &late.chain.wheels).flat_map(|key| key.0.iter()),
        );
        if let Some(Answered { message, answer }) = &self.answered {
            bytes.extend((message.len() as u32).to_be_bytes());
            bytes.extend(message.iter().chain(answer));
        }
        bytes
    }

    /// A vector that grows leaves copies of the keys behind it: its room is made at once.
    fn length(&self) -> usize {
        let late = self.late.as_ref().map_or(0, |late| 8 * late.numbers.len() + WHEELS * KEY_BYTES);
        let answered = self.answered.as_ref();
        let answered = answered.map_or(0, |last| 4 + last.message.len() + last.answer.len());
        Self::BYTES + 4 + late + answered
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, NotAKey> {
        let mut bytes = Reader(bytes);
        let [direction] = bytes.array()?;
        let direction = [Direction::FromDevice, Direction::ToDevice]
            .into_iter()
            .find(|known| known.key_use() as u8 == direction)
            .ok_or(NotAKey)?;
        let (messages_per_key, number) = (bytes.number()?, bytes.number()?);
        let given_up = bytes.number()?..bytes.number()?;
        let place = number.checked_div(messages_per_key).ok_or(NotAKey)?;
        let chain = bytes.chain(place)?;
        let mut saved = Self {
            chain,
            direction,
            messages_per_key,
            number,
            late: None,
            given_up,
            answered: None,
        };
        if bytes.0.is_empty() {
            return Ok(saved);
        }
        saved.late = bytes.late(number, messages_per_key)?;
        if !bytes.0.is_empty() {
            let length = bytes.number()? as usize;
            let (message, answer) = bytes.0.split_at_checked(length).ok_or(NotAKey)?;
            saved.answered = Some(Answered { message: message.to_vec(), answer: answer.to_vec() });
        }
        Ok(saved)
    }

    /// For the flash of a device, where every record has the same length: it does not wait any more for what did not come yet.
    pub fn without_the_late(&self) -> Self {
        let mut saved = Self { late: None, answered: None, ..self.clone() };
        for missing in self.late.iter().flat_map(|late| &late.numbers) {
            saved.give_up(missing.clone());
        }
        saved
    }

    pub fn next_number(&self) -> u32 {
        self.number
    }

    /// How many numbers are over: their message was taken, or is waited for no more. It only grows: a line that has fewer than it had is an old copy.
    pub fn numbers_over(&self) -> u32 {
        let late = self.late.iter().flat_map(|late| &late.numbers);
        let waited_for: u32 = late.map(|missing| missing.end - missing.start).sum();
        self.number.saturating_sub(waited_for)
    }

    /// Another line, for one thing alone, a backup for example. Its keys come out of the present one and of `salt`, that you draw at random and
    /// that anybody may read. The file of a line may be put back as it was, with a snapshot of the whole computer, and the same key comes again:
    /// with another salt, nothing is sealed twice under it.
    pub fn branch(&self, salt: &[u8; BRANCH_SALT_BYTES], messages_per_key: u32) -> Option<Self> {
        let key = derived(self.chain.key(), Use::Branch)?;
        let cipher = XChaCha20Poly1305::new((&*key.0).into());
        let stream = cipher.encrypt(&XNonce::from(*salt), [0; KEY_BYTES].as_slice()).ok()?;
        let stream = Zeroizing::new(stream);
        let key = stream.first_chunk().map(KeyBytes::copied_from)?;
        Self::new(&key, self.direction, messages_per_key)
    }

    /// The same line, further on. The key goes with its last message.
    pub fn move_to(&mut self, number: u32) -> Option<()> {
        self.chain.move_to(number / self.messages_per_key)?;
        self.number = number;
        Some(())
    }

    /// The key from which that of this message comes, if it may still be taken.
    fn chain_for(&self, number: u32) -> Result<&Chain, Refusal> {
        if number >= self.number {
            return Ok(&self.chain);
        }
        match &self.late {
            Some(late) if late.place_of(number).is_some() => Ok(&late.chain),
            _ if self.given_up.contains(&number) => Err(Refusal::TooLate),
            _ => Err(Refusal::AlreadySeen),
        }
    }

    /// This message came, and was opened with this key. The keys of those that are behind the window are wiped.
    fn take(&mut self, number: u32, chain: Chain, window: Window) -> Option<()> {
        let next = number.checked_add(1)?;
        if number < self.number {
            self.late.as_mut()?.remove(number)?;
        } else {
            if number > self.number {
                let first_key = &self.chain;
                let late = self.late.get_or_insert_with(|| Late::from(first_key));
                late.numbers.push(self.number..number);
            }
            self.chain = chain;
            self.move_to(next)?;
        }
        self.give_up_before(match window {
            Window::Numbers(numbers) => self.number.saturating_sub(numbers),
            Window::Messages(others) => self.waited_for_from(others),
        })
    }

    /// The first number that is still waited for: that many messages came after each of those before it. What never came does not count: an end that
    /// starts again leaves thousands of numbers out at once, and a message from before is late by one alone.
    fn waited_for_from(&self, others: u32) -> u32 {
        let (mut to_come, mut end) = (others, self.number);
        for missing in self.late.iter().flat_map(|late| late.numbers.iter().rev()) {
            let came = end - missing.end;
            if came >= to_come {
                break;
            }
            to_come -= came;
            end = missing.start;
        }
        end.saturating_sub(to_come)
    }

    /// Wipes the keys that no message needs any more, once those before this number are not waited for.
    fn give_up_before(&mut self, number: u32) -> Option<()> {
        let Some(mut late) = self.late.take() else {
            return Some(());
        };
        let old = late.numbers.partition_point(|missing| missing.end <= number);
        for missing in late.numbers.drain(..old) {
            self.give_up(missing);
        }
        if let Some(first) = late.numbers.first_mut().filter(|first| first.start < number) {
            self.give_up(first.start..number);
            first.start = number;
        }
        if let Some(first) = late.numbers.first() {
            late.chain.move_to(first.start / self.messages_per_key)?;
            self.late = Some(late);
        }
        Some(())
    }

    fn give_up(&mut self, missing: Range<u32>) {
        let start = if self.given_up.is_empty() { missing.start } else { self.given_up.start };
        self.given_up = start..missing.end;
    }
}

impl Late {
    fn from(first_key: &Chain) -> Self {
        Self { chain: first_key.clone(), numbers: Vec::new() }
    }

    /// Which of the ranges holds this number.
    fn place_of(&self, number: u32) -> Option<usize> {
        let place = self.numbers.partition_point(|missing| missing.end <= number);
        self.numbers.get(place).filter(|missing| missing.contains(&number)).map(|_| place)
    }

    /// This one came.
    fn remove(&mut self, number: u32) -> Option<()> {
        let place = self.place_of(number)?;
        let Range { start, end } = self.numbers[place].clone();
        let left = [start..number, number + 1..end].into_iter().filter(|left| !left.is_empty());
        self.numbers.splice(place..=place, left);
        Some(())
    }
}

/// Takes what `to_bytes` wrote, one thing after the other.
struct Reader<'bytes>(&'bytes [u8]);

impl Reader<'_> {
    fn array<const LENGTH: usize>(&mut self) -> Result<[u8; LENGTH], NotAKey> {
        let (array, rest) = self.0.split_first_chunk().ok_or(NotAKey)?;
        self.0 = rest;
        Ok(*array)
    }

    fn number(&mut self) -> Result<u32, NotAKey> {
        self.array().map(u32::from_be_bytes)
    }

    fn chain(&mut self, place: u32) -> Result<Chain, NotAKey> {
        let (keys, rest) = self.0.split_at_checked(WHEELS * KEY_BYTES).ok_or(NotAKey)?;
        self.0 = rest;
        let keys: Result<Vec<KeyBytes>, NotAKey> = keys.chunks(KEY_BYTES).map(key_bytes).collect();
        let wheels = keys?.try_into().map_err(|_| NotAKey)?;
        Ok(Chain { wheels, place })
    }

    fn late(&mut self, number: u32, messages_per_key: u32) -> Result<Option<Late>, NotAKey> {
        let mut numbers: Vec<Range<u32>> = Vec::new();
        for _ in 0..self.number()? {
            let missing = self.number()?..self.number()?;
            let is_in_order = numbers.last().is_none_or(|last| last.end < missing.start);
            if missing.is_empty() || missing.end >= number || !is_in_order {
                return Err(NotAKey);
            }
            numbers.push(missing);
        }
        let Some(first) = numbers.first() else {
            return Ok(None);
        };
        let chain = self.chain(first.start / messages_per_key)?;
        Ok(Some(Late { chain, numbers }))
    }
}

/// Where a device keeps what it needs after a cut of power: two sectors of its own flash, or a file.
pub trait Kept {
    type Error;

    /// Comes back once these bytes are written for good and those of before are gone: an old key left in a corner opens the past. The power may
    /// go at any moment: write these with a check after them, and only then wipe the last ones. Nothing in half a key says that it is one.
    fn write(&mut self, saved: &Saved) -> Result<(), Self::Error>;
}

/// For a session, that ends with the power.
#[derive(Debug)]
pub struct Nowhere;

impl Kept for Nowhere {
    type Error = Infallible;

    fn write(&mut self, _: &Saved) -> Result<(), Infallible> {
        Ok(())
    }
}

/// Why nothing was sealed.
#[derive(Debug, PartialEq, Eq)]
pub enum NotSealed<E> {
    /// Four billion messages were sealed: pair the device again.
    KeyWornOut,
    /// The flash refused. Without it, two messages could have the same number after a cut of power, and that would open both.
    Kept(E),
    /// No message was opened since the last answer.
    NothingToAnswer,
}

impl<E: fmt::Display> fmt::Display for NotSealed<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyWornOut => formatter.write_str("this key is worn out: pair the device again"),
            Self::Kept(error) => {
                write!(formatter, "the number of the message was not kept: {error}")
            }
            Self::NothingToAnswer => formatter.write_str("there is no message to answer"),
        }
    }
}

impl<E: fmt::Debug + fmt::Display> core::error::Error for NotSealed<E> {}

/// What the other end answers to a message that asks nothing: that it has it.
#[derive(Debug, Clone, Copy)]
pub struct Receipt(pub [u8; Receipt::BYTES]);

impl Receipt {
    pub const BYTES: usize = SEAL_BYTES;

    /// It takes the same time wherever they differ: nobody finds a receipt byte after byte.
    pub fn is(&self, answer: &[u8]) -> bool {
        let differences =
            self.0.iter().zip(answer).fold(0, |all, (one, other)| all | (one ^ other));
        answer.len() == Self::BYTES && differences == 0
    }
}

/// A message that waits for its answer.
struct Asked {
    key: KeyBytes,
    number: u32,
    message: Vec<u8>,
}

/// Seals what one end says. A device has a single one for each direction.
pub struct Sealer<K> {
    /// The number of the next message, and its key. Those before are gone.
    line: Saved,
    /// The messages may go up to this number: the flash already holds what comes after.
    reserved_until: u32,
    kept: K,
    asked: Option<Asked>,
}

impl<K: Kept> Sealer<K> {
    /// `saved` is what `kept` wrote last, or what the pairing gave.
    pub fn new(saved: Saved, kept: K) -> Self {
        Self { reserved_until: saved.number, line: saved, kept, asked: None }
    }

    /// The message to send: its number, what it holds, encrypted, then the seal.
    pub fn seal(&mut self, content: &[u8]) -> Result<Vec<u8>, NotSealed<K::Error>> {
        self.seal_with(&[], content)
    }

    /// The same, for a computer, whose files may be put back as they were: a snapshot of the machine, the folder of yesterday. The numbers come
    /// again then, and two messages under one number open both. `salt`, that you draw at random for each message, goes in front of it, and nothing
    /// comes twice. The other end is an `Opener` that is `salted`.
    pub fn seal_salted(
        &mut self,
        salt: [u8; SALT_BYTES],
        content: &[u8],
    ) -> Result<Vec<u8>, NotSealed<K::Error>> {
        self.seal_with(&salt, content)
    }

    fn seal_with(&mut self, salt: &[u8], content: &[u8]) -> Result<Vec<u8>, NotSealed<K::Error>> {
        let number = self.line.number;
        if number == self.reserved_until {
            self.reserve()?;
        }
        let nonce = salted_nonce(self.line.direction.key_use(), salt, number);
        let sealed = encrypted(self.line.chain.key(), &nonce, content);

        let mut message = [&number.to_be_bytes()[..], salt].concat();
        message.extend(sealed.ok_or(NotSealed::KeyWornOut)?);
        self.line.move_to(number + 1).ok_or(NotSealed::KeyWornOut)?;
        self.asked = None;
        Ok(message)
    }

    /// The same, for a message that waits for an answer: its key stays until `open_answer`, or until the next message. When no answer comes,
    /// send the same message again, that `unanswered` gives.
    pub fn ask(&mut self, content: &[u8]) -> Result<Vec<u8>, NotSealed<K::Error>> {
        let (key, number) = (self.line.chain.key().clone(), self.line.number);
        let message = self.seal(content)?;
        self.asked = Some(Asked { key, number, message: message.clone() });
        Ok(message)
    }

    /// The same, for a message that waits in a flash before it leaves: its key goes at once. The second part is the empty answer that the
    /// other end will give. Keep it beside the message, to know this answer when it comes: it opens nothing.
    pub fn seal_with_receipt(
        &mut self,
        content: &[u8],
    ) -> Result<(Vec<u8>, Receipt), NotSealed<K::Error>> {
        let nonce = nonce(Use::Answer, self.line.number);
        let receipt = encrypted(self.line.chain.key(), &nonce, b"");
        let receipt = receipt.and_then(|receipt| receipt.try_into().ok());
        Ok((self.seal(content)?, Receipt(receipt.ok_or(NotSealed::KeyWornOut)?)))
    }

    pub fn unanswered(&self) -> Option<&[u8]> {
        self.asked.as_ref().map(|asked| asked.message.as_slice())
    }

    /// What the other end answered to the last message.
    pub fn open_answer(&mut self, answer: &[u8]) -> Result<Vec<u8>, Refusal> {
        self.open_answer_behind(0, answer)
    }

    /// The same, for an answer of `answer_salted`.
    pub fn open_salted_answer(&mut self, answer: &[u8]) -> Result<Vec<u8>, Refusal> {
        self.open_answer_behind(SALT_BYTES, answer)
    }

    fn open_answer_behind(&mut self, salt_bytes: usize, answer: &[u8]) -> Result<Vec<u8>, Refusal> {
        let Asked { key, number, .. } = self.asked.as_ref().ok_or(Refusal::AlreadySeen)?;
        let (salt, sealed) = answer.split_at_checked(salt_bytes).ok_or(Refusal::WrongSeal)?;
        let content = decrypted(key, &salted_nonce(Use::Answer, salt, *number), sealed);
        let content = content.ok_or(Refusal::WrongSeal)?;
        self.asked = None;
        Ok(content)
    }

    pub fn next_number(&self) -> u32 {
        self.line.number
    }

    /// What the memory of the device holds, to go through a deep sleep. It is also all that a thief finds.
    pub fn saved(&self) -> &Saved {
        &self.line
    }

    /// Writes what the device needs after a cut of power: a key and a number that no message has had yet.
    fn reserve(&mut self) -> Result<(), NotSealed<K::Error>> {
        let place = self.line.number / self.line.messages_per_key;
        let until = place
            .checked_add(RESERVED_KEYS)
            .and_then(|place| place.checked_mul(self.line.messages_per_key))
            .ok_or(NotSealed::KeyWornOut)?;
        let mut later = self.line.clone();
        later.move_to(until).ok_or(NotSealed::KeyWornOut)?;
        self.kept.write(&later).map_err(NotSealed::Kept)?;
        self.reserved_until = until;
        Ok(())
    }
}

/// Why a message was refused. It is for your log: never tell it to who sent the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Shorter than a number and a seal.
    TooShort,
    /// A message with this number was taken already. Its key is gone, so nobody knows whether this one is the same, or made up by a
    /// stranger: never answer because of it. `answer_again` tells.
    AlreadySeen,
    /// It never came in time, or it came already: its key is gone, and nobody knows which. Too many others came since, or this end started
    /// again.
    TooLate,
    /// Changed on the way, sealed with another key, or said by the other end.
    WrongSeal,
    /// A true call, whose words this end does not accept: they say an hour that is over, for example.
    Unwanted,
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooShort => "cut short",
            Self::AlreadySeen => "it came already",
            Self::TooLate => "it comes too late, or it came already",
            Self::WrongSeal => "changed on the way, or not from the other end",
            Self::Unwanted => "a call that says something else than it should",
        })
    }
}

impl core::error::Error for Refusal {}

/// How long it waits for a message that did not come.
#[derive(Clone, Copy)]
enum Window {
    /// Until the number of the last one is that far. For a radio, that mixes a few messages and is never long without them.
    Numbers(u32),
    /// Until that many others came after it.
    Messages(u32),
}

/// Opens what the other end says, each message once.
pub struct Opener {
    line: Saved,
    window: Window,
    /// What each message has at random behind its number.
    salt_bytes: usize,
    to_answer: Option<ToAnswer>,
    /// A message that was opened, and whose answer was not kept: it may come again.
    not_kept: Option<ToAnswer>,
}

struct ToAnswer {
    key: KeyBytes,
    number: u32,
    message: Vec<u8>,
}

impl Opener {
    /// For a device. `saved` is what the pairing gave, or what `saved` gave before a restart. Keep it together with what you received: from an
    /// older one, the messages in between would be taken again.
    pub fn new(saved: Saved) -> Self {
        Self::with_window(saved, Window::Numbers(WINDOW))
    }

    /// For a computer or a phone, where there is room: it knows each message that did not come, and takes it however late, after a restart
    /// too. The key of the first one stays until then: whoever steals this end may read all that was said since.
    pub fn at_home(saved: Saved) -> Self {
        Self::with_window(saved, Window::Numbers(u32::MAX))
    }

    /// For a line where a message that is lost never comes: once that many others have come after it, its key is wiped, and a thief finds none
    /// older.
    pub fn waiting_for(saved: Saved, others: u32) -> Self {
        Self::with_window(saved, Window::Messages(others))
    }

    fn with_window(saved: Saved, window: Window) -> Self {
        Self { line: saved, window, salt_bytes: 0, to_answer: None, not_kept: None }
    }

    /// For the messages of `seal_salted`.
    pub fn salted(self) -> Self {
        Self { salt_bytes: SALT_BYTES, ..self }
    }

    /// What the message holds. A refused message changes nothing.
    pub fn open(&mut self, message: &[u8]) -> Result<Vec<u8>, Refusal> {
        let number = number_of(message)?;
        let direction = self.line.direction;
        if self.not_kept.as_ref().is_some_and(|last| last.message == message) {
            self.to_answer = self.not_kept.take();
            let key = &self.to_answer.as_ref().ok_or(Refusal::AlreadySeen)?.key;
            return opened(key, direction, number, self.salt_bytes, message);
        }
        let mut chain = self.line.chain_for(number)?.clone();
        chain.move_to(number / self.line.messages_per_key).ok_or(Refusal::WrongSeal)?;
        let content = opened(chain.key(), direction, number, self.salt_bytes, message)?;

        let key = chain.key().clone();
        // It fails only if the cipher does, which never happens for 32 bytes.
        self.line.take(number, chain, self.window).ok_or(Refusal::WrongSeal)?;
        self.to_answer = Some(ToAnswer { key, number, message: message.to_vec() });
        Ok(content)
    }

    /// Answers the message that was just opened, once. Only who sealed it reads the answer. Write what the message held in your database first:
    /// this writes in `kept` that the message came, and only then gives the answer to send. Without that, a station that starts again from
    /// an older number would open the same message a second time, and two different answers under one number open both. When `kept` refuses,
    /// a disk that is full for example, there is no answer, and the same message is opened again when it comes again.
    pub fn answer<K: Kept>(
        &mut self,
        content: &[u8],
        kept: &mut K,
    ) -> Result<Vec<u8>, NotSealed<K::Error>> {
        self.answer_with(&[], content, kept)
    }

    /// The same, for an answer that may be another one the next time: how much you have received, for example. When the files of a computer are put
    /// back as they were, the same message opens again, and a stranger who has two answers under its number makes a third, that the other end believes.
    /// `salt`, that you draw at random for each answer, goes in front of it, and nothing comes twice. The other end calls `open_salted_answer`.
    pub fn answer_salted<K: Kept>(
        &mut self,
        salt: [u8; SALT_BYTES],
        content: &[u8],
        kept: &mut K,
    ) -> Result<Vec<u8>, NotSealed<K::Error>> {
        self.answer_with(&salt, content, kept)
    }

    fn answer_with<K: Kept>(
        &mut self,
        salt: &[u8],
        content: &[u8],
        kept: &mut K,
    ) -> Result<Vec<u8>, NotSealed<K::Error>> {
        let last = self.to_answer.take().ok_or(NotSealed::NothingToAnswer)?;
        let nonce = salted_nonce(Use::Answer, salt, last.number);
        let sealed = encrypted(&last.key, &nonce, content).ok_or(NotSealed::KeyWornOut)?;
        let answer = [salt, &sealed].concat();
        let answered = Answered { message: last.message.clone(), answer: answer.clone() };
        let saved = Saved { answered: Some(answered), ..self.line.clone() };
        if let Err(error) = kept.write(&saved) {
            self.not_kept = Some(last);
            return Err(NotSealed::Kept(error));
        }
        self.line = saved;
        Ok(answer)
    }

    /// The answer to the last message was lost, and the same message comes again: gives the same answer. It gives nothing for another one.
    pub fn answer_again(&self, message: &[u8]) -> Option<&[u8]> {
        let last = self.line.answered.as_ref().filter(|last| last.message == message)?;
        Some(&last.answer)
    }

    pub fn next_number(&self) -> u32 {
        self.line.number
    }

    /// How many messages did not come, before the last one that did. They were lost on the way, or they are late, or the other end started
    /// again: it leaves then a few numbers out.
    pub fn missing(&self) -> u32 {
        let late = self.line.late.iter().flat_map(|late| &late.numbers);
        late.map(|missing| missing.end - missing.start).sum()
    }

    /// What to keep for after a restart.
    pub fn saved(&self) -> &Saved {
        &self.line
    }
}

/// Reads sealed messages that were stored, in any order and as often as you like. It starts from the pairing key, that you have at home.
pub struct Archive {
    first: Saved,
    reached: Chain,
}

impl Archive {
    pub fn new(first: Saved) -> Self {
        Self { reached: first.chain.clone(), first }
    }

    /// From then on, it does not open the messages before this one: their keys are wiped.
    pub fn forget_before(&mut self, number: u32) -> Option<()> {
        if number > self.first.number {
            self.first.move_to(number)?;
            self.reached = self.first.chain.clone();
        }
        Some(())
    }

    pub fn saved(&self) -> &Saved {
        &self.first
    }

    /// The number of a message, and what it holds.
    pub fn open(&mut self, message: &[u8]) -> Result<(u32, Vec<u8>), Refusal> {
        let number = number_of(message)?;
        let place = number / self.first.messages_per_key;
        let from = if place < self.reached.place { &self.first.chain } else { &self.reached };
        let mut chain = from.clone();
        chain.move_to(place).ok_or(Refusal::WrongSeal)?;
        let content = opened(chain.key(), self.first.direction, number, 0, message)?;
        self.reached = chain;
        Ok((number, content))
    }
}

/// The number of a message, as it says. It is true once the message opens.
pub fn number_of(message: &[u8]) -> Result<u32, Refusal> {
    let number = message.first_chunk().filter(|_| message.len() >= ADDED_BYTES);
    number.map(|number| u32::from_be_bytes(*number)).ok_or(Refusal::TooShort)
}

/// The seal covers the number too: a message whose number was changed does not open.
fn opened(
    key: &KeyBytes,
    direction: Direction,
    number: u32,
    salt_bytes: usize,
    message: &[u8],
) -> Result<Vec<u8>, Refusal> {
    let rest = message.get(NUMBER_BYTES..).unwrap_or_default();
    let (salt, sealed) = rest.split_at_checked(salt_bytes).ok_or(Refusal::TooShort)?;
    let nonce = salted_nonce(direction.key_use(), salt, number);
    decrypted(key, &nonce, sealed).ok_or(Refusal::WrongSeal)
}

/// Gives nothing for more than 256 GB at once, which no device holds.
fn encrypted(key: &KeyBytes, nonce: &Nonce, content: &[u8]) -> Option<Vec<u8>> {
    ChaCha20Poly1305::new((&*key.0).into()).encrypt(nonce, content).ok()
}

fn decrypted(key: &KeyBytes, nonce: &Nonce, sealed: &[u8]) -> Option<Vec<u8>> {
    ChaCha20Poly1305::new((&*key.0).into()).decrypt(nonce, sealed).ok()
}

/// Another key out of this one, by the stream of the cipher: 32 zeros, encrypted. Nobody goes from it to this one.
fn derived(key: &KeyBytes, key_use: Use) -> Option<KeyBytes> {
    let stream = Zeroizing::new(encrypted(key, &nonce(key_use, 0), &[0; KEY_BYTES])?);
    stream.first_chunk().map(KeyBytes::copied_from)
}

/// Never the same twice under a key: the use, then the number.
fn nonce(key_use: Use, number: u32) -> Nonce {
    salted_nonce(key_use, &[], number)
}

/// The same with a salt between them, or nothing: `SALT_BYTES` at most.
fn salted_nonce(key_use: Use, salt: &[u8], number: u32) -> Nonce {
    let mut nonce = Nonce::default();
    nonce[0] = key_use as u8;
    nonce[1..=salt.len()].copy_from_slice(salt);
    nonce[1 + SALT_BYTES..].copy_from_slice(&number.to_be_bytes());
    nonce
}

fn key_bytes(bytes: &[u8]) -> Result<KeyBytes, NotAKey> {
    let bytes: &[u8; KEY_BYTES] = bytes.try_into().map_err(|_| NotAKey)?;
    if bytes.iter().all(|byte| *byte == bytes[0]) {
        return Err(NotAKey);
    }
    Ok(KeyBytes::copied_from(bytes))
}
