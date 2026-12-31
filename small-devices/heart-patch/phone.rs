//! On the phone: every packet at its place, whatever the radio, the strangers and the restarts do.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::ops::Range;
use std::time::Duration;

use bitcoin2050_zstd::{DecoderLimits, decompress};
use sha2::{Digest, Sha256};

use crate::device::{MEASURES_PER_SECOND, MOST_OPENED_BYTES, TIME_BYTES};
use crate::numbers;
use crate::sealed::{KEY_BYTES, Kept, Opener, Receipt, Saved};

/// The four bytes that start every zstd frame, and that the patch does not send.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

/// What a packet holds: ten seconds of heart, or five when an electrode came off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    /// How many measures there were before it, since the patch was put on.
    pub start: u64,
    pub count: u64,
    /// Empty once your file has them.
    pub measures: Vec<i16>,
}

impl Packet {
    /// When it begins, since the patch was put on.
    pub fn began(&self) -> Duration {
        time_of(self.start)
    }
}

fn time_of(measured: u64) -> Duration {
    Duration::from_millis(measured.saturating_mul(1_000) / MEASURES_PER_SECOND)
}

/// All that a patch recorded. Keep it in a file, all three parts of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heart {
    /// Of which patch: what `PairingKey::mark` gives. It says nothing of the key.
    pub patch: [u8; KEY_BYTES],
    /// By their number. When the application starts, take them from the rows of your file: it has the last one, that this heart may lack.
    pub packets: BTreeMap<u32, Packet>,
    /// The answer to each packet, by the SHA-256 of the packet. The patch may ask again for an old one: its chip was worn out where it wrote that the
    /// phone has it. The key that made this answer is gone.
    pub receipts: BTreeMap<[u8; 32], [u8; Receipt::BYTES]>,
}

impl Heart {
    /// That of a new patch.
    pub fn of(patch: [u8; KEY_BYTES]) -> Self {
        Self { patch, packets: BTreeMap::new(), receipts: BTreeMap::new() }
    }
}

/// This heart was recorded by another patch than the one that this key speaks with.
#[derive(Debug, PartialEq, Eq)]
pub struct OtherPatch;

impl fmt::Display for OtherPatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("this heart is of another patch: a new patch starts a new file")
    }
}

impl Error for OtherPatch {}

pub struct Phone<K> {
    opener: Opener,
    pub kept: K,
    heart: Heart,
}

impl<K: Kept<Error: Error + 'static>> Phone<K> {
    /// `patch` is the mark of its pairing key, `saved` what the pairing gave, or what `kept` wrote last, and `heart` what your file holds: this is
    /// all that the application needs when the system has closed it, and it starts again. A new patch counts its packets from zero, and would write
    /// over the heart of the one before: it takes a file of its own.
    pub fn new(
        patch: [u8; KEY_BYTES],
        saved: Saved,
        kept: K,
        heart: Heart,
    ) -> Result<Self, OtherPatch> {
        if heart.patch != patch {
            return Err(OtherPatch);
        }
        Ok(Self { opener: Opener::at_home(saved), kept, heart })
    }

    /// Takes a packet, and gives the receipt to send back at once: without it, the patch keeps this packet, and sends it again. What a stranger
    /// made or changed gets none. The heart stays in the memory, to try it: an application that closes loses what the patch has thrown away.
    pub fn receive(&mut self, packet: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        self.receive_with(packet, |_, _| Ok(()))
    }

    /// The same, for a week, which is 300 MB. `write` puts the measures in your file, under the number of their packet, and they do not stay in the memory. When
    /// it gives an error, a disk that is full for example, there is no receipt, and the patch sends this packet again.
    pub fn receive_in_file(
        &mut self,
        packet: &[u8],
        write: impl FnOnce(u32, &Packet) -> Result<(), Box<dyn Error>>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        self.receive_with(packet, |number, packet| {
            write(number, packet)?;
            packet.measures = Vec::new();
            Ok(())
        })
    }

    fn receive_with(
        &mut self,
        packet: &[u8],
        keep: impl FnOnce(u32, &mut Packet) -> Result<(), Box<dyn Error>>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let digest = Sha256::digest(packet).into();
        if let Some(receipt) = self.heart.receipts.get(&digest) {
            return Ok(receipt.to_vec()); // the patch did not hear it, or could not write that it did
        }
        let receipt = match self.opener.answer_again(packet) {
            Some(receipt) => receipt.to_vec(),
            None => self.take(packet, keep)?,
        };
        self.heart.receipts.insert(digest, receipt.as_slice().try_into()?);
        Ok(receipt)
    }

    fn take(
        &mut self,
        packet: &[u8],
        keep: impl FnOnce(u32, &mut Packet) -> Result<(), Box<dyn Error>>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let before = self.opener.saved().clone();
        let (number, mut packet) = unpack(&self.opener.open(packet)?)?;
        if let Err(error) = keep(number, &mut packet) {
            self.opener = Opener::at_home(before); // it opens again when it comes again
            return Err(error);
        }
        self.heart.packets.insert(number, packet);
        // The measures are in your file. `answer` now writes in `kept` that they came, before it gives the receipt.
        Ok(self.opener.answer(b"", &mut self.kept)?)
    }

    /// Everything since the patch was put on.
    pub fn heart(&self) -> &Heart {
        &self.heart
    }

    /// When the heart is not known, since the patch was put on: the patch had no room, or its chip did not keep these packets, or its battery was changed. Tell
    /// it to the doctor.
    pub fn holes(&self) -> Vec<Range<Duration>> {
        let mut holes = Vec::new();
        let mut end = 0;
        for packet in self.heart.packets.values() {
            if packet.start > end {
                holes.push(time_of(end)..packet.began());
            }
            end = packet.start + packet.count;
        }
        holes
    }

    /// How many packets never came, before the last one that did.
    pub fn missing(&self) -> usize {
        let packets = &self.heart.packets;
        let last = packets.last_key_value().map_or(0, |(number, _)| *number as usize + 1);
        last - packets.len()
    }
}

/// The number of a packet, and what it holds.
fn unpack(packed: &[u8]) -> Result<(u32, Packet), Box<dyn Error>> {
    let limits = DecoderLimits::for_output(MOST_OPENED_BYTES as u64);
    let content = decompress(&[&MAGIC, packed].concat(), &limits, None)?;
    let (number, rest) = content.split_first_chunk().ok_or("a packet without a number")?;
    let (start, measures) =
        rest.split_first_chunk::<TIME_BYTES>().ok_or("a packet without a time")?;
    let measures: Vec<[i32; 1]> =
        numbers::from_bytes(measures).ok_or("a packet with a part of a measure")?;
    let measures: Result<Vec<i16>, _> =
        measures.into_iter().map(|[measure]| i16::try_from(measure)).collect();
    let measures = measures?;
    let (start, count) = (u64::from_be_bytes(*start), measures.len() as u64);
    Ok((u32::from_be_bytes(*number), Packet { start, count, measures }))
}
