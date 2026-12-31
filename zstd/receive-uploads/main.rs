//! A small web server that takes compressed files from anybody, and stops those that would fill its disk or its memory.
//!
//! `receive-uploads <folder> [<address>]`, then `curl --data-binary @report.csv.zst http://127.0.0.1:8080/`.

use std::io;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/days.rs"]
mod days;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
mod receive;
#[path = "../shared/web.rs"]
mod web;

use command::{run, say};
use receive::{Inbox, Refusal};
use web::{Refused, Request, listen, serve};

/// What one upload may take on the connection.
const MAX_UPLOAD_BYTES: u64 = 20_000_000;

const USAGE: &str = "usage: receive-uploads <folder> [<address>]";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let [folder, address @ ..] = arguments else {
            return Err(USAGE.into());
        };
        let listener = listen(address)?;
        let inbox = Inbox::open(Path::new(folder))?;
        say(format!("send files to http://{}/", listener.local_addr()?));
        serve(&listener, move |request| answer(request, &inbox))
    })
}

/// Takes the file of one request, and gives back what was answered.
fn answer(mut request: Request<'_>, inbox: &Inbox) -> io::Result<String> {
    let (status, text) = if request.method == "POST" {
        match request.body(MAX_UPLOAD_BYTES).map(|file| inbox.receive(file)) {
            Ok(Ok((path, bytes))) => {
                let name = path.file_name().unwrap_or_default().display();
                ("201 Created", format!("{bytes} bytes are in {name}"))
            }
            Ok(Err(refusal)) => (status_of(&refusal), refusal.to_string()),
            Err(error) => (status_of_error(&error), error.to_string()),
        }
    } else {
        ("405 Method Not Allowed", "send a file with POST".into())
    };
    request.answer(status, &[("Content-Type", "text/plain")], format!("{text}\n").as_bytes())?;
    Ok(format!("{status}: {text}"))
}

fn status_of(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::TooLarge | Refusal::NeedsMemory(_) => "413 Content Too Large",
        Refusal::InboxFull => "507 Insufficient Storage",
        Refusal::Damaged(_) => "400 Bad Request",
        Refusal::Failed(error) => status_of_error(error),
    }
}

/// A file that was cut on its way is not a fault of ours, and a disk that fails is one.
fn status_of_error(error: &io::Error) -> &'static str {
    Refused::of(error).map_or("500 Internal Server Error", |refused| refused.status)
}

#[cfg(test)]
mod tests;
