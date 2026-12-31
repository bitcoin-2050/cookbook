//! Stands for the sensors, the radio and the flash, which a computer does not have. The same values come at each run.

#![allow(dead_code, reason = "each device takes what it needs")]

use alloc::rc::Rc;
use core::cell::RefCell;
use core::convert::Infallible;
use std::error::Error;

use crate::sealed::{KEY_BYTES, Kept, PairingKey, Saved};

pub struct Simulated(u64);

impl Simulated {
    /// Another `seed` gives other values.
    pub fn new(seed: u64) -> Self {
        // Spread over 64 bits: from a small number, the first values would all be 0.
        Self((seed + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    /// A number from 0 to `limit`, which never comes.
    pub fn below(&mut self, limit: u32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) % u64::from(limit)) as i32
    }

    /// What a sensor adds to the truth: nearly nothing most of the time, up to twice `width` now and then.
    pub fn noise(&mut self, width: u32) -> i32 {
        let sum: i32 = (0..4).map(|_| self.below(2 * width + 1) - width.cast_signed()).sum();
        sum / 2
    }
}

/// The sector of flash that keeps the present key. A copy of it is the same sector: it survives a restart.
#[derive(Clone)]
pub struct Flash(Rc<RefCell<Saved>>);

impl Flash {
    pub fn new(saved: Saved) -> Self {
        Self(Rc::new(RefCell::new(saved)))
    }

    pub fn saved(&self) -> Saved {
        self.0.borrow().clone()
    }
}

impl Kept for Flash {
    type Error = Infallible;

    fn write(&mut self, saved: &Saved) -> Result<(), Infallible> {
        // Through its bytes, as in a true one: what they do not say is lost.
        if let Ok(written) = Saved::from_bytes(&saved.to_bytes()) {
            *self.0.borrow_mut() = written;
        }
        Ok(())
    }
}

/// The random generator of the system, in the place of that of the chip.
pub fn random_bytes() -> Result<[u8; KEY_BYTES], Box<dyn Error>> {
    let mut bytes = [0; KEY_BYTES];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

/// The key that both ends received by cable, a new one at each run.
pub fn pairing_key() -> Result<PairingKey, Box<dyn Error>> {
    let key = PairingKey::new(&random_bytes()?);
    Ok(key.map_err(|_| "the system gives no random bytes")?)
}
