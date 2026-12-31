//! Carries a day of rushes to another studio, and tells both that they have the same.
//!
//! `rushes-shuttle new-secret <file>`, `make <folder> <shuttle> <day>`, `sum <shuttle> <secret>`, `drawers <shuttle> <secret>`,
//! `again <shuttle> <secret> <their drawers>`, `take <shuttle> <clip> <new file>`.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod shuttle;
#[cfg(test)]
mod tests;
use counted::counted;

use bitcoin2050_zstd::CompressionLevel;
use new_file::{NewFile, named};
use shuttle::{
    drawers, make, new_secret, read_again, read_list, read_secret, sum, take, to_send_again,
};

const USAGE: &str = "usage: rushes-shuttle new-secret <file> | make <folder> <shuttle> <day> | sum <shuttle> <secret> | drawers <shuttle> <secret> | again <shuttle> <secret> <their drawers> | take <shuttle> <clip> <new file>";

/// `Ok(false)` when the shuttle is not what its list says.
fn run(words: &[&str]) -> Result<bool, Box<dyn std::error::Error>> {
    match words {
        ["--help" | "-h"] => command::say(format_args!("{USAGE}"))?,
        ["new-secret", file] => {
            new_secret(Path::new(file))?;
            command::say(format_args!(
                "{file}: give it to the other studio by hand, and to nobody else"
            ))?;
        }
        ["make", folder, shuttle, day] => {
            let made = make(Path::new(folder), Path::new(shuttle), day, CompressionLevel::DEFAULT)?;
            let bytes: u64 = made.clips.iter().map(|clip| clip.bytes).sum();
            let packed = fs::metadata(Path::new(shuttle).join(shuttle::PACK))?.len();
            command::say(format_args!(
                "{shuttle}: {} of {day}, {bytes} bytes in {packed}",
                counted(made.clips.len(), "clip")
            ))?;
        }
        ["sum", shuttle, secret] => {
            let secret = read_secret(Path::new(secret))?;
            let (day, damaged) = read_again(Path::new(shuttle))?;
            for clip in &damaged {
                command::say(format_args!("DAMAGED {}: {}", clip.path, clip.why))?;
            }
            command::say(format_args!(
                "{} {} of {}",
                sum(&day, &secret),
                counted(day.clips.len(), "clip"),
                day.name
            ))?;
            return Ok(damaged.is_empty());
        }
        ["drawers", shuttle, secret] => {
            let secret = read_secret(Path::new(secret))?;
            let (day, _) = read_again(Path::new(shuttle))?;
            command::say(format_args!("{}", drawers(&day, &secret).join("\n")))?;
        }
        ["again", shuttle, secret, theirs] => {
            let secret = read_secret(Path::new(secret))?;
            let theirs =
                fs::read_to_string(theirs).map_err(|error| named(Path::new(theirs), &error))?;
            let theirs: Vec<String> = theirs.lines().map(str::to_owned).collect();
            let day = read_list(Path::new(shuttle))?;
            let clips = to_send_again(&day, &secret, &theirs)?;
            for clip in &clips {
                command::say(format_args!("{}", clip.path))?;
            }
            if clips.is_empty() {
                command::say(format_args!("nothing to send again"))?;
            }
        }
        ["take", shuttle, clip, output] => {
            let mut file = NewFile::create(Path::new(output))?;
            take(Path::new(shuttle), clip, &mut file)?;
            file.keep()?;
            command::say(format_args!("{output}"))?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(true)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            command::tell(format_args!("rushes-shuttle: {error}"));
            ExitCode::from(2)
        }
    }
}
