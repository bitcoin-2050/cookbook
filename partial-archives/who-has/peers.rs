//! Which peers have a block, from what each of them announced.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt;

use bitcoin2050_partial_archives::ArchiveAnnouncement;

/// What an announcement says of one block.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    HasIt,
    DoesNot,
    /// These bytes come from strangers: this one sent something that is no announcement, for this reason.
    Damaged(String),
}

impl fmt::Display for Answer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HasIt => formatter.write_str("ask it"),
            Self::DoesNot => formatter.write_str("it does not have it"),
            Self::Damaged(reason) => {
                write!(formatter, "it says nothing that can be read: {reason}")
            }
        }
    }
}

/// `payload` is that of a `feature` message. A bad one is an answer like the others: it does not hide the good ones.
pub fn asked(payload: &[u8], height: u32) -> Answer {
    match has(payload, height) {
        Ok(true) => Answer::HasIt,
        Ok(false) => Answer::DoesNot,
        Err(error) => Answer::Damaged(error.to_string()),
    }
}

fn has(payload: &[u8], height: u32) -> Result<bool, Box<dyn Error>> {
    // `None`: the message speaks of something else, and is to be ignored.
    let Some(announcement) = ArchiveAnnouncement::from_feature_payload(payload)? else {
        return Ok(false);
    };
    // A peer may cut the chain in another number of classes than we do: it says where the block goes.
    let class = announcement.class_of_height(height);
    Ok(announcement.served_classes.contains(&class))
}
