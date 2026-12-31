//! Rows of whole numbers in few bytes: what most devices have to say.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;

/// Seven bits of a number go in each byte. This one says that others follow.
const MORE_FOLLOWS: u32 = 0x80;

/// One column after the other, each number as what changed since the row before. Measures move slowly: most changes take one
/// byte, and they look alike, which is what zstd shrinks.
pub fn to_bytes<const COLUMNS: usize>(rows: &[[i32; COLUMNS]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 * COLUMNS * rows.len());
    for column in 0..COLUMNS {
        let mut before = 0_i32;
        for row in rows {
            let change = row[column].wrapping_sub(before);
            before = row[column];
            // 0, -1, 1, -2, 2… become 0, 1, 2, 3, 4…: a small change stays a small number, whatever its sign.
            push(&mut bytes, ((change << 1) ^ (change >> 31)).cast_unsigned());
        }
    }
    bytes
}

/// One number alone, in one byte below 128, in two below 16,384.
pub fn push(bytes: &mut Vec<u8>, number: u32) {
    let mut left = number;
    while left >= MORE_FOLLOWS {
        bytes.push((left | MORE_FOLLOWS) as u8);
        left >>= 7;
    }
    bytes.push(left as u8);
}

/// The number that `push` put first, and the bytes after it. Nothing when they end in the middle of it, or when it is too large.
pub fn take(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let end = bytes.iter().position(|byte| u32::from(*byte) < MORE_FOLLOWS)?;
    let (number, after) = bytes.split_at(end + 1);
    let mut whole = 0_u64;
    for byte in number.iter().rev() {
        whole = whole.checked_mul(u64::from(MORE_FOLLOWS))? + u64::from(byte % 0x80);
    }
    Some((u32::try_from(whole).ok()?, after))
}

/// One column of numbers that 32 bits do not hold, those of a counter for example. The others take the bytes that `to_bytes` gives them.
pub fn large_to_bytes(numbers: impl Iterator<Item = i64>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 * numbers.size_hint().0);
    let mut before = 0_i64;
    for number in numbers {
        let change = number.wrapping_sub(before);
        before = number;
        let mut left = ((change << 1) ^ (change >> 63)).cast_unsigned();
        while left >= u64::from(MORE_FOLLOWS) {
            bytes.push((left | u64::from(MORE_FOLLOWS)) as u8);
            left >>= 7;
        }
        bytes.push(left as u8);
    }
    bytes
}

/// The numbers of `large_to_bytes` again, or nothing when these bytes end in the middle of one.
pub fn large_from_bytes(bytes: &[u8]) -> Option<Vec<i64>> {
    let mut numbers = Vec::with_capacity(bytes.len());
    let mut before = 0_i64;
    let (mut number, mut shift) = (0_u64, 0);
    for byte in bytes.iter().map(|byte| u32::from(*byte)) {
        number |= u64::from(byte % MORE_FOLLOWS).checked_shl(shift)?;
        shift += 7;
        if byte < MORE_FOLLOWS {
            before = before.wrapping_add((number >> 1).cast_signed() ^ -(number & 1).cast_signed());
            numbers.push(before);
            (number, shift) = (0, 0);
        }
    }
    (shift == 0).then_some(numbers)
}

/// The rows again, or nothing when these bytes are not whole rows.
pub fn from_bytes<const COLUMNS: usize>(bytes: &[u8]) -> Option<Vec<[i32; COLUMNS]>> {
    let count = bytes.iter().filter(|byte| u32::from(**byte) < MORE_FOLLOWS).count();
    if bytes.last().is_some_and(|last| u32::from(*last) >= MORE_FOLLOWS) || count % COLUMNS != 0 {
        return None;
    }
    let mut rows = alloc::vec![[0; COLUMNS]; count / COLUMNS];
    let mut bytes = bytes.iter().map(|byte| u32::from(*byte));
    for column in 0..COLUMNS {
        let mut before = 0_i32;
        for row in &mut rows {
            let (mut number, mut shift) = (0, 0);
            loop {
                let byte = bytes.next()?;
                number |= (byte % MORE_FOLLOWS).checked_shl(shift)?;
                shift += 7;
                if byte < MORE_FOLLOWS {
                    break;
                }
            }
            before = before.wrapping_add((number >> 1).cast_signed() ^ -(number & 1).cast_signed());
            row[column] = before;
        }
    }
    Some(rows)
}
