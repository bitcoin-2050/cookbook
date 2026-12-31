//! Seals the readings of each day, and lets an inspector check any of them years later.
//!
//! `sealed-readings keygen <secret key> <public key>`: the key of the board, once
//! `sealed-readings seal <day> <readings.csv> <archive> <secret key>`: each evening. The day is written 2026-03-02
//! `sealed-readings check <archive> <public key> [certificate kept]`: every day, its table and its signature. Ends with 1 when one is wrong
//! `sealed-readings last <archive>`: the SHA-256 of the last certificate, for the inspector to keep
//! `sealed-readings station <archive> <day> <station>`: the readings of one station on one day

#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod readings;
#[cfg(test)]
mod tests;
use counted::{counted, one_or_many};

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use readings::{
    check_archive, make_keys, read_public_key, read_secret_key, readings_of_station, seal_day,
};

const USAGE: &str = "usage: sealed-readings keygen <secret key> <public key>
       sealed-readings seal <day> <readings.csv> <archive> <secret key>
       sealed-readings check <archive> <public key> [certificate kept]
       sealed-readings last <archive>
       sealed-readings station <archive> <day> <station>";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let printed =
        run(&words).and_then(|lines| command::say(lines).map_err(|error| error.to_string()));
    match printed {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            command::tell(why);
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str]) -> Result<String, String> {
    match words {
        ["--help" | "-h"] => Ok(USAGE.to_owned()),
        ["keygen", secret, public] => {
            make_keys(Path::new(secret), Path::new(public))?;
            Ok(format!("{secret}: keep it for the board\n{public}: give it to whoever inspects"))
        }
        ["seal", day, table, archive, secret] => {
            let secret_key = read_secret_key(Path::new(secret))?;
            let text = fs::read(table).map_err(|error| format!("{table}: {error}"))?;
            let sealed = seal_day(day, &text, Path::new(archive), &secret_key)
                .map_err(|why| format!("{table}: {why}"))?;
            Ok(format!(
                "{}: {} sealed, {}",
                sealed.day,
                counted(sealed.readings, "reading"),
                sealed.seal
            ))
        }
        ["check", archive, public, kept @ ..] if kept.len() < 2 => {
            let public_key = read_public_key(Path::new(public))?;
            let checked = check_archive(Path::new(archive), &public_key, kept.first().copied())?;
            if checked.days.is_empty() {
                // The archive was emptied, or this is another folder: nothing here is as it was sealed.
                return Err(format!("{archive}: no day is sealed here"));
            }
            let mut lines = Vec::new();
            for (day, verdict) in &checked.days {
                lines.push(match verdict {
                    Ok(readings) => format!(
                        "{day}: {}",
                        one_or_many(
                            *readings,
                            "reading, as it was sealed",
                            "readings, as they were sealed"
                        )
                    ),
                    Err(why) => format!("{day}: WRONG: {why}"),
                });
            }
            if !checked.is_as_sealed() {
                let wrong = checked.days.iter().filter(|(_, verdict)| verdict.is_err()).count();
                let are = if wrong == 1 { "is" } else { "are" };
                lines.push(format!(
                    "{wrong} of {} {are} not what was sealed",
                    counted(checked.days.len(), "day")
                ));
                return Err(lines.join("\n"));
            }
            let days = one_or_many(
                checked.days.len(),
                "day, as it was sealed",
                "days, all as they were sealed",
            );
            lines.push(days);
            Ok(lines.join("\n"))
        }
        ["last", archive] => {
            // No key here: the inspector checks first, then keeps this.
            let certificates = readings::last_certificate_of(Path::new(archive))?;
            certificates.ok_or_else(|| format!("{archive}: no day is sealed yet"))
        }
        ["station", archive, day, station] => {
            let rows = readings_of_station(Path::new(archive), day, station)?;
            if rows.is_empty() {
                return Err(format!("{station}: no reading of this station on {day}"));
            }
            Ok(rows.join("\n"))
        }
        _ => Err(USAGE.to_owned()),
    }
}
