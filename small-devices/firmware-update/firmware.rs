//! The device on a board. The computer plays its radio, over the cable: put yours in its place.

use alloc::string::String;
use core::cell::RefCell;
use core::convert::Infallible;

use bitcoin2050_shrincs::PublicKey;
use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{BLOCK_BYTES, Next, NotTaken, Spare, Updater, version_of};
use crate::on_board::{Computer, Stopped};
use crate::sealed::KEY_BYTES;
use crate::session::Random;

/// The public half of the key that signs the versions. This one is that of an example, whose secret half everybody has: put yours.
pub const PUBLIC_KEY: &[u8] = include_bytes!("example.public");
/// What the computer asks to know which version runs.
pub const WHICH_VERSION: &[u8] = b"which version";
/// What the computer asks when nothing came for a while.
pub const NOTHING_CAME: &[u8] = b"nothing came";
/// What the board says when the new version is there, whole and signed.
pub const STARTS: &str = "the device starts on it";

/// The two halves of the flash: one runs, and the other one waits for the next version.
pub struct Halves<'flash, F, P> {
    /// The version that runs, with its number in its last four bytes.
    pub running: &'flash [u8],
    pub spare: SpareHalf<'flash, F, P>,
    pub public_key: PublicKey,
    /// What this version says of itself.
    pub says: &'static str,
}

/// `random` fills these bytes with the random generator of the chip. `starts` tells the loader of the chip to start on the other half, and
/// restarts.
pub fn run<W: Wire, F: NorFlash, P: Fn(u32, usize) -> &'static [u8]>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    key_start: u32,
    halves: Halves<'_, F, P>,
    mut random: impl FnMut(&mut [u8]),
    mut starts: impl FnMut(),
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let key = computer.pairing_key(flash, key_start)?;
    let version = version_of(halves.running).ok_or(Stopped("a version without a number"))?;
    let mut updater = Updater::new(halves.running, halves.spare, key, halves.public_key);
    loop {
        let heard = match computer.asks()? {
            (Kind::Radio, message) => updater.hear(&message),
            (_, asked) if asked == NOTHING_CAME => updater.ask_again(),
            (_, asked) if asked == WHICH_VERSION => {
                computer.done(alloc::format!("version {version}: {}", halves.says).as_bytes())?;
                continue;
            }
            // Once a day.
            _ => {
                let mut bytes = [0; KEY_BYTES];
                random(&mut bytes);
                let bytes = Random::new(bytes).map_err(|_| Stopped("no random bytes"))?;
                Ok(Next::Say(updater.call(bytes).ok_or(Stopped("the device cannot call"))?))
            }
        };
        let mut said = String::new();
        match heard {
            Ok(Next::Say(message)) => {
                let _nothing = computer.exchange(&message)?;
            }
            Ok(Next::Wait) => {}
            Ok(Next::Start) => {
                computer.done(STARTS.as_bytes())?;
                starts();
                continue;
            }
            // What was written stays, and the device goes on from there when it starts again.
            Err(NotTaken::Flash(_)) => return Err(Stopped("the flash refuses")),
            Err(reason) => said = told_of(&reason),
        }
        computer.done(said.as_bytes())?;
    }
}

fn told_of<E>(reason: &NotTaken<E>) -> String {
    match reason {
        NotTaken::Refused(refusal) => alloc::format!("refused, {refusal}"),
        NotTaken::OldVersion => String::from("refused, it is not newer than the version that runs"),
        NotTaken::NotExpected => String::from("refused, nobody asked for that"),
        NotTaken::Damaged(reason) => {
            alloc::format!("refused, a block for another version: {reason}")
        }
        NotTaken::NotSigned => String::from("refused, it is not signed by you"),
        NotTaken::TooLong => String::from("refused, it is too long for this device"),
        NotTaken::NotWhole => String::from("refused, the blocks do not give what you signed"),
        NotTaken::Flash(_) => String::from("the flash refuses"),
    }
}

/// A word is marked at once: a flash that takes each word twice between two erases does not take four marks in one word.
const MARK_BYTES: usize = 4;
const LARGEST_WRITE_BYTES: usize = 16;

/// The half of the flash that does not run, then the sector of the marks.
pub struct SpareHalf<'flash, F, P> {
    pub flash: &'flash RefCell<F>,
    pub start: u32,
    /// How long this half is.
    pub length: usize,
    pub marks_start: u32,
    /// Gives the flash as the processor reads it: from where, and how many bytes.
    pub in_place: P,
}

impl<F: NorFlash, P> SpareHalf<'_, F, P> {
    /// The version is the first word of the marks.
    fn mark_of(&self, block: u16) -> u32 {
        self.marks_start + ((1 + usize::from(block)) * MARK_BYTES) as u32
    }

    fn word(&self, address: u32) -> Option<u32> {
        let mut word = [0; MARK_BYTES];
        self.flash.borrow_mut().read(address, &mut word).ok()?;
        Some(u32::from_le_bytes(word))
    }
}

impl<F: NorFlash, P: Fn(u32, usize) -> &'static [u8]> Spare for SpareHalf<'_, F, P> {
    type Error = F::Error;

    /// Each block has its mark, and the marks have one sector.
    fn room(&self) -> usize {
        self.length.min((F::ERASE_SIZE / MARK_BYTES - 1) * BLOCK_BYTES)
    }

    fn write(&mut self, block: u16, bytes: &[u8]) -> Result<(), F::Error> {
        let start = self.start + u32::from(block) * F::ERASE_SIZE as u32;
        let mut padded = bytes.to_vec();
        padded.resize(bytes.len().next_multiple_of(LARGEST_WRITE_BYTES), 0xFF);
        let mut flash = self.flash.borrow_mut();
        flash.erase(start, start + F::ERASE_SIZE as u32)?;
        flash.write(start, &padded)
    }

    fn bytes(&self, length: usize) -> &[u8] {
        (self.in_place)(self.start, length)
    }

    fn mark(&mut self, block: u16) -> Result<(), F::Error> {
        self.flash.borrow_mut().write(self.mark_of(block), &[0; MARK_BYTES])
    }

    fn is_marked(&self, block: u16) -> bool {
        self.word(self.mark_of(block)) == Some(0)
    }

    fn version(&self) -> Option<u32> {
        self.word(self.marks_start).filter(|version| *version != u32::MAX)
    }

    fn start(&mut self, version: u32) -> Result<(), F::Error> {
        let mut flash = self.flash.borrow_mut();
        flash.erase(self.marks_start, self.marks_start + F::ERASE_SIZE as u32)?;
        flash.write(self.marks_start, &version.to_le_bytes())
    }
}
