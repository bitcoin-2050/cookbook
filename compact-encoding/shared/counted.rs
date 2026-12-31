//! `1 reading`, and `2 readings`.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::Display;

pub fn counted<Count: Copy + Display + PartialEq + From<u8>>(count: Count, what: &str) -> String {
    one_or_many(count, what, &format!("{what}s"))
}

/// For what changes in another way: `1 line is known`, and `2 lines are known`.
pub fn one_or_many<Count: Copy + Display + PartialEq + From<u8>>(
    count: Count,
    one: &str,
    many: &str,
) -> String {
    let words = if count == Count::from(1) { one } else { many };
    format!("{count} {words}")
}
