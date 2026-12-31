//! What somebody else wrote, as a screen may show it.

#![allow(dead_code, reason = "each program takes what it needs")]

/// On one line, and in the order in which it was written.
pub fn on_screen(text: impl AsRef<[u8]>) -> String {
    String::from_utf8_lossy(text.as_ref()).replace(changes_the_screen, " ")
}

/// Some characters move the cursor, or erase the screen. Others turn around the letters that follow them: a file `invoice<202E>fdp.exe` is shown as
/// `invoiceexe.pdf`.
pub fn changes_the_screen(letter: char) -> bool {
    let turns_around = matches!(letter, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let ends_the_line = matches!(letter, '\u{2028}' | '\u{2029}');
    letter.is_control() || turns_around || ends_the_line
}
