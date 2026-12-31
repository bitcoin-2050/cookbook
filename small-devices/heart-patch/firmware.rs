//! The patch on a board. The computer plays its sensor and its radio, over the cable: put yours in their place.

use alloc::vec::Vec;
use core::cell::RefCell;
use core::convert::Infallible;

use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{Found, MESSAGES_PER_KEY, NotHeard, NotKept, Patch, Store};
use crate::on_board::{Computer, Stopped};
use crate::sealed::{Kept, Sealer};

/// What the patch says when its chip is full.
pub const NO_ROOM: &[u8] = b"no room: take the phone back";
/// What it says when its chip does not keep the packets any more. It goes on with the next ones.
pub const WORN_OUT: &[u8] = b"the chip is worn out: change the patch";

/// Where things are in the flash.
pub struct Places {
    /// The two sectors of its key.
    pub keys_start: u32,
    pub packets_start: u32,
    /// One sector each.
    pub packets: u32,
}

pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    places: &Places,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let (key, sectors) = computer.present_key(flash, places.keys_start, MESSAGES_PER_KEY)?;
    let sealer = Sealer::new(key, sectors);
    let mut store = Packets { flash, start: places.packets_start, count: places.packets };
    if sealer.next_number() == 0 {
        // This patch was just paired: what its chip holds is of another patient.
        store.erase().map_err(|_| Stopped("the chip is not erased"))?;
    }
    let patch = Patch::new(store, sealer);
    let mut patch = patch.map_err(|_| Stopped("the flash is not read"))?;
    loop {
        let (kind, content) = computer.asks()?;
        let mut said: &[u8] = b"";
        if kind == Kind::Measure {
            // Every ten seconds, 2,500 measures.
            let (measures, _) = content.as_chunks();
            let measures: Vec<i16> = measures.iter().copied().map(i16::from_le_bytes).collect();
            match patch.add(&measures) {
                Ok(()) => {}
                Err(NotKept::NoRoom) => said = NO_ROOM,
                Err(NotKept::Store(_) | NotKept::WornOut) => said = WORN_OUT,
                Err(NotKept::NotSealed(reason)) => return Err(reason.into()),
            }
        } else {
            said = send_what_waits(&mut patch, &mut computer)?;
        }
        computer.done(said)?;
    }
}

/// The radio wakes up, and sleeps again when the phone has everything, or says nothing that counts. Gives what there is to tell the patient.
fn send_what_waits<W: Wire, S: Store, K: Kept>(
    patch: &mut Patch<S, K>,
    computer: &mut Computer<W>,
) -> Result<&'static [u8], Stopped> {
    loop {
        let packet = match patch.to_send() {
            Ok(Some(packet)) => packet,
            Ok(None) => return Ok(b""),
            Err(_) => return Ok(WORN_OUT),
        };
        let answer = computer.exchange(&packet)?.unwrap_or_default();
        match patch.hear(&answer) {
            Ok(()) => {}
            Err(NotHeard::Store(_)) => return Ok(WORN_OUT),
            Err(NotHeard::NoReceipt) => return Ok(b""), // the same packet leaves in ten seconds
        }
    }
}

/// The length of the packet, its number, the same number with every bit turned, then ones until the phone has it. It goes in front of the
/// packet, and is written after it: cut anywhere, the two numbers do not go together. In front of a sector that is worn out, there are only zeros.
const HEADER_WORDS: usize = 4;
const HEADER_BYTES: usize = HEADER_WORDS * WORD_BYTES;
const WORD_BYTES: usize = 4;
const RECEIVED: usize = 3 * WORD_BYTES;

/// The packets, one in each sector of a flash.
pub struct Packets<'flash, F> {
    pub flash: &'flash RefCell<F>,
    pub start: u32,
    pub count: u32,
}

impl<F: NorFlash> Packets<'_, F> {
    fn erase(&mut self) -> Result<(), F::Error> {
        self.flash.borrow_mut().erase(self.start, self.address(self.count))
    }

    fn address(&self, place: u32) -> u32 {
        self.start + place * F::ERASE_SIZE as u32
    }

    fn header(&self, place: u32) -> Result<[u32; HEADER_WORDS], F::Error> {
        let mut words = [0; HEADER_WORDS];
        for (word, address) in words.iter_mut().zip((self.address(place)..).step_by(WORD_BYTES)) {
            let mut bytes = [0; WORD_BYTES];
            self.flash.borrow_mut().read(address, &mut bytes)?;
            *word = u32::from_le_bytes(bytes);
        }
        Ok(words)
    }
}

impl<F: NorFlash> Store for Packets<'_, F> {
    type Error = F::Error;

    fn packets(&self) -> u32 {
        self.count
    }

    fn packet_bytes(&self) -> usize {
        F::ERASE_SIZE - HEADER_BYTES
    }

    fn write(&mut self, place: u32, number: u32, packet: &[u8]) -> Result<(), F::Error> {
        let start = self.address(place);
        let mut padded = packet.to_vec();
        padded.resize(packet.len().next_multiple_of(HEADER_BYTES), 0xFF);
        let header = [packet.len() as u32, number, !number].map(u32::to_le_bytes).concat();
        let mut flash = self.flash.borrow_mut();
        flash.erase(start, start + F::ERASE_SIZE as u32)?;
        flash.write(start + HEADER_BYTES as u32, &padded)?;
        flash.write(start, &header)
    }

    fn read(&self, place: u32) -> Result<Vec<u8>, F::Error> {
        let [length, ..] = self.header(place)?;
        let mut packet = alloc::vec![0; (length as usize).min(self.packet_bytes())];
        let start = self.address(place) + HEADER_BYTES as u32;
        self.flash.borrow_mut().read(start, &mut packet)?;
        Ok(packet)
    }

    fn mark_received(&mut self, place: u32) -> Result<(), F::Error> {
        self.flash.borrow_mut().write(self.address(place) + RECEIVED as u32, &[0; WORD_BYTES])
    }

    fn mark_worn_out(&mut self, place: u32) -> Result<(), F::Error> {
        self.flash.borrow_mut().write(self.address(place), &[0; HEADER_BYTES])
    }

    fn find(&self, place: u32) -> Result<Found, F::Error> {
        let header = self.header(place)?;
        let [length, number, turned, received] = header;
        if header == [0; HEADER_WORDS] {
            return Ok(Found::WornOut);
        }
        if turned != !number || length as usize > self.packet_bytes() {
            return Ok(Found::Nothing);
        }
        Ok(Found::Packet { number, is_received: received != u32::MAX })
    }
}
