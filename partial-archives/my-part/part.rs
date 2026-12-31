//! My part of a long list. Every machine has the whole list and works on its own part, without a word to the others.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::num::NonZeroU32;

use bitcoin2050_partial_archives::{ArchiveClasses, UnitSize};
use bitcoin2050_primitives::Sha256;

const ONE_LINE: UnitSize = UnitSize::of_blocks(NonZeroU32::MIN);

/// Lines are dealt out like cards, so the parts are equal. For machines that have the same list.
pub fn is_mine_by_place(place: u32, share: &ArchiveClasses) -> bool {
    share.keeps_height(place, ONE_LINE)
}

/// The line alone says whose it is. For a list that changes: one more line moves none of the others. The name of a file need not be text.
pub fn is_mine_by_name(line: impl AsRef<[u8]>, share: &ArchiveClasses) -> bool {
    let fingerprint = Sha256::digest(line.as_ref());
    let number = u32::from_be_bytes(*fingerprint.first_chunk().unwrap_or(&[0; 4]));
    share.keeps_height(number, ONE_LINE)
}
