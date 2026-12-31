//! The cable between a board and your computer, which plays the sensors and the radio while you try. It is a serial port, with one frame
//! after the other: what it is, its length, then what it holds. The computer speaks first, and the board says when it is done.

#![allow(dead_code, reason = "each end takes what it needs")]

use alloc::vec::Vec;

/// In front of each frame: what it is, its length on two bytes, then a check, so that nothing else looks like the start of a frame.
const HEADER_BYTES: usize = 1 + 2 + 1;

/// What a frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// From the computer: is a board there? The board gives back what this frame holds.
    Hello = b'H' as isize,
    /// The board is there, and has its key. It says it when it starts too, with nothing in the frame.
    HasAKey = b'Y' as isize,
    /// The same, and it waits for its key.
    HasNoKey = b'N' as isize,
    /// From the computer, once: the pairing key.
    Key = b'K' as isize,
    /// From the computer: what the sensors measure.
    Measure = b'M' as isize,
    /// From the computer: do what the device does from time to time. Each recipe says what.
    Do = b'D' as isize,
    /// From the board, a message that its radio must send. From the computer, what this radio hears: empty for nothing.
    Radio = b'R' as isize,
    /// From the board: it waits for the next frame. This one may hold what the device says.
    Done = b'.' as isize,
}

const KINDS: [Kind; 8] = [
    Kind::Hello,
    Kind::HasAKey,
    Kind::HasNoKey,
    Kind::Key,
    Kind::Measure,
    Kind::Do,
    Kind::Radio,
    Kind::Done,
];

/// A serial port. Both functions come back when all the bytes went through.
pub trait Wire {
    type Error;

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), Self::Error>;
    fn write(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;
}

pub struct Cable<W>(pub W);

impl<W: Wire> Cable<W> {
    /// A frame holds 65,535 bytes at most: what comes after is not said.
    pub fn say(&mut self, kind: Kind, content: &[u8]) -> Result<(), W::Error> {
        let length = u16::try_from(content.len()).unwrap_or(u16::MAX);
        let [high, low] = length.to_be_bytes();
        let kind = kind as u8;
        let mut frame = Vec::from([kind, high, low, check_of([kind, high, low])]);
        frame.extend(content.iter().take(usize::from(length)));
        self.0.write(&frame)
    }

    /// What is no frame is dropped: one end may start in the middle of what the other says.
    pub fn hear(&mut self) -> Result<(Kind, Vec<u8>), W::Error> {
        let mut header = [0; HEADER_BYTES];
        self.0.read(&mut header)?;
        let (kind, length) = loop {
            if let Some(known) = frame_of(header) {
                break known;
            }
            header.rotate_left(1);
            self.0.read(&mut header[HEADER_BYTES - 1..])?;
        };
        let mut content = alloc::vec![0; length];
        if length > 0 {
            self.0.read(&mut content)?;
        }
        Ok((kind, content))
    }
}

fn frame_of(header: [u8; HEADER_BYTES]) -> Option<(Kind, usize)> {
    let [kind, high, low, check] = header;
    let known = KINDS.into_iter().find(|known| *known as u8 == kind)?;
    let is_a_frame = check == check_of([kind, high, low]);
    is_a_frame.then_some((known, usize::from(u16::from_be_bytes([high, low]))))
}

fn check_of(header: [u8; HEADER_BYTES - 1]) -> u8 {
    !header.into_iter().fold(0, |sum, byte| sum ^ byte)
}
