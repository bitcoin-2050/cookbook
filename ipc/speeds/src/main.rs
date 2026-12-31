//! One program asks another one, through a socket, and has its own words back: with the crate, or with a line of JSON for each question and each
//! answer, as most programs that write this by hand.
//!
//! `ipc-speeds <crate or json> <text or file> <bytes in each> <questions>`. A piece of a file holds any bytes, that JSON writes as letters, in base64.

use std::borrow::Cow;
use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use bitcoin2050_ipc::rpc::ExceptionInfo;
use bitcoin2050_ipc::rpc::client::ClientConnection;
use bitcoin2050_ipc::rpc::server::{Capability, IncomingCall, ServerSettings, serve_connection};
use bitcoin2050_ipc::schema::{Execution, InterfaceId, Method};
use bitcoin2050_ipc::wire::{PointerField, StructSize};
use serde::{Deserialize, Serialize};

const USAGE: &str = "usage: ipc-speeds <crate or json> <text or file> <bytes in each> <questions>";

const ECHO: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0050);
const SAY_AGAIN: Method =
    Method { interface: ECHO, ordinal: 0, name: "say_again", execution: Execution::OnEventLoop };
const MESSAGE: StructSize = StructSize::new(0, 1);
const CONTENT: PointerField = PointerField::new(0);

/// What a question holds, and its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Content {
    Text,
    File,
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ipc-speeds: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str]) -> Result<String, Box<dyn Error>> {
    let [side, kind, size, count] = words else { return Err(USAGE.into()) };
    let kind = match *kind {
        "text" => Content::Text,
        "file" => Content::File,
        _ => return Err(USAGE.into()),
    };
    let (size, count): (usize, usize) = (size.parse()?, count.parse()?);
    let question = example_of(kind, size);
    let mut ask = match *side {
        "crate" => with_the_crate(kind)?,
        "json" => with_json(kind)?,
        _ => return Err(USAGE.into()),
    };
    for _ in 0..count {
        if ask(&question)? != question {
            return Err("the answer is not the question".into());
        }
    }
    Ok(format!("{count} answers of {size} bytes"))
}

/// Letters for a text, and every byte for a file.
fn example_of(kind: Content, size: usize) -> Vec<u8> {
    let letters = b"The harbour, engraving 12 of 100. ";
    match kind {
        Content::Text => letters.iter().copied().cycle().take(size).collect(),
        Content::File => (0..=u8::MAX).cycle().take(size).collect(),
    }
}

/// Asks one thing, and gives the answer.
type Ask = Box<dyn FnMut(&[u8]) -> Result<Vec<u8>, Box<dyn Error>>>;

/// Says the same thing again.
struct Echo(Content);

impl Capability for Echo {
    fn interface(&self) -> InterfaceId {
        ECHO
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        (ordinal == SAY_AGAIN.ordinal).then_some(SAY_AGAIN)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        // Kept, as a program does with what it is asked.
        match self.0 {
            Content::Text => {
                let content = call.params().pointer(CONTENT).text()?.to_owned();
                let root = call.results().init_root(MESSAGE)?;
                Ok(call.results().set_text(root, CONTENT, &content)?)
            }
            Content::File => {
                let content = call.params().pointer(CONTENT).data()?.unwrap_or_default().to_vec();
                let root = call.results().init_root(MESSAGE)?;
                Ok(call.results().set_data(root, CONTENT, &content)?)
            }
        }
    }
}

fn with_the_crate(kind: Content) -> Result<Ask, Box<dyn Error>> {
    let (ours, theirs) = UnixStream::pair()?;
    thread::spawn(move || {
        serve_connection(theirs, Arc::new(Echo(kind)), ServerSettings::new("speeds"))
    });
    let connection = ClientConnection::over(ours)?;
    let answer = connection.bootstrap()?.wait()?;
    let echo = answer.content_capability()?.ok_or("nobody answers")?;
    Ok(Box::new(move |question| {
        let _open = &connection; // the line ends when this goes
        let answer = echo.call(SAY_AGAIN, |params| {
            let root = params.init_root(MESSAGE)?;
            match (kind, str::from_utf8(question)) {
                (Content::Text, Ok(text)) => params.set_text(root, CONTENT, text),
                _ => params.set_data(root, CONTENT, question),
            }
        })?;
        Ok(answer.read(|results| {
            let content = results.pointer(CONTENT);
            Ok(match kind {
                Content::Text => content.text()?.as_bytes().to_vec(),
                Content::File => content.data()?.unwrap_or_default().to_vec(),
            })
        })?)
    }))
}

