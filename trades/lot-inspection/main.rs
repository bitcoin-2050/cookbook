//! Draws the meters of each lot to inspect, so that nobody chose them and that nobody can put them right before the inspector comes.
//!
//! `lot-inspection announce <folder> <secret>`: the folder has `plan.txt` and `meters.csv`, and goes to everybody with what this says
//! `lot-inspection draw  <folder> <secret> <fingerprint> <headers>`: once the block is there, the table to fill
//! `lot-inspection judge <folder> <secret> <fingerprint> <headers> <results.csv>`: for the inspector, then for anybody
//! The headers are one a line, in hexadecimal, from the first block of the network, as `getblockheader <hash> false` gives them.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

#[path = "../../consensus/shared/checked_chain.rs"]
mod checked_chain;
#[path = "../../consensus/shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/hidden_draw.rs"]
mod hidden_draw;
mod inspection;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../shared/plan_lines.rs"]
mod plan_lines;
#[cfg(test)]
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;

use checked_chain::{CheckedChain, block_of_the_draw, now, parameters_of, read_headers};
use hidden_draw::Secret;
use inspection::{Inspection, RESULTS_TITLES, Sampled, Verdict, judge};

const USAGE: &str = "usage: lot-inspection announce <folder> <secret>
       lot-inspection draw  <folder> <secret> <fingerprint> <headers>
       lot-inspection judge <folder> <secret> <fingerprint> <headers> <results.csv>";

fn main() -> ExitCode {
    command_line::ended("lot-inspection", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let answer = match arguments.as_slice() {
        ["announce", folder, secret] => {
            let inspection = Inspection::read_folder(Path::new(folder))?;
            let announcement = inspection.announcement(&Secret::make(Path::new(secret))?);
            let fingerprint = announcement.fingerprint();
            format!("{announcement}\n{fingerprint} is the fingerprint to publish")
        }
        ["draw", folder, secret, fingerprint, headers] => {
            let inspection = Inspection::read_folder(Path::new(folder))?;
            table_to_fill(&drawn(&inspection, secret, fingerprint, headers)?)
        }
        ["judge", folder, secret, fingerprint, headers, results] => {
            let inspection = Inspection::read_folder(Path::new(folder))?;
            let table =
                fs::read_to_string(results).map_err(|error| format!("{results}: {error}"))?;
            let verdicts = judge(&drawn(&inspection, secret, fingerprint, headers)?, &table);
            let verdicts = verdicts.map_err(|why| format!("{results}, {why}"))?;
            writeln!(command_line::screen(), "{}", sentences(&verdicts))?;
            return refused_lots(&verdicts).map_or(Ok(()), |why| Err(why.into()));
        }
        _ => return Err(USAGE.into()),
    };
    Ok(writeln!(command_line::screen(), "{answer}")?)
}

/// What the secret of the inspector and the block of the plan give. The block is one of the whole chain, with all its work: a few headers
/// made for this draw are refused.
fn drawn<'lots>(
    inspection: &'lots Inspection,
    secret: &str,
    fingerprint: &str,
    headers: &str,
) -> Result<Sampled<'lots>, String> {
    let headers = read_headers(Path::new(headers))?;
    let chain = CheckedChain::check_whole(headers, parameters_of(&inspection.network)?, now()?)?;
    let block = block_of_the_draw(&chain, inspection.block)?;
    inspection.draw(&Secret::read(Path::new(secret))?, fingerprint, &block)
}

/// The inspector writes `good` or `bad` at the end of each line.
fn table_to_fill(sampled: &Sampled) -> String {
    let lines = sampled
        .iter()
        .flat_map(|(lot, drawn)| drawn.taken.iter().map(move |meter| format!("\n{lot},{meter},")));
    RESULTS_TITLES.to_owned() + &lines.collect::<String>()
}

fn sentences(verdicts: &[Verdict]) -> String {
    verdicts.iter().map(sentence).collect::<Vec<_>>().join("\n")
}

/// The script that pays for the lots looks at how this program ends, and not at its lines.
fn refused_lots(verdicts: &[Verdict]) -> Option<String> {
    let refused = verdicts.iter().filter(|verdict| !verdict.is_accepted()).count();
    let are = if refused == 1 { "lot is" } else { "lots are" };
    (refused > 0).then(|| format!("{refused} {are} refused, out of {}", verdicts.len()))
}

fn sentence(verdict: &Verdict) -> String {
    let answer = if verdict.is_accepted() { "accepted" } else { "REFUSED" };
    let Verdict { lot, inspected, out_of, bad, allow } = verdict;
    format!("{lot}: {inspected} inspected out of {out_of}, {bad} bad, {allow} allowed: {answer}")
}
