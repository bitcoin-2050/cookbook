//! The reader on a board, with an EEPROM of 32 KB on two wires. The computer plays the sensor and the screen, over the cable: put yours in
//! their place.

use alloc::vec::Vec;
use core::cell::RefCell;
use core::convert::Infallible;

use embedded_hal::i2c::I2c;
use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{Day, Diary, MEMORY_BYTES, MESSAGES_PER_KEY, NotWritten};
use crate::key_sectors::{KeySectors, SECTORS};
use crate::numbers;
use crate::on_board::{Computer, Stopped, first_key};
use crate::sealed::{Direction, Kept, Sealer};

/// What the computer asks to see the screen.
pub const SCREEN: &[u8] = b"screen";
/// How much of the memory the board gives at once, over the cable.
pub const COPIED_BYTES: usize = 1024;

/// `keys_start` is where four sectors start in the flash: the key of the next day, then that of the oldest day on the screen.
pub fn run<W: Wire, F: NorFlash, I: I2c>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    keys_start: u32,
    mut eeprom: Eeprom<I>,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let not_read = |_| Stopped("the flash is not read");
    let shown_start = keys_start + SECTORS * F::ERASE_SIZE as u32;
    let (mut next_sectors, next_key) = KeySectors::open(flash, keys_start).map_err(not_read)?;
    let (mut shown_sectors, shown) = KeySectors::open(flash, shown_start).map_err(not_read)?;
    let (next_key, shown) = if let Some(both) = next_key.zip(shown) {
        computer.starts_again()?;
        both
    } else {
        let first = first_key(&computer.pair()?, Direction::FromDevice, MESSAGES_PER_KEY)?;
        shown_sectors.write(&first)?;
        next_sectors.write(&first)?;
        computer.done(b"")?;
        (first.clone(), first)
    };
    let sealer = Sealer::new(next_key, next_sectors);
    let mut diary = Diary::new(&eeprom.read()?, sealer, shown, shown_sectors);
    loop {
        let mut said = Vec::new();
        match computer.asks()? {
            // At midnight: the number of the day, then its measures.
            (Kind::Measure, content) => {
                let rows: Vec<[i32; 1]> = numbers::from_bytes(&content).unwrap_or_default();
                let mut rows = rows.into_iter().map(|[number]| number);
                let number =
                    rows.next().and_then(|number| u16::try_from(number).ok()).unwrap_or_default();
                let day = Day { number, measures: rows.collect() };
                let mut is_written = true;
                match diary.add(&day, |place, byte| is_written &= eeprom.write(place, byte).is_ok())
                {
                    Ok(()) => {}
                    Err(NotWritten::TooLong) => return Err(Stopped("a day too long")),
                    Err(NotWritten::NotSealed(reason)) => return Err(reason.into()),
                }
                if !is_written {
                    return Err(Stopped("the memory does not answer"));
                }
            }
            (_, asked) if asked == SCREEN => {
                let memory = eeprom.read()?;
                let days = diary.last_days(&memory);
                let numbers: Vec<[i32; 1]> = days.map(|day| [i32::from(day.number)]).collect();
                said = numbers::to_bytes(&numbers);
            }
            // The computer copies the memory, as the doctor does: from which byte, on four bytes.
            (_, place) => {
                let place = place.try_into().map_or(0, u32::from_be_bytes) as usize;
                let memory = eeprom.read()?;
                said.extend(memory.iter().skip(place).take(COPIED_BYTES));
            }
        }
        computer.done(&said)?;
    }
}

/// A 24LC256 with its three address pins on the ground, or any other one of this family.
pub struct Eeprom<I>(pub I);

const EEPROM: u8 = 0x50;
/// It writes a byte in five milliseconds at most, and does not answer meanwhile.
const MOST_TRIES: usize = 1_000;

impl<I: I2c> Eeprom<I> {
    /// The whole memory: 32 KB more in the memory of the chip, while the reader looks for its days.
    pub fn read(&mut self) -> Result<Vec<u8>, Stopped> {
        let mut memory = alloc::vec![0; MEMORY_BYTES];
        self.answers(|wires| wires.write_read(EEPROM, &[0, 0], &mut memory))?;
        Ok(memory)
    }

    pub fn write(&mut self, place: usize, byte: u8) -> Result<(), Stopped> {
        let [high, low] = (place as u16).to_be_bytes();
        self.answers(|wires| wires.write(EEPROM, &[high, low, byte]))
    }

    fn answers(
        &mut self,
        mut ask: impl FnMut(&mut I) -> Result<(), I::Error>,
    ) -> Result<(), Stopped> {
        let is_done = (0..MOST_TRIES).any(|_| ask(&mut self.0).is_ok());
        if is_done { Ok(()) } else { Err(Stopped("the memory does not answer")) }
    }
}