/// A question or an answer, on one line. Its text is taken as it is on the line when nothing in it had to be written otherwise.
#[derive(Serialize, Deserialize)]
struct Line<'line> {
    id: u64,
    method: &'line str,
    #[serde(borrow)]
    content: Cow<'line, str>,
}

fn with_json(kind: Content) -> Result<Ask, Box<dyn Error>> {
    let (ours, theirs) = UnixStream::pair()?;
    thread::spawn(move || say_again_in_json(kind, theirs).map_err(|error| error.to_string()));
    let (mut speak, mut hear) = (ours.try_clone()?, BufReader::new(ours));
    let (mut id, mut text) = (0, String::new());
    Ok(Box::new(move |question| {
        id += 1;
        write_line(&mut speak, id, &in_letters(kind, question)?)?;
        text.clear();
        hear.read_line(&mut text)?;
        let answer: Line<'_> = serde_json::from_str(&text)?;
        if answer.id != id {
            return Err("the answer of another question".into());
        }
        from_letters(kind, &answer.content)
    }))
}

fn say_again_in_json(kind: Content, line: UnixStream) -> Result<(), Box<dyn Error>> {
    let (mut speak, mut hear) = (line.try_clone()?, BufReader::new(line));
    let mut text = String::new();
    while hear.read_line(&mut text)? > 0 {
        let question: Line<'_> = serde_json::from_str(&text)?;
        let content = from_letters(kind, &question.content)?;
        write_line(&mut speak, question.id, &in_letters(kind, &content)?)?;
        text.clear();
    }
    Ok(())
}

fn write_line(speak: &mut UnixStream, id: u64, content: &str) -> Result<(), Box<dyn Error>> {
    let line = Line { id, method: "say_again", content: Cow::Borrowed(content) };
    let mut line = serde_json::to_string(&line)?;
    line.push('\n');
    Ok(speak.write_all(line.as_bytes())?)
}

fn in_letters(kind: Content, content: &[u8]) -> Result<Cow<'_, str>, Box<dyn Error>> {
    Ok(match kind {
        Content::Text => Cow::Borrowed(str::from_utf8(content)?),
        Content::File => Cow::Owned(BASE64_STANDARD.encode(content)),
    })
}

fn from_letters(kind: Content, letters: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(match kind {
        Content::Text => letters.as_bytes().to_vec(),
        Content::File => BASE64_STANDARD.decode(letters)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(words: &[&str]) -> String {
        run(words).unwrap_err().to_string()
    }

    #[test]
    fn passing_both_sides_answer_every_question() {
        for side in ["crate", "json"] {
            for kind in ["text", "file"] {
                for size in ["0", "1", "1024", "300000"] {
                    let done = run(&[side, kind, size, "3"]).unwrap();
                    assert_eq!(done, format!("3 answers of {size} bytes"));
                }
            }
        }
    }

    #[test]
    fn breaking_a_word_that_is_none_of_these_is_told() {
        assert_eq!(refusal(&["crate", "text", "32"]), USAGE);
        assert_eq!(refusal(&["grpc", "text", "32", "1"]), USAGE);
        assert_eq!(refusal(&["crate", "film", "32", "1"]), USAGE);
        assert_eq!(refusal(&["crate", "text", "few", "1"]), "invalid digit found in string");
    }

    /// Quotes and line ends have to be written otherwise in JSON, and accents need not.
    #[test]
    fn neutral_a_text_that_json_writes_otherwise_comes_back_as_it_was() {
        let text = "\"the harbour\"\n\\ été \u{1b}".as_bytes();
        assert_eq!(with_json(Content::Text).unwrap()(text).unwrap(), text);
        assert_eq!(with_the_crate(Content::Text).unwrap()(text).unwrap(), text);
    }

    #[test]
    fn inverse_what_is_put_in_letters_comes_out() {
        let bytes = example_of(Content::File, 1_000);
        let letters = in_letters(Content::File, &bytes).unwrap();
        assert_eq!(from_letters(Content::File, &letters).unwrap(), bytes);
    }

    #[test]
    fn derived_a_text_is_all_letters_and_a_file_has_every_byte() {
        assert!(example_of(Content::Text, 500).is_ascii());
        let file = example_of(Content::File, 256);
        assert!((0..=u8::MAX).all(|byte| file.contains(&byte)));
    }
}
