//! In the meter: a month of quarters of an hour in one small report, sent in sealed pieces over a line that is cut now and then.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::fmt;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::numbers;
use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Refusal, Saved, Sealer};

/// A new key for each piece, and the last one is wiped once it is answered: who opens the meter does not read the months before.
pub const MESSAGES_PER_KEY: u32 = 1;
/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. Nobody pays to send them: the server puts them back.
const MAGIC_BYTES: usize = 4;
/// What the modem takes at once.
pub const LARGEST_PIECE_BYTES: usize = 512;
/// In front of each piece, under the seal: which month, how long the report is, and where the piece goes.
pub const HEADER_BYTES: usize = 3 * 2;
/// Then a new message is made. The server may have started again, and lost the answer to this one.
const TRIES_OF_A_MESSAGE: u32 = 3;
/// When nobody answers that many times in a row, the modem sleeps until the next hour: a line that is dead empties no battery, and wears no
/// flash.
const MOST_SILENCES: u32 = 5;
/// A season without a line. After that the oldest month goes: the server sees that its number is missing.
const MOST_WAITING: usize = 3;

/// What a report holds before it is packed, at most, ten times a month of quarters of an hour: the server opens no more.
pub const MOST_REPORT_BYTES: usize = u16::MAX as usize;

/// What a counter of 32 bits leaps when it comes back to zero.
const LEAP_OF_32_BITS: i64 = 1 << 32;

/// Why a month does not leave. It is said here, where the quarters still are.
#[derive(Debug, PartialEq, Eq)]
pub enum NotClosed {
    /// The report is longer than `MOST_REPORT_BYTES`. Send a shorter time.
    TooLong,
    /// A quarter is missing, or one of them counts twice: there would be no bill.
    DoesNotAddUp(DoesNotAddUp),
}

/// In watt-hours.
#[derive(Debug, PartialEq, Eq)]
pub struct DoesNotAddUp {
    pub quarters: i64,
    pub meter: i64,
}

impl fmt::Display for NotClosed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => {
                formatter.write_str("a report has 65,535 bytes at most: send a shorter time")
            }
            Self::DoesNotAddUp(reason) => reason.fmt(formatter),
        }
    }
}

impl fmt::Display for DoesNotAddUp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { quarters, meter } = self;
        write!(formatter, "the quarters add up to {quarters} Wh, and the meter says {meter}")
    }
}

impl core::error::Error for NotClosed {}
impl core::error::Error for DoesNotAddUp {}

/// What the quarters add up to, once the two indexes say the same. After 99,999, a counter of five digits shows 0 again: the last index is then below
/// the first one, and what lacks between them is 100,000.
pub fn consumed(
    first_index: i64,
    last_index: i64,
    quarters: impl Iterator<Item = i32>,
) -> Result<i64, DoesNotAddUp> {
    let quarters: i64 = quarters.map(i64::from).sum();
    let meter = last_index.saturating_sub(first_index);
    let leap = quarters.saturating_sub(meter);
    let is_leap_of_a_counter = leap == LEAP_OF_32_BITS || is_one_and_zeros(leap);
    let came_back_to_zero = last_index < first_index && first_index < leap && is_leap_of_a_counter;
    if quarters == meter || came_back_to_zero {
        return Ok(quarters);
    }
    Err(DoesNotAddUp { quarters, meter })
}

fn is_one_and_zeros(number: i64) -> bool {
    number.checked_ilog10().is_some_and(|zeros| number == 10_i64.pow(zeros))
}

pub struct Meter<K> {
    sealer: Sealer<K>,
    /// The months that the server does not have, the oldest first.
    waiting: VecDeque<Report>,
    /// How much of the first one the server has.
    received: usize,
    tries: u32,
}

struct Report {
    month: u16,
    bytes: Vec<u8>,
}

impl<K: Kept> Meter<K> {
    pub fn new(sealer: Sealer<K>) -> Self {
        Self { sealer, waiting: VecDeque::new(), received: 0, tries: 0 }
    }

