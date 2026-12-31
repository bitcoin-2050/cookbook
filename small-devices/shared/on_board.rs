//! On a board, around the device of a recipe: its key, that comes once over the cable, and the computer that plays its sensors and its radio.

#![allow(dead_code, reason = "each device takes what it needs")]

use alloc::vec::Vec;
use core::cell::RefCell;

use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::key_sectors::{KeySectors, NotKept, read_pairing_key, write_alone};
use crate::sealed::{Direction, Kept, NotSealed, PairingKey, Saved};

/// Why the program of a board stops.
#[derive(Debug, PartialEq, Eq)]
pub struct Stopped(pub &'static str);

impl<E> From<NotKept<E>> for Stopped {
    fn from(_: NotKept<E>) -> Self {
        Self("the flash does not keep the key")
    }
}

impl<E> From<NotSealed<E>> for Stopped {
    fn from(_: NotSealed<E>) -> Self {
        Self("no message can be sealed any more")
    }
}

/// The other end of the cable.
pub struct Computer<W>(pub Cable<W>);

impl<W: Wire> Computer<W> {
    /// What the computer asks next.
    pub fn asks(&mut self) -> Result<(Kind, Vec<u8>), Stopped> {
        loop {
            let (kind, content) = self.hear()?;
            if kind != Kind::Hello {
                return Ok((kind, content));
            }
            self.say(Kind::HasAKey, &content)?;
        }
    }

    /// That is done. `said` is for the screen of the computer.
    pub fn done(&mut self, said: &[u8]) -> Result<(), Stopped> {
        self.say(Kind::Done, said)
    }

    /// Gives a message to the radio, which the computer plays, and gives back what this radio heard after it.
    pub fn exchange(&mut self, message: &[u8]) -> Result<Option<Vec<u8>>, Stopped> {
        self.say(Kind::Radio, message)?;
        let (_, heard) = self.hear()?;
        Ok((!heard.is_empty()).then_some(heard))
    }

    /// For a device whose keys only go forward: its present key, and where it writes the next ones. The first time, the pairing key comes
    /// over the cable: the device keeps the first key that comes out of it, and not the pairing key.
    pub fn present_key<'flash, F: NorFlash>(
        &mut self,
        flash: &'flash RefCell<F>,
        keys_start: u32,
        messages_per_key: u32,
    ) -> Result<(Saved, KeySectors<'flash, F>), Stopped> {
        let opened = KeySectors::open(flash, keys_start);
        let (mut sectors, present) = opened.map_err(|_| Stopped("the flash is not read"))?;
        if let Some(present) = present {
            self.starts_again()?;
            return Ok((present, sectors));
        }
        let first = first_key(&self.pair()?, Direction::FromDevice, messages_per_key)?;
        sectors.write(&first)?;
        self.done(b"")?;
        Ok((first, sectors))
    }

    /// For a device that has sessions: its pairing key, that comes over the cable the first time, and stays in the flash.
    pub fn pairing_key<F: NorFlash>(
        &mut self,
        flash: &RefCell<F>,
        key_start: u32,
    ) -> Result<PairingKey, Stopped> {
        let kept = read_pairing_key(flash, key_start);
        if let Some(key) = kept.map_err(|_| Stopped("the flash is not read"))? {
            self.starts_again()?;
            return Ok(key);
        }
        let key = self.pair()?;
        write_alone(flash, key_start, key.bytes())?;
        self.done(b"")?;
        Ok(key)
    }

    /// The first time: waits for the pairing key. Say `done` once what comes out of it is written.
    pub fn pair(&mut self) -> Result<PairingKey, Stopped> {
        self.receives_a_key(|content| PairingKey::new(content).ok())
    }

    /// The same, when more than a pairing key comes: `read` says what is good.
    pub fn receives_a_key<K>(&mut self, read: impl Fn(&[u8]) -> Option<K>) -> Result<K, Stopped> {
        self.say(Kind::HasNoKey, b"")?;
        loop {
            let (kind, content) = self.hear()?;
            if let Some(key) = read(&content).filter(|_| kind == Kind::Key) {
                return Ok(key);
            }
            self.say(Kind::HasNoKey, &content)?;
        }
    }

    /// A board that has its key says so when it starts: the computer knows then that the power was cut.
    pub fn starts_again(&mut self) -> Result<(), Stopped> {
        self.say(Kind::HasAKey, b"")
    }

    fn say(&mut self, kind: Kind, content: &[u8]) -> Result<(), Stopped> {
        self.0.say(kind, content).map_err(|_| Stopped("the cable does not answer"))
    }

    fn hear(&mut self) -> Result<(Kind, Vec<u8>), Stopped> {
        self.0.hear().map_err(|_| Stopped("the cable does not answer"))
    }
}

/// The radio of a device.
pub trait Air {
    /// Sends a message, and gives what comes in the moment after it.
    fn exchange<W: Wire>(
        &mut self,
        computer: &mut Computer<W>,
        message: &[u8],
    ) -> Result<Vec<Vec<u8>>, Stopped>;

    /// What comes in the next moment.
    fn listen(&mut self) -> Vec<Vec<u8>>;
}

/// On a table, without a radio: the computer plays it.
pub struct ByCable;

impl Air for ByCable {
    fn exchange<W: Wire>(
        &mut self,
        computer: &mut Computer<W>,
        message: &[u8],
    ) -> Result<Vec<Vec<u8>>, Stopped> {
        Ok(computer.exchange(message)?.into_iter().collect())
    }

    fn listen(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
}

pub fn first_key(
    key: &PairingKey,
    direction: Direction,
    messages_per_key: u32,
) -> Result<Saved, Stopped> {
    key.start(direction, messages_per_key).ok_or(Stopped("no first key"))
}
