//! Numbers, as a script reads and writes them.

#![allow(dead_code, reason = "each program takes what it needs")]

/// The longest number that an operation counts with.
pub const NUMBER_BYTES: usize = 4;
/// Where the last byte of a number holds its sign.
const MINUS: u8 = 0x80;

/// The smallest byte comes first, and the sign is in the last one. Nothing for a number that is too long.
pub fn number_in(bytes: &[u8], longest_bytes: usize) -> Option<i64> {
    let Some((last, before)) = bytes.split_last() else { return Some(0) };
    if bytes.len() > longest_bytes {
        return None;
    }
    let first = i64::from(last & !MINUS);
    let number = before.iter().rev().fold(first, |number, byte| number << 8 | i64::from(*byte));
    Some(if last & MINUS == 0 { number } else { -number })
}

/// In as few bytes as it can: zero takes none.
pub fn bytes_of(number: i64) -> Vec<u8> {
    let mut bytes = number.unsigned_abs().to_le_bytes().to_vec();
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    if bytes.last().is_some_and(|last| last & MINUS != 0) {
        bytes.push(0);
    }
    if let Some(last) = bytes.last_mut().filter(|_| number < 0) {
        *last |= MINUS;
    }
    bytes
}

/// What SIZE says.
pub fn length_of(bytes: &[u8]) -> i64 {
    i64::try_from(bytes.len()).unwrap_or(i64::MAX)
}

/// Zero is false, however it is written, minus zero too. All the rest is true.
pub fn is_true(bytes: &[u8]) -> bool {
    let is_zero =
        |(last, before): (&u8, &[u8])| before.iter().all(|byte| *byte == 0) && last & !MINUS == 0;
    !bytes.split_last().is_none_or(is_zero)
}

/// How many numbers an operation takes. Nothing for one that does not count.
pub fn numbers_taken(operation: &str) -> Option<usize> {
    (1..=3).find(|count| calculate(operation, &[0; 3][..*count]).is_some())
}

/// What an operation leaves of its numbers, the last one being on the top of the stack.
pub fn calculate(operation: &str, numbers: &[i64]) -> Option<i64> {
    Some(match (operation, numbers) {
        ("1ADD", [number]) => number + 1,
        ("1SUB", [number]) => number - 1,
        ("NEGATE", [number]) => -number,
        ("ABS", [number]) => number.abs(),
        ("ADD", [one, other]) => one + other,
        ("SUB", [one, other]) => one - other,
        ("MIN", [one, other]) => *one.min(other),
        ("MAX", [one, other]) => *one.max(other),
        _ => answer(operation, numbers)?.into(),
    })
}

/// The yes or the no of an operation that compares numbers. Nothing for another one.
pub fn answer(operation: &str, numbers: &[i64]) -> Option<bool> {
    Some(match (operation, numbers) {
        ("NOT", [number]) => *number == 0,
        ("0NOTEQUAL", [number]) => *number != 0,
        ("BOOLAND", [one, other]) => *one != 0 && *other != 0,
        ("BOOLOR", [one, other]) => *one != 0 || *other != 0,
        ("NUMEQUAL", [one, other]) => one == other,
        ("NUMNOTEQUAL", [one, other]) => one != other,
        ("LESSTHAN", [one, other]) => one < other,
        ("GREATERTHAN", [one, other]) => one > other,
        ("LESSTHANOREQUAL", [one, other]) => one <= other,
        ("GREATERTHANOREQUAL", [one, other]) => one >= other,
        ("WITHIN", [number, lowest, above]) => (lowest..above).contains(&number),
        _ => return None,
    })
}