    /// On the first of the month: its number, what the meter showed when the last one began and when it ended, in watt-hours, then what each
    /// quarter of an hour consumed. A month whose quarters do not add up to that does not leave, and the error says it.
    pub fn close_month(
        &mut self,
        month: u16,
        first_index: i64,
        last_index: i64,
        quarters: &[i32],
    ) -> Result<(), NotClosed> {
        let numbers = quarters.iter().copied().map(i64::from);
        let content = numbers::large_to_bytes([first_index, last_index].into_iter().chain(numbers));
        if content.len() > MOST_REPORT_BYTES {
            return Err(NotClosed::TooLong);
        }
        consumed(first_index, last_index, quarters.iter().copied())
            .map_err(NotClosed::DoesNotAddUp)?;
        let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
        // The seal covers everything: no need for a second checksum.
        let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
        let bytes = compress(&content, &options).split_off(MAGIC_BYTES);
        // Noise gets longer by some bytes, and the length of what leaves is on two of them.
        if bytes.len() > MOST_REPORT_BYTES {
            return Err(NotClosed::TooLong);
        }
        if self.waiting.len() == MOST_WAITING {
            self.waiting.pop_front();
            (self.received, self.tries) = (0, 0);
        }
        self.waiting.push_back(Report { month, bytes });
        Ok(())
    }

    /// Once the month is closed, then every hour until it gives `true`: the server has everything. `exchange` gives a piece to the modem, and
    /// gives back what came after it. The line may be cut anywhere: the report goes on where it was.
    pub fn send(
        &mut self,
        mut exchange: impl FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<bool, NotSealed<K::Error>> {
        let mut silences = 0;
        while let Some(message) = self.next_message()? {
            let answer = exchange(&message);
            if answer.is_some_and(|answer| self.hear(&answer).is_ok()) {
                silences = 0;
                continue;
            }
            silences += 1;
            if silences == MOST_SILENCES {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The next piece, or the same one when no answer came. None when the server has everything.
    pub fn next_message(&mut self) -> Result<Option<Vec<u8>>, NotSealed<K::Error>> {
        let Some(Report { month, bytes }) = self.waiting.front() else {
            return Ok(None);
        };
        self.tries += 1;
        let may_leave_again = (2..=TRIES_OF_A_MESSAGE).contains(&self.tries);
        if let Some(message) = self.sealer.unanswered().filter(|_| may_leave_again) {
            return Ok(Some(message.to_vec()));
        }
        self.tries = 1;
        let mut piece = Vec::with_capacity(LARGEST_PIECE_BYTES);
        for number in [*month, bytes.len() as u16, self.received as u16] {
            piece.extend(number.to_be_bytes());
        }
        let left = bytes.iter().skip(self.received);
        piece.extend(left.take(LARGEST_PIECE_BYTES - ADDED_BYTES - HEADER_BYTES));
        self.sealer.ask(&piece).map(Some)
    }

    /// The answer of the server says how many bytes it has: the meter goes on from there.
    pub fn hear(&mut self, answer: &[u8]) -> Result<(), Refusal> {
        let received = self.sealer.open_salted_answer(answer)?;
        let received = received.as_slice().try_into().map_err(|_| Refusal::TooShort)?;
        self.received = usize::from(u16::from_be_bytes(received));
        self.tries = 0;
        if self.waiting.front().is_some_and(|report| report.bytes.len() <= self.received) {
            self.waiting.pop_front();
            self.received = 0;
        }
        Ok(())
    }

    /// The months that the server does not have yet. They are in the memory alone: keep their quarters in your flash, and after a cut of power close
    /// these months again.
    pub fn waiting(&self) -> impl Iterator<Item = u16> + '_ {
        self.waiting.iter().map(|report| report.month)
    }

    /// What a thief finds in the meter, beside the months that wait.
    pub fn memory(&self) -> &Saved {
        self.sealer.saved()
    }
}
