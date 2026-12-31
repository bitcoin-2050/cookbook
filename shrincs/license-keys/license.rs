//! The text of a license: `check` is for your program, and asks for nothing but the crate.

#![allow(dead_code, reason = "the shop writes a license, and your program checks it")]

use bitcoin2050_shrincs::verify;

/// Ties a signature to the licenses of this product. Write your own.
pub const CONTEXT: &[u8] = b"license of my-product v1";
pub const FIRST_LINE: &str = "-----BEGIN LICENSE-----";
pub const LAST_LINE: &str = "-----END LICENSE-----";
/// Mail programs cut longer lines.
pub const LINE_CHARACTERS: usize = 72;
/// What a mail puts before a line that it quotes, and characters that nobody sees, which pages put between others.
const ADDED_ON_THE_WAY: [char; 5] = ['>', '\u{200b}', '\u{2060}', '\u{feff}', '\u{ad}'];

/// The text of the license, such as "Ana Silva, 5 seats, until 2027-12-31", once its signature is good. `pasted` is what the customer
/// pasted, from a mail or in a field of a single line.
pub fn check(public_key: &[u8], pasted: &str) -> Result<String, &'static str> {
    let pasted = as_it_was(pasted);
    let (_, inside) = pasted.split_once(FIRST_LINE).ok_or("this is not a license")?;
    let (inside, _) = inside.split_once(LAST_LINE).ok_or("the end of the license is missing")?;
    let inside = inside.trim();
    if inside.is_empty() {
        return Err("the license is empty");
    }
    // A field of one line puts a space in the place of a line end, or nothing: then the text ends anywhere, and "2027" may be its last word
    // or the first digits of the signature. So each place is tried, and only one has a good signature.
    let mut refusal = "the license is damaged";
    for (place, _) in inside.char_indices().skip(1).take(LINE_CHARACTERS) {
        let (text, digits) = inside.split_at(place);
        let Some(signature) = from_hex(&digits.replace(' ', "")) else { continue };
        if verify(text.trim_end().as_bytes(), &signature, CONTEXT, public_key).is_ok() {
            return Ok(text.trim_end().to_owned());
        }
        if digits.starts_with(' ') {
            refusal = "this license is not one of ours, or it was changed";
        }
    }
    Err(refusal)
}

/// What the shop signs must come back the same from a mail: one line, that is not taken for another part of a license.
pub fn refuse_a_text_that_would_change(text: &str) -> Result<(), String> {
    let has_ends = text.is_empty() || text.trim() != text || text.starts_with('>');
    if has_ends || text.contains(char::is_control) {
        return Err("the text of a license is one line, without spaces around it".to_owned());
    }
    if text.contains("  ") {
        return Err("a mail shows two spaces as one: put a single one in the text".to_owned());
    }
    if as_it_was(text) != text {
        return Err("a mail would change this text: put ordinary spaces, and no >".to_owned());
    }
    if text.contains("-----") {
        return Err("the text of a license cannot have five dashes in a row".to_owned());
    }
    if text.chars().count() > LINE_CHARACTERS {
        return Err(format!("the text of a license has {LINE_CHARACTERS} characters at most"));
    }
    Ok(())
}

/// The license to send: the words, then the signature in hexadecimal.
pub fn written(text: &str, signature: &[u8]) -> String {
    let digits: String = signature.iter().map(|byte| format!("{byte:02x}")).collect();
    let lines = digits.as_bytes().chunks(LINE_CHARACTERS).map(String::from_utf8_lossy);
    let lines: Vec<_> = lines.collect();
    format!("{FIRST_LINE}\n{text}\n{}\n{LAST_LINE}", lines.join("\n"))
}

/// The words with one space between them, whatever a mail or a field put there: line ends, spaces of another kind.
fn as_it_was(pasted: &str) -> String {
    let words = pasted.split(|character: char| {
        character.is_whitespace() || ADDED_ON_THE_WAY.contains(&character)
    });
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let is_hexadecimal = text.bytes().all(|digit| digit.is_ascii_hexdigit());
    let pairs = text.as_bytes().chunks(2);
    let bytes = pairs.map(|pair| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok());
    if is_hexadecimal && text.len().is_multiple_of(2) { bytes.collect() } else { None }
}
