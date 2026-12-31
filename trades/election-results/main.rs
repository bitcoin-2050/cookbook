//! The results of an election, signed by each polling station and kept in a register that anybody counts again.
//!
//! `election-results new-station <folder of the keys> <station>`
//! `election-results declare <secret key> <station> <election> <registered> <count,count,…> <declaration>`
//! `election-results add <register> <list of the stations> <election> <declaration>…`
//! `election-results recount <register> <list of the stations> <election> [<seal>]`

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod results;
use counted::counted;

use bitcoin2050_block_files::BlockHash;
use new_file::NewFile;
use results::{
    Declaration, Register, Stations, line_of, make_station_key, named, read_declaration_file,
    read_station_key, read_stations, sign_declaration,
};

const USAGE: &str = "usage: election-results new-station <folder of the keys> <station>
       election-results declare <secret key> <station> <election> <registered> <count,count,…> <declaration>
       election-results add <register> <list of the stations> <election> <declaration>…
       election-results recount <register> <list of the stations> <election> [<seal>]";
/// The list that the commission gives to everybody, in the folder of the keys.
const STATIONS_FILE: &str = "stations";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            command::tell(format_args!("election-results: {error}"));
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[&str]) -> Result<(), Box<dyn Error>> {
    match arguments {
        ["--help" | "-h"] => {
            command::say(format_args!("{USAGE}"))?;
            Ok(())
        }
        ["new-station", folder, station] => new_station(Path::new(folder), station),
        ["declare", secret, station, election, registered, counts, declaration] => {
            let declaration_file = Path::new(declaration);
            let declared = Declaration {
                station: number_of(station, "the number of a station")?,
                registered: number_of(registered, "the registered voters")?,
                counts: counts_of(counts)?,
            };
            let signed =
                sign_declaration(&read_station_key(Path::new(secret))?, election, &declared)?;
            write_new(declaration_file, &signed)?;
            let voters = declared.voters().ok_or("the ballots pass 64 bits")?;
            command::say(format_args!(
                "{declaration}: station {}, {}, signed",
                declared.station,
                counted(voters, "ballot")
            ))?;
            Ok(())
        }
        ["add", register, stations, election, declarations @ ..] if !declarations.is_empty() => {
            add(Path::new(register), Path::new(stations), election, declarations)
        }
        ["recount", register, stations, election, seal @ ..] if seal.len() <= 1 => {
            recount(Path::new(register), Path::new(stations), election, seal.first().copied())
        }
        _ => Err(USAGE.into()),
    }
}

/// The key stays with the station; its public key goes at the end of the list, which is for everybody.
fn new_station(folder: &Path, station: &str) -> Result<(), Box<dyn Error>> {
    let station: u32 = number_of(station, "the number of a station")?;
    fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
    let secret = folder.join(format!("station-{station}.secret"));
    let public_key = make_station_key(&secret)?;
    let list = folder.join(STATIONS_FILE);
    let mut options = OpenOptions::new();
    let added = options.create(true).append(true).open(&list).and_then(|mut file| {
        file.write_all(line_of(station, &public_key).as_bytes())?;
        file.sync_all()
    });
    added.map_err(|error| named(&list, &error))?;
    command::say(format_args!("{}: for station {station} alone", secret.display()))?;
    command::say(format_args!(
        "{}: station {station} is in the list, for everybody",
        list.display()
    ))?;
    Ok(())
}

/// A declaration that is refused stops none of the others: it is told, and the command ends with an error. A seal is shown once its page is
/// on the disk for good: somebody may write it down, and the power may fail.
fn add(
    register_file: &Path,
    stations: &Path,
    election: &str,
    declarations: &[&str],
) -> Result<(), Box<dyn Error>> {
    let stations = read_stations(stations)?;
    let mut register = Register::open_to_add(register_file, &stations, election)?;
    let now = u32::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
    let (mut added, mut refused) = (Vec::new(), 0_u64);
    for declaration in declarations {
        match add_one(&mut register, Path::new(declaration), &stations, election, now) {
            Ok(seal) => added.push((seal, declaration)),
            Err(refusal) => {
                refused += 1;
                command::tell(format_args!("REFUSED {refusal}"));
            }
        }
    }
    register.keep(register_file)?;
    for (seal, declaration) in added {
        command::say(format_args!("{seal} {declaration}"))?;
    }
    let pages = register.pages.len();
    let are = if pages == 1 { "is" } else { "are" };
    command::say(format_args!(
        "{} of {} {are} in the register",
        counted(pages, "station"),
        stations.len()
    ))?;
    if refused > 0 {
        return Err(format!("declarations that were refused: {refused}").into());
    }
    Ok(())
}

/// One declaration, from its file to its page.
fn add_one(
    register: &mut Register,
    file: &Path,
    stations: &Stations,
    election: &str,
    now: u32,
) -> Result<BlockHash, String> {
    let signed = read_declaration_file(file)?;
    let page = register.add(&signed, stations, election, now);
    page.map(|page| page.seal).map_err(|error| named(file, &error))
}

fn recount(
    register_file: &Path,
    stations: &Path,
    election: &str,
    seal: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let stations = read_stations(stations)?;
    // A register that is not there has no page: a name with a wrong letter would give "0 ballots" to whoever counts again.
    fs::metadata(register_file).map_err(|error| named(register_file, &error))?;
    let register = Register::open(register_file, &stations, election)?;
    if let Some(seal) = seal {
        let wanted = seal.parse().map_err(|_| format!("{seal}: a seal has 64 digits"))?;
        let covered = register.pages_under(&wanted).ok_or_else(|| {
            named(
                register_file,
                &"no page has this seal: the register was written again, or it is another one",
            )
        })?;
        command::say(format_args!(
            "this seal answers for the first {} of {}",
            counted(covered, "page"),
            register.pages.len()
        ))?;
    }
    let totals = &register.totals;
    let have = if totals.stations == 1 { "has" } else { "have" };
    command::say(format_args!(
        "{} of {} {have} a page",
        counted(totals.stations, "station"),
        stations.len()
    ))?;
    let registered = counted(totals.registered, "registered voter");
    command::say(format_args!("{registered}, {}", counted(totals.voters, "ballot")))?;
    for (choice, count) in (1..).zip(&totals.counts) {
        command::say(format_args!("choice {choice}: {count}"))?;
    }
    command::say(format_args!("last seal: {}", register.last_seal))?;
    Ok(())
}

fn number_of<Number: std::str::FromStr>(text: &str, what: &str) -> Result<Number, String> {
    text.parse().map_err(|_| format!("{text}: {what} is a whole number"))
}

/// `312,201,5,3`: the ballots of each choice, in the order of the ballot paper.
fn counts_of(text: &str) -> Result<Vec<u64>, String> {
    text.split(',').map(|count| number_of(count, "a count")).collect()
}

/// A declaration is written once: another one under the same name would be another count of the same evening.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let written = NewFile::create(path).and_then(|mut file| {
        file.write_all(bytes)?;
        file.keep()
    });
    written.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
