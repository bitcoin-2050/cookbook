//! A share as people write it, `4:0,1` for the parts 0 and 1 of four, and what is wrong with one in the words of this page.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_partial_archives::{ArchiveClasses, ClassesError};

pub fn read_share(text: &str) -> Result<ArchiveClasses, String> {
    ArchiveClasses::parse(text).map_err(|error| match error {
        ClassesError::ClassOutOfRange { class_count, .. } => {
            format!("{text}: of {class_count} parts, the last one is {}", class_count - 1)
        }
        ClassesError::DuplicateClass { class } => {
            format!("{text}: the part {class} is there twice")
        }
        ClassesError::TooManyClasses { class_count } => {
            format!("{text}: {class_count} parts are too many")
        }
        _ => format!("{text}: write a share as 4:0,1, for the parts 0 and 1 of four"),
    })
}
