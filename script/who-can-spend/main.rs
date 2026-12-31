//! Tells who can empty a vault, and when, before any money goes into it.
//!
//! `who-can-spend <file of the script, in hexadecimal> [key or secret, in hexadecimal]...`: the script that a wallet calls the witness
//! script. The keys and secrets are those behind a hash of the script, if you know them.

use std::fs;
use std::io::Write;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../shared/command.rs"]
mod command;

mod answers;
mod groups;
mod numbers;
mod reading;
mod report;
mod vault;
mod words;
use report::report;
use vault::Vault;

/// Ends with 1 when no money should go there.
fn main() -> ExitCode {
    command::run(|words| {
        let [file, told @ ..] = words else {
            return Err("usage: who-can-spend <script> [key or secret]...".into());
        };
        let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
        let script = read_hex(&text).map_err(|error| format!("{file}: {error}"))?;
        let told: Vec<Vec<u8>> =
            told.iter().map(|word| read_hex(word)).collect::<Result<_, _>>()?;
        let (said, is_good) = report(&Vault::new(script, &told)?);
        writeln!(command::screen(), "{said}")?;
        Ok(if is_good { ExitCode::SUCCESS } else { ExitCode::FAILURE })
    })
}

fn read_hex(text: &str) -> Result<Vec<u8>, String> {
    match hex::decode(text.trim()) {
        Ok(bytes) if bytes.is_empty() => Err("there is nothing in it".to_owned()),
        Ok(bytes) => Ok(bytes),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod another_road;
#[cfg(test)]
mod tests;
