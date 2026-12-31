//! branch-ledger: three branches of a bank, one balance for each client, and a line that is cut at the worst moment.
//!
//! branch-ledger                              plays two branches, and everybody who would like to move money that is not theirs
//! branch-ledger new-keys <name>              once for the ledger, once for each branch
//! branch-ledger open  <ledger> <branch> <account> <cents>                 at the desk of the ledger, while it does not serve
//! branch-ledger serve <ledger> <address> <ledger.secret> <folder of the branches>
//! branch-ledger pay   <address> <branch.secret> <ledger.public> <number> <from> <to> <cents>
//! branch-ledger total <ledger>               every account, added up

use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bitcoin2050_private_line::{
    CallError, Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
mod branch;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
mod ledger;
#[path = "../shared/office.rs"]
mod office;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../../utxo-store/shared/things.rs"]
mod things;

use branch::{PURPOSE, answer_a_branch, ask};
use counted::counted;
use ledger::{Ledger, Transfer, euros};

/// How many times a branch calls again when its line is cut, with the same number each time.
const MOST_CALLS: u32 = 5;
const TIME_BETWEEN_CALLS: Duration = Duration::from_secs(1);
/// A client is at the counter: a ledger that says nothing for this long is called again.
const TIME_TO_BEGIN: Duration = Duration::from_secs(20);
const USAGE: &str = "usage: branch-ledger
       branch-ledger new-keys <name>
       branch-ledger open  <ledger> <branch> <account> <cents>
       branch-ledger serve <ledger> <address> <ledger.secret> <folder of the branches>
       branch-ledger pay   <address> <branch.secret> <ledger.public> <number> <from> <to> <cents>
       branch-ledger total <ledger>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            let mark = fingerprint(&person.key);
            Ok(format!("{name}.secret: keep it here\n{name}.public: for the other end, {mark}"))
        }
        ["open", folder, branch, account, cents] => {
            let cents = cents.parse().map_err(|_| format!("{cents}: a number of cents"))?;
            let ledger = Ledger::open(Path::new(folder));
            let mut ledger = ledger.map_err(|why| format!("{folder}: {why}"))?;
            ledger.open_account(branch, account, cents).map_err(|why| why.to_string())?;
            Ok(format!("{account}, client of {branch}, has {}", euros(cents)))
        }
        ["total", folder] => {
            let total = open_existing(folder)?.total().map_err(|why| why.to_string())?;
            Ok(format!("{}, {}", counted(total.accounts, "account"), euros(total.cents)))
        }
        ["serve", folder, address, secret, branches] => {
            serve_branches(open_existing(folder)?, address, secret, branches)
        }
        ["pay", address, secret, public, number, from, to, cents] => {
            let transfer = Transfer::read(&format!("{number} {from} {to} {cents}"));
            let transfer = transfer.map_err(|why| why.to_string())?;
            let port = address.rsplit_once(':').and_then(|(_, port)| port.parse::<u16>().ok());
            if port.is_none() {
                return Err(format!(
                    "{address}: a name and its port are expected, 127.0.0.1:7300 for example"
                )
                .into());
            }
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?).within(TIME_TO_BEGIN);
            let left = pay(&caller, address, public, &transfer)?;
            let paid = euros(transfer.cents);
            Ok(format!("{number}: {paid} from {from} to {to}; {from} has {}", euros(left)))
        }
        _ => Err(USAGE.into()),
    }
}

fn open_existing(folder: &str) -> Result<Ledger, String> {
    Ledger::open_existing(Path::new(folder)).map_err(|why| format!("{folder}: {why}"))
}

fn serve_branches(
    ledger: Ledger,
    address: &str,
    secret: &str,
    branches: &str,
) -> Result<String, Box<dyn Error>> {
    let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(branches)?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the ledger waits for its branches on {address}"));
    let ledger = Arc::new(Mutex::new(ledger));
    serve(&listener, &Arc::new(door), move |caller, branch| {
        let answered = branch.and_then(|mut branch| {
            let name = branch.person().name.clone();
            answer_a_branch(&ledger, &mut branch).map(|done| (name, done))
        });
        let line = match answered {
            Ok((name, done)) => format!("{name}: {}", counted(done, "request")),
            Err(error) => format!("{caller}: {error}"),
        };
        writeln!(io::stdout(), "{line}").ok(); // nobody may be there to read it
    })?;
    Ok("no call comes any more".to_owned())
}

/// Asks until somebody answers. The same number each time: however many calls it takes, the money moves once.
fn pay(
    caller: &Caller,
    address: &str,
    public: &str,
    transfer: &Transfer,
) -> Result<u64, Box<dyn Error>> {
    let ledger = read_person(public)?;
    let number = &transfer.number;
    let mut last = None;
    for call in 1..=MOST_CALLS {
        let answer = caller.call(address, &ledger).and_then(|mut line| {
            let left = ask(&mut line, transfer)?;
            line.hang_up().ok(); // the answer is here: a goodbye that is lost changes nothing
            Ok(left)
        });
        match answer {
            Ok(left) => return Ok(left),
            Err(CallError::Declined(why)) => return Err(why.into()),
            Err(why) => {
                // Whoever stops here must know that the same number is asked again, and no other.
                writeln!(
                    io::stderr(),
                    "call {call} of {MOST_CALLS}: {why}. If you stop now, ask again with number {number}"
                )
                .ok(); // nobody may be there to read it
                last = Some(why);
            }
        }
        std::thread::sleep(TIME_BETWEEN_CALLS);
    }
    let why = last.map_or(String::new(), |why| why.to_string());
    Err(format!("nobody answers, ask again later with the same number, {number}: {why}").into())
}
