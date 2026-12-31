//! satellite-pass: what goes down while a satellite is above its station, the most useful first, and what is lost on the way comes again.
//!
//! satellite-pass                                       plays the passes of a small satellite, with somebody in a field who has the same antenna
//! satellite-pass new-key <key>                         before the launch: the same key goes on board and to the station
//! satellite-pass send   <key> <folder> <frames> <radio>   on board: what a pass of that many frames of 223 bytes carries
//! satellite-pass hear   <key> <folder> <radio> <answer>   on the ground: writes the files, and what to send up
//! satellite-pass answer <key> <folder> <answer>        on board: what the ground lacks comes with the next pass

extern crate alloc;

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

mod aboard;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
mod ground;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/key_files.rs"]
mod key_files;
#[path = "../../mempool-cluster/shared/list.rs"]
mod list;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../../mempool-cluster/shared/order.rs"]
mod order;
#[path = "../../small-devices/shared/sealed.rs"]
mod sealed;
mod segments;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;

use aboard::Satellite;
use counted::counted;
use ground::Ground;
use segments::FRAME_BYTES;

const USAGE: &str = "usage: satellite-pass
       satellite-pass new-key <key>
       satellite-pass send   <key> <folder> <frames> <radio>
       satellite-pass hear   <key> <folder> <radio> <answer>
       satellite-pass answer <key> <folder> <answer>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    let read = |file: &str| fs::read(file).map_err(|error| format!("{file}: {error}"));
    match words[..] {
        [] => Ok(demonstration::play()?),
        ["new-key", key] => {
            key_files::new_key(Path::new(key))?;
            Ok(format!("{key}: a copy on board, and this one stays at the station"))
        }
        ["send", key, folder, frames, radio] => {
            let room = frames.parse().map_err(|_| format!("{frames}: a number of frames"))?;
            let pass = Satellite::open(Path::new(key), Path::new(folder))?.pass(room)?;
            fs::write(radio, pass.frames.concat()).map_err(|error| format!("{radio}: {error}"))?;
            let lines = pass
                .files
                .iter()
                .map(|(name, frames)| format!("{name}: {}\n", counted(*frames as u64, "frame")));
            let troubles = pass.troubles.iter().map(|trouble| format!("left out, {trouble}\n"));
            let lines: String = lines.chain(troubles).collect();
            Ok(format!("{lines}{} for another pass", counted(pass.waiting as u64, "file")))
        }
        ["hear", key, folder, radio, answer] => {
            let heard = Ground::open(Path::new(key), Path::new(folder))?.hear(&read(radio)?)?;
            fs::write(answer, heard.answers.concat())
                .map_err(|error| format!("{answer}: {error}"))?;
            let mut lines: Vec<String> =
                heard.files.iter().map(|name| format!("{name}: whole")).collect();
            lines.push(format!(
                "{} to go on with, {} refused",
                counted(heard.incomplete as u64, "file"),
                counted(heard.refused as u64, "frame")
            ));
            Ok(lines.join("\n"))
        }
        ["answer", key, folder, answer] => {
            let mut satellite = Satellite::open(Path::new(key), Path::new(folder))?;
            for frame in read(answer)?.chunks(FRAME_BYTES) {
                satellite.hear(frame).map_err(|refusal| format!("{answer}: {refusal}"))?;
            }
            Ok("the next pass goes on from there".to_owned())
        }
        _ => Err(USAGE.into()),
    }
}
