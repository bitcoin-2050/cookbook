//! On your side: makes an update once, for all the devices that run the same version, then gives it to each under a key of its own.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;

use bitcoin2050_shrincs::{SecretKey, sign_stateless};
use bitcoin2050_zstd::{
    CompressionLevel, CompressionParameters, DecoderLimits, compress_against, decompress_against,
};
use sha2::{Digest, Sha256};

use crate::device::{BLOCK_BYTES, NUMBER_BYTES, PURPOSE, version_of};
use crate::sealed::{Direction, KEY_BYTES, PairingKey, Refusal};
use crate::session::{Answering, Random, Received};

/// Made once and sent to everybody: it may take its time.
const LEVEL: i32 = 19;
const MAGIC_BYTES: usize = 4;

pub struct Release {
    pub older_version: u32,
    /// The number of the version, its length and its digest, then the signature of these three.
    pub offer: Vec<u8>,
    /// One for each block of the new version, in order. Each is opened without the others.
    pub blocks: Vec<Vec<u8>>,
    pub length: usize,
}

/// The number of a version goes at its end: the device reads it there.
pub fn numbered(program: &[u8], version: u32) -> Vec<u8> {
    [program, &version.to_be_bytes()].concat()
}

/// `older` and `newer` are two programs with their numbers, and `room` what a half of the flash holds in your devices.
pub fn release(
    older: &[u8],
    newer: &[u8],
    room: usize,
    secret_key: &SecretKey,
) -> Result<Release, Box<dyn Error>> {
    let (older_version, version) =
        version_of(older).zip(version_of(newer)).ok_or("a version without a number")?;
    if version <= older_version {
        return Err(format!("version {version} is not newer than {older_version}").into());
    }
    if newer.len() > room {
        let length = newer.len();
        return Err(format!(
            "version {version} has {length} bytes, and a device has room for {room}"
        )
        .into());
    }
    let mut offer = version.to_be_bytes().to_vec();
    offer.extend(u32::try_from(newer.len())?.to_be_bytes());
    offer.extend(Sha256::digest(newer));
    let offer = sign(&offer, secret_key)?;
    Ok(Release { older_version, offer, blocks: blocks(older, newer)?, length: newer.len() })
}

/// What the devices verify before they erase anything, with its signature behind it.
pub fn sign(offer: &[u8], secret_key: &SecretKey) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut fresh = [0; 16];
    getrandom::fill(&mut fresh)?;
    let signature = sign_stateless(offer, PURPOSE, secret_key, Some(&fresh))?;
    Ok([offer, signature.as_bytes()].concat())
}

/// What changed in each block, for a device that has the older version. Most of the time, what looks new was only moved.
pub fn blocks(older: &[u8], newer: &[u8]) -> Result<Vec<Vec<u8>>, Box<dyn Error>> {
    let parameters = CompressionParameters::new(CompressionLevel::new(LEVEL)?);
    let limits = DecoderLimits::for_output((NUMBER_BYTES + BLOCK_BYTES) as u64);
    let mut messages = Vec::new();
    for (number, block) in newer.chunks(BLOCK_BYTES).enumerate() {
        let number = u16::try_from(number).map_err(|_| "a version has 65,535 blocks at most")?;
        let numbered = [&number.to_be_bytes(), block].concat();
        let mut frame = compress_against(&numbered, older, &parameters);
        // Better to know it here than from ten thousand devices.
        if decompress_against(&frame, older, &limits)? != numbered {
            return Err(format!("block {number} does not give the new version").into());
        }
        messages.push(frame.split_off(MAGIC_BYTES));
    }
    Ok(messages)
}

pub struct Server {
    release: Release,
    devices: BTreeMap<u32, Answering>,
}

impl Server {
    pub fn new(release: Release) -> Self {
        Self { release, devices: BTreeMap::new() }
    }

    pub fn pair(&mut self, device: u32, key: PairingKey) {
        self.devices.insert(device, Answering::new(key, Direction::ToDevice));
    }

    /// A device that was lost or stolen. It gets nothing more.
    pub fn forget(&mut self, device: u32) {
        self.devices.remove(&device);
    }

    /// What to send back to this device: the answer to its call, the offer, or the blocks that it asks for.
    pub fn receive(&mut self, device: u32, message: &[u8]) -> Result<Vec<Vec<u8>>, Box<dyn Error>> {
        let line = self.devices.get_mut(&device).ok_or("a device that is not ours")?;
        let mut random = [0; KEY_BYTES];
        getrandom::fill(&mut random)?;
        let random = Random::new(random).map_err(|_| "the system gives no random bytes")?;
        let older_version = self.release.older_version.to_be_bytes();
        let asked = match line.open_if(message, &random, |version| version == older_version) {
            Ok(Received::Call { answer, .. }) => return Ok(vec![answer]),
            Ok(Received::Message { content, .. }) => content,
            // Another version runs there: this update is not for it.
            Err(Refusal::Unwanted) => return Ok(Vec::new()),
            Err(refusal) => return Err(refusal.into()),
        };
        let mut said = Vec::new();
        if asked.is_empty() {
            said.push(line.seal(&self.release.offer).map_err(|_| "no session with this device")?);
        }
        for number in asked.as_chunks::<NUMBER_BYTES>().0 {
            let number = usize::from(u16::from_be_bytes(*number));
            let block = self.release.blocks.get(number).ok_or("a block that does not exist")?;
            said.push(line.seal(block).map_err(|_| "no session with this device")?);
        }
        Ok(said)
    }
}
