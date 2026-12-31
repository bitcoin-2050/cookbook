//! The second step of a login: the six digits that a phone shows, and that change every thirty seconds.
//!
//! `login-codes new <file> <service> <account>` draws a secret, keeps it in the file, and prints the link for the phone;
//! `login-codes paper <file>` draws ten codes to print, for the day when the phone is lost;
//! `login-codes check <file> <code>` judges a code; `login-codes reopen <file>` ends the wait that wrong codes began;
//! `login-codes phone <file>` shows the code of now, to try it without a phone.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

mod codes;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod login_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
use codes::{Answer, Login};

fn main() -> ExitCode {
    command::run(|words| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        match words {
            ["new", file, service, account] => {
                let login = Login::new()?;
                // Written before it is shown: a phone never holds a secret that we lost.
                login_file::create(Path::new(file), &login)?;
                writeln!(command::screen(), "{}", login.link(service, account))?;
                Ok(ExitCode::SUCCESS)
            }
            ["paper", file] => {
                let codes = login_file::update(Path::new(file), Login::new_paper_codes)??;
                writeln!(command::screen(), "{}", codes.join("\n"))?;
                Ok(ExitCode::SUCCESS)
            }
            ["phone", file] => {
                let code = login_file::read(Path::new(file))?.code_at(now);
                writeln!(command::screen(), "{code}")?;
                Ok(ExitCode::SUCCESS)
            }
            ["check", file, typed] => {
                let answer = login_file::update(Path::new(file), |login| login.answer(typed, now))?;
                writeln!(command::screen(), "{}", in_words(&answer))?;
                let is_welcome = answer == Answer::Welcome;
                Ok(if is_welcome { ExitCode::SUCCESS } else { ExitCode::FAILURE })
            }
            ["reopen", file] => {
                login_file::update(Path::new(file), Login::reopen)?;
                writeln!(command::screen(), "open again")?;
                Ok(ExitCode::SUCCESS)
            }
            _ => Err("usage: login-codes new <file> <service> <account> \
                      | paper <file> | check <file> <code> | reopen <file> | phone <file>"
                .into()),
        }
    })
}

fn in_words(answer: &Answer) -> String {
    match answer {
        Answer::Welcome => "welcome".to_owned(),
        Answer::Wrong => "wrong code".to_owned(),
        Answer::UsedAlready => "this code was used: wait for the next one".to_owned(),
        Answer::Wait { seconds } => format!("too many wrong codes: wait {seconds} seconds"),
    }
}

#[cfg(test)]
mod tests;
