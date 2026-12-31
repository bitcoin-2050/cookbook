//! At the company: puts the pieces together, and verifies that the month adds up before it makes a bill.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::path::Path;

use bitcoin2050_zstd::{DecoderLimits, decompress};

use crate::device::{HEADER_BYTES, MESSAGES_PER_KEY, MOST_REPORT_BYTES, consumed};
use crate::key_files::KeptLine;
use crate::numbers;
use crate::sealed::{Direction, Kept, Opener, SALT_BYTES, Saved};

/// The four bytes that start every zstd frame, and that the meter does not send.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

/// A month, as the meter counted it, in watt-hours.
#[derive(Debug, PartialEq, Eq)]
pub struct Month {
    pub number: u16,
    /// Above the last one when the counter came back to zero.
    pub first_index: i64,
    pub last_index: i64,
    /// What the quarters add up to, and the counter with them.
    pub consumed: i64,
    pub quarters: Vec<i32>,
}

/// A report, as far as it came.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub month: u16,
    /// How long it is once it is whole.
    pub length: u16,
    pub bytes: Vec<u8>,
}

impl Report {
    pub fn is_whole(&self) -> bool {
        self.length > 0 && self.bytes.len() == usize::from(self.length)
    }

    /// For your database: one field holds it.
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.month.to_be_bytes()[..], &self.length.to_be_bytes(), &self.bytes].concat()
    }

    /// What `to_bytes` gave. Nothing for other bytes.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (month, bytes) = bytes.split_first_chunk()?;
        let (length, bytes) = bytes.split_first_chunk()?;
        let length = u16::from_be_bytes(*length);
        let is_a_part = bytes.len() <= usize::from(length);
        is_a_part.then(|| Self { month: u16::from_be_bytes(*month), length, bytes: bytes.to_vec() })
    }

    /// The month, once every byte is here.
    pub fn open(&self) -> Result<Month, Box<dyn Error>> {
        if !self.is_whole() {
            return Err(format!("{} bytes of {} came", self.bytes.len(), self.length).into());
        }
        let limits = DecoderLimits::for_output(MOST_REPORT_BYTES as u64);
        let opened = decompress(&[&MAGIC, self.bytes.as_slice()].concat(), &limits, None)?;
        let numbers =
            numbers::large_from_bytes(&opened).ok_or("a report with a part of a number")?;
        let ([first_index, last_index], quarters) =
            numbers.split_first_chunk().ok_or("a report without its two indexes")?;
        let quarters: Vec<i32> =
            quarters.iter().map(|quarter| i32::try_from(*quarter)).collect::<Result<_, _>>()?;

        let (first_index, last_index) = (*first_index, *last_index);
        let consumed = consumed(first_index, last_index, quarters.iter().copied())?;
        Ok(Month { number: self.month, first_index, last_index, consumed, quarters })
    }
}

/// One for each meter. Keep it when the line is cut.
pub struct Receiving<K> {
    opener: Opener,
    pub kept: K,
    report: Report,
}

impl Receiving<KeptLine> {
    /// When your server starts, for the first time or not. `key_file` is the key of this meter, that `device-keys` made, and `report` what your
    /// database holds of the month that comes.
    pub fn beside(key_file: &Path, report: Report) -> Result<Self, Box<dyn Error>> {
        let (saved, kept) = KeptLine::beside(key_file, Direction::FromDevice, MESSAGES_PER_KEY)?;
        Ok(Self::new(saved, kept, report))
    }
}

impl<K: Kept<Error: Error + 'static>> Receiving<K> {
    /// `saved` is what the pairing gave, or what `kept` wrote last, and `report` what your database holds of the month that comes: `Report::default()` when
    /// it has none.
    pub fn new(saved: Saved, kept: K, report: Report) -> Self {
        Self { opener: Opener::at_home(saved), kept, report }
    }

    /// Takes a piece, and gives the answer to send back at once: how many bytes are here. `write` puts the report in your database before that, as far as it
    /// came, and the month once it is whole. When it gives an error, a disk that is full for example, there is no answer, and the meter says this
    /// piece again. A piece that a stranger made or changed gets none either.
    pub fn receive_in_database(
        &mut self,
        message: &[u8],
        write: impl FnOnce(&Report) -> Result<(), Box<dyn Error>>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        // The meter did not hear the answer. A server that has lost its report does not say that it is here.
        let has_a_report = self.report.length > 0;
        if let Some(answer) = self.opener.answer_again(message).filter(|_| has_a_report) {
            return Ok(answer.to_vec());
        }
        let before = self.opener.saved().clone();
        let piece = self.opener.open(message)?;
        let report = self.report_with(&piece)?;
        if let Err(error) = write(&report) {
            self.opener = Opener::at_home(before); // it opens again when it comes again
            return Err(error);
        }
        self.report = report;
        // The day when the disk of the server is put back as it was, this piece comes again, and the count is another one.
        let mut salt = [0; SALT_BYTES];
        getrandom::fill(&mut salt)?;
        let received = u16::try_from(self.report.bytes.len())?.to_be_bytes();
        // The report is in your database. This now writes in `kept` that the piece came, before it gives the answer.
        Ok(self.opener.answer_salted(salt, &received, &mut self.kept)?)
    }

    /// The same without a database, to try it: the report stays in the memory, and the meter forgets a month that a server which stops then loses.
    pub fn receive(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        self.receive_in_database(message, |_| Ok(()))
    }

    /// The report once this piece is at its place.
    fn report_with(&self, piece: &[u8]) -> Result<Report, Box<dyn Error>> {
        let (header, bytes) =
            piece.split_first_chunk::<HEADER_BYTES>().ok_or("a piece without its place")?;
        let [month, length, place] =
            [0, 2, 4].map(|start| u16::from_be_bytes([header[start], header[start + 1]]));
        let mut report = if place == 0 || month != self.report.month {
            // A new month, or the same one from its start. A server that lost its report has nothing of it yet, and says so.
            Report { month, length, bytes: Vec::new() }
        } else {
            self.report.clone()
        };
        if usize::from(place) == report.bytes.len() {
            report.bytes.extend(bytes);
        }
        Ok(report)
    }

    /// What came of the month.
    pub fn report(&self) -> &Report {
        &self.report
    }

    /// The month, once every byte is here.
    pub fn month(&self) -> Result<Month, Box<dyn Error>> {
        self.report.open()
    }
}
