//! Which old blocks of Bitcoin a node keeps, for the room that it has, and what it tells its peers.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ops::RangeInclusive;

use bitcoin2050_partial_archives::{ArchiveAnnouncement, ArchiveClasses, UnitSize};

/// How many classes, and the most that one weighs, in gigabytes: the table of the crate, at the height 980,877.
const SIZES_GB: [(u16, u32); 4] = [(1, 792), (10, 82), (20, 43), (40, 23)];
/// What any node may be asked for, whatever its class (BIP159).
pub const LAST_BLOCKS: u32 = 288;

/// One class, of the smallest number of classes that fits in `gigabytes`. Without a class, one is drawn: nodes must not all keep the same
/// part.
pub fn classes_for(gigabytes: u32, class: Option<u16>) -> Result<ArchiveClasses, Box<dyn Error>> {
    let fitting = SIZES_GB.iter().find(|(_, most_gb)| *most_gb <= gigabytes);
    let (class_count, _) = fitting
        .ok_or_else(|| format!("{gigabytes} GB: the smallest part of the chain takes 23"))?;
    let class = match class {
        Some(class) => class,
        None => draw(*class_count)?,
    };
    Ok(ArchiveClasses::parse(&format!("{class_count}:{class}"))?)
}

fn draw(class_count: u16) -> Result<u16, getrandom::Error> {
    let mut random = [0; 4];
    getrandom::fill(&mut random)?;
    Ok((u32::from_le_bytes(random) % u32::from(class_count)) as u16)
}

/// The heights to keep, up to `last_height`.
pub fn kept(mine: &ArchiveClasses, last_height: u32) -> Vec<RangeInclusive<u32>> {
    let mut ranges: Vec<RangeInclusive<u32>> = Vec::new();
    for height in 0..=last_height {
        if !mine.keeps_height(height, UnitSize::STANDARD) {
            continue;
        }
        match ranges.last_mut() {
            Some(range) if range.end() + 1 == height => *range = *range.start()..=height,
            _ => ranges.push(height..=height),
        }
    }
    ranges
}

/// What the node sends to its peers when they connect: the payload of a `feature` message (BIP434).
pub fn announcement_of(mine: &ArchiveClasses) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(ArchiveAnnouncement::announcing(mine, UnitSize::STANDARD).to_feature_payload()?)
}
