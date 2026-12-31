//! What a WebAssembly module asks of the program that runs it, and what it offers. Nothing of the module runs.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_compact_encoding::StreamCursor;

/// The name of the format, then its version.
const MODULE_START: &[u8; 8] = b"\0asm\x01\0\0\0";
const COMPONENT_START: &[u8; 8] = b"\0asm\x0d\0\x01\0";
const IMPORT_SECTION: u8 = 2;
const EXPORT_SECTION: u8 = 7;
const START_SECTION: u8 = 8;
/// Bits of the byte before the limits of a table or of a memory: a largest size follows, sizes of pages do.
const HAS_LARGEST: u8 = 0x01;
const HAS_PAGE_SIZE: u8 = 0x08;
/// A reference to a type of the module, that may be empty or not: the number of the type follows.
const REFERENCES_TO_A_TYPE: [u8; 2] = [0x63, 0x64];

/// Bytes that are read in order, and their name for the errors.
type Section<'module> = StreamCursor<'module, &'static str>;

/// One line for each thing asked for or offered, and one for the function that nobody has to call. The rest of the module, its code above all, is passed over.
pub fn describe(module: &[u8]) -> Result<Vec<String>, Box<dyn Error>> {
    if module.starts_with(COMPONENT_START) {
        return Err("this is a component, a box with modules inside: take them out first".into());
    }
    let sections = module.strip_prefix(MODULE_START).ok_or("this is not a WebAssembly module")?;
    let mut sections = Section::new("module", sections);
    let mut lines = Vec::new();
    while sections.unread_byte_count() > 0 {
        let section = sections.read_byte()?;
        let size = read_size(&mut sections)?;
        let mut content = Section::new("section", sections.read_bytes(size)?);
        match section {
            IMPORT_SECTION => {
                for _ in 0..read_size(&mut content)? {
                    lines.push(format!("needs {}", read_import(&mut content)?));
                }
                content.expect_end()?;
            }
            EXPORT_SECTION => {
                for _ in 0..read_size(&mut content)? {
                    lines.push(format!("offers {}", read_export(&mut content)?));
                }
                content.expect_end()?;
            }
            START_SECTION => {
                let function = read_size(&mut content)?;
                lines.push(format!("runs its function {function} as soon as it is loaded"));
                content.expect_end()?;
            }
            _ => {}
        }
    }
    Ok(lines)
}

/// Compilers leave five bytes for a size, and fill them once they know it: 3 is then written `83 80 80 80 00`.
fn read_size(reader: &mut Section<'_>) -> Result<usize, Box<dyn Error>> {
    Ok(usize::try_from(reader.read_padded_leb128()?)?)
}

fn read_import(reader: &mut Section<'_>) -> Result<String, Box<dyn Error>> {
    let (from, name) = (read_name(reader)?, read_name(reader)?);
    let kind = reader.read_byte()?;
    match kind {
        0 => skip_number(reader)?, // the type of the function
        1 => {
            skip_type(reader)?; // what the table holds
            skip_limits(reader)?;
        }
        2 => skip_limits(reader)?,
        3 => {
            skip_type(reader)?;
            reader.read_byte()?; // whether the global may change
        }
        _ => {
            reader.read_byte()?; // what the tag is for
            skip_number(reader)?;
        }
    }
    Ok(format!("{} {name} from {from}", name_of_kind(kind)?))
}

fn read_export(reader: &mut Section<'_>) -> Result<String, Box<dyn Error>> {
    let name = read_name(reader)?;
    let kind = reader.read_byte()?;
    skip_number(reader)?;
    Ok(format!("{} {name}", name_of_kind(kind)?))
}

fn name_of_kind(kind: u8) -> Result<&'static str, String> {
    let kinds = ["function", "table", "memory", "global", "tag"];
    let name = kinds.get(usize::from(kind)).copied();
    name.ok_or_else(|| format!("it holds something of an unknown kind, {kind}"))
}

/// Between quotes, with its odd characters shown: a stranger chose it, and it goes to a terminal.
fn read_name(reader: &mut Section<'_>) -> Result<String, Box<dyn Error>> {
    let size = read_size(reader)?;
    Ok(format!("{:?}", str::from_utf8(reader.read_bytes(size)?)?))
}

/// A number, a function, or a reference. One byte says which, and a reference to a type of the module gives its number too.
fn skip_type(reader: &mut Section<'_>) -> Result<(), Box<dyn Error>> {
    if REFERENCES_TO_A_TYPE.contains(&reader.read_byte()?) {
        reader.read_padded_signed_leb128()?; // below zero for the types that every module has
    }
    Ok(())
}

fn skip_limits(reader: &mut Section<'_>) -> Result<(), Box<dyn Error>> {
    let flags = reader.read_byte()?;
    skip_number(reader)?; // the smallest size
    for optional in [HAS_LARGEST, HAS_PAGE_SIZE] {
        if flags & optional != 0 {
            skip_number(reader)?;
        }
    }
    Ok(())
}

fn skip_number(reader: &mut Section<'_>) -> Result<(), Box<dyn Error>> {
    reader.read_padded_leb128()?;
    Ok(())
}
