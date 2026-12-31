//! The words of two programs, in as few bytes as they can take: a version, a kind, then the fields. What comes from the other end is read
//! with limits, and what is not a message of ours is refused.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_compact_encoding::{StreamCursor, write_leb128};

/// Two programs are rarely updated the same day: an older one says that it does not understand, and takes nothing for something else.
const VERSION: u8 = 4;
/// One message holds a megabyte, `MOST_BYTES` in the crate `private-line`. That many entries, the longest there are, still fit in it.
pub const MOST_ENTRIES: usize = 100;
const LONGEST_NAME_BYTES: usize = 200;
const LONGEST_VALUE_BYTES: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Get {
        name: String,
    },
    /// Writes over the value whose change is `seen`, 0 when there was none, and over no other.
    Set {
        name: String,
        value: String,
        seen: u64,
        mark: u64,
    },
    /// The values in the order of their names, `MOST_ENTRIES` at a time: from the first one, or from the one that follows this name.
    List {
        after: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Nothing,
    /// What is there now: after a `Set`, the value of somebody else when they were faster.
    Value(Entry),
    List(Vec<Entry>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub value: String,
    /// The number of the change that wrote it. It only goes up: compare two of them to know which is the newer.
    pub change: u64,
    /// Drawn by the program that wrote it, which knows its own value by it: another one may write the same word at the same moment.
    pub mark: u64,
}

pub type Fields<'message> = StreamCursor<'message, &'static str>;

impl Request {
    pub fn to_bytes(&self) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut message = vec![VERSION];
        match self {
            Self::Get { name } => {
                message.push(0);
                write_text(&mut message, name, LONGEST_NAME_BYTES)?;
            }
            Self::Set { name, value, seen, mark } => {
                message.push(1);
                write_text(&mut message, name, LONGEST_NAME_BYTES)?;
                write_text(&mut message, value, LONGEST_VALUE_BYTES)?;
                write_leb128(&mut message, *seen);
                write_leb128(&mut message, *mark);
            }
            Self::List { after: None } => message.push(2),
            Self::List { after: Some(name) } => {
                message.push(3);
                write_text(&mut message, name, LONGEST_NAME_BYTES)?;
            }
        }
        Ok(message)
    }

    pub fn from_bytes(message: &[u8]) -> Result<Self, Box<dyn Error>> {
        let (kind, mut fields) = open(message)?;
        let request = match kind {
            0 => Self::Get { name: read_text(&mut fields, LONGEST_NAME_BYTES)? },
            1 => Self::Set {
                name: read_text(&mut fields, LONGEST_NAME_BYTES)?,
                value: read_text(&mut fields, LONGEST_VALUE_BYTES)?,
                seen: fields.read_leb128()?,
                mark: fields.read_leb128()?,
            },
            2 => Self::List { after: None },
            3 => Self::List { after: Some(read_text(&mut fields, LONGEST_NAME_BYTES)?) },
            other => return Err(format!("no request has the number {other}").into()),
        };
        fields.expect_end()?;
        Ok(request)
    }
}

impl Answer {
    pub fn to_bytes(&self) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut message = vec![VERSION];
        match self {
            Self::Nothing => message.push(0),
            Self::Value(entry) => {
                message.push(1);
                write_entry(&mut message, entry)?;
            }
            Self::List(entries) => {
                message.push(2);
                write_entries(&mut message, entries)?;
            }
        }
        Ok(message)
    }

    pub fn from_bytes(message: &[u8]) -> Result<Self, Box<dyn Error>> {
        let (kind, mut fields) = open(message)?;
        let answer = match kind {
            0 => Self::Nothing,
            1 => Self::Value(read_entry(&mut fields)?),
            2 => Self::List(read_entries(&mut fields)?),
            other => return Err(format!("no answer has the number {other}").into()),
        };
        fields.expect_end()?;
        Ok(answer)
    }
}

/// The kind of the message, and its fields.
fn open(message: &[u8]) -> Result<(u8, Fields<'_>), Box<dyn Error>> {
    let mut fields = Fields::new("message", message);
    let version = fields.read_byte()?;
    if version != VERSION {
        return Err(
            format!("the other program speaks version {version}, this one {VERSION}").into()
        );
    }
    Ok((fields.read_byte()?, fields))
}

/// How many there are, then each. The file of the values is written in the same way.
pub fn write_entries(message: &mut Vec<u8>, entries: &[Entry]) -> Result<(), String> {
    write_leb128(message, entries.len() as u64);
    entries.iter().try_for_each(|entry| write_entry(message, entry))
}

pub fn read_entries(fields: &mut Fields<'_>) -> Result<Vec<Entry>, Box<dyn Error>> {
    // Refused when it is more than the bytes that are left: nobody makes us reserve memory for a billion entries.
    let count = fields.read_count()?;
    (0..count).map(|_| read_entry(fields)).collect()
}

fn write_entry(message: &mut Vec<u8>, entry: &Entry) -> Result<(), String> {
    write_text(message, &entry.name, LONGEST_NAME_BYTES)?;
    write_text(message, &entry.value, LONGEST_VALUE_BYTES)?;
    write_leb128(message, entry.change);
    write_leb128(message, entry.mark);
    Ok(())
}

fn read_entry(fields: &mut Fields<'_>) -> Result<Entry, Box<dyn Error>> {
    Ok(Entry {
        name: read_text(fields, LONGEST_NAME_BYTES)?,
        value: read_text(fields, LONGEST_VALUE_BYTES)?,
        change: fields.read_leb128()?,
        mark: fields.read_leb128()?,
    })
}

/// Its length, on one byte when it is below 128, then its letters.
fn write_text(message: &mut Vec<u8>, text: &str, most_bytes: usize) -> Result<(), String> {
    check_length(text.len(), most_bytes)?;
    write_leb128(message, text.len() as u64);
    message.extend_from_slice(text.as_bytes());
    Ok(())
}

fn read_text(fields: &mut Fields<'_>, most_bytes: usize) -> Result<String, Box<dyn Error>> {
    let length = fields.read_leb128_usize()?;
    check_length(length, most_bytes)?;
    Ok(str::from_utf8(fields.read_bytes(length)?)?.to_owned())
}

fn check_length(length: usize, most_bytes: usize) -> Result<(), String> {
    if length > most_bytes {
        return Err(format!("a text of {length} bytes, {most_bytes} at most"));
    }
    Ok(())
}
