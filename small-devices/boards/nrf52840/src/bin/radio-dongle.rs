//! A radio for a computer: the ground station of a drone, or the ears of a stranger. It gives to the computer all that it hears, and says at once
//! what the computer answers. It has no key: the computer has them.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../radio.rs"]
mod radio;
#[path = "../../../../shared/sealed.rs"]
mod sealed;

use cable::Wire;
use on_board::{Computer, Stopped};
use radio::{LISTENS, Radio};

const HEAP_BYTES: usize = 16 * 1024;

#[cortex_m_rt::entry]
fn main() -> ! {
    let chip = chip::start();
    let _stopped = listen(&mut Computer(chip.cable), &mut Radio::new(chip.radio));
    chip::start_again()
}

fn listen<W: Wire>(computer: &mut Computer<W>, radio: &mut Radio) -> Result<(), Stopped> {
    // The computer says when it is there.
    let _ready = computer.asks()?;
    computer.done(b"")?;
    loop {
        if let Some(packet) = radio.receive(LISTENS)
            && let Some(answer) = computer.exchange(&packet)?
        {
            radio.send(&answer);
        }
    }
}
