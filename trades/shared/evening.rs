//! What is around a day that is closed: the seal that is said again, and half a line that went away.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::Write;
use std::path::Path;

use bitcoin2050_primitives::hex;

use crate::command::tell;
use crate::signed_pages::{last_number, read_page};

/// `close … > evening.seal` has emptied that file before the program began: the seal of the last page goes there again. Gives the reason of the
/// refusal, since no page was closed: a line of `cron` that sends the seal of the evening sends nothing.
pub fn last_seal_again(
    answer: &mut impl Write,
    folder: &Path,
    owner: &str,
    public_key: &[u8],
    nothing: &str,
) -> String {
    let number = match last_number(folder) {
        Ok(0) => return format!("{nothing}, and no page was closed before"),
        Ok(number) => number,
        Err(why) => return why,
    };
    let seal = match read_page(folder, number, owner, public_key) {
        Ok(page) => hex::encode(&page.seal),
        Err(why) => return format!("{nothing} since page {number}, and that page: {why}"),
    };
    writeln!(answer, "{seal}").ok(); // the reason has it too
    format!("{nothing} since page {number}, whose seal is {seal}")
}

/// Most of the time a power cut leaves half a line, that nobody was told of. When the disk has lost the end of a whole one, somebody was: they read it
/// here, and write it again.
pub fn tell_half_a_line(half_line: &str) {
    if !half_line.is_empty() {
        tell(format_args!("the last line has no end, and is not counted: {half_line:?}"));
    }
}
