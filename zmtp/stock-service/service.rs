//! Asks and answers about the stock, from one machine to another.

#![allow(dead_code, reason = "who asks takes a part of it, and who answers another")]

use std::error::Error;
use std::fmt;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::link::{Line, Link, LinkError, Report};
use crate::stock::{Stock, Way};

/// An order of a hundred products, and its answer.
const LARGEST_MESSAGE_BYTES: usize = 32 * 1024;
const LONGEST_SILENCE: Duration = Duration::from_secs(15);
const LONGEST_DELAY: Duration = Duration::from_secs(15);
/// How long an answer may take, before we ask again.
const PATIENCE: Duration = Duration::from_secs(5);
const ATTEMPTS: u32 = 3;
const PAUSE_BEFORE_ASKING_AGAIN: Duration = Duration::from_secs(1);

pub fn line(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_MESSAGE_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "stock-service 1", largest_bytes, longest_silence, longest_delay, report }
}

/// Answers those whose key is in the folder, for ever.
pub fn serve(line: &Line, listener: &TcpListener, keys: &Path, stock: Stock) -> ! {
    let stock = Mutex::new(stock);
    line.serve(listener, keys, move |name, client| answer_one(name, client, &stock))
}

/// Until the client says goodbye.
fn answer_one(name: &str, client: &mut Link, stock: &Mutex<Stock>) -> Result<(), Box<dyn Error>> {
    while let Some(question) = client.hear()? {
        let words: Vec<&str> =
            question.iter().map(|word| str::from_utf8(word)).collect::<Result<_, _>>()?;
        let mut stock = stock.lock().map_err(|_| "a thread stopped")?;
        let answer = match words.as_slice() {
            ["count", product] => stock.count(product).map(|left| format!("{left} left")),
            ["add", number, goods @ ..] => stock.move_goods(Way::In, name, number, goods),
            ["take", number, goods @ ..] => stock.move_goods(Way::Out, name, number, goods),
            _ => Err("a question is count, add or take".to_owned()),
        };
        drop(stock); // the others do not wait for this client to read
        match answer {
            Ok(answer) => client.say(&[b"yes", answer.as_bytes()])?,
            Err(reason) => client.say(&[b"no", reason.as_bytes()])?,
        }
    }
    Ok(())
}

/// No answer came.
#[derive(Debug)]
pub struct NoAnswer {
    pub why: LinkError,
    /// The question left, at this call or at one before, and nobody knows whether the service did what it asks.
    pub may_be_done: bool,
}

impl fmt::Display for NoAnswer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let next =
            if self.may_be_done { "ask again, with the same number" } else { "nothing was asked" };
        write!(formatter, "{}: {next}", self.why)
    }
}

impl Error for NoAnswer {}

/// Asks, and asks again when no answer comes: the service may be starting again. With the number of the order in the question, it is
/// done once all the same. The inner error is an answer: the service said no. The outer one says whether the question left.
pub fn ask(
    line: &Line,
    address: &str,
    key_file: &Path,
    question: &[&str],
) -> Result<Result<String, String>, NoAnswer> {
    let (mut attempt, mut may_be_done) = (1, false);
    loop {
        match ask_once(line, address, key_file, question) {
            Err(error) => {
                may_be_done |= error.may_be_done;
                if attempt == ATTEMPTS || !error.why.may_pass() {
                    return Err(NoAnswer { may_be_done, ..error });
                }
                (line.report)(format!("{}: asking again", error.why));
            }
            answer => return answer,
        }
        attempt += 1;
        thread::sleep(PAUSE_BEFORE_ASKING_AGAIN);
    }
}

pub fn ask_once(
    line: &Line,
    address: &str,
    key_file: &Path,
    question: &[&str],
) -> Result<Result<String, String>, NoAnswer> {
    let call = line.call(address, key_file);
    let mut link = call.map_err(|why| NoAnswer { why, may_be_done: false })?;
    let answer = ask_on(&mut link, question).map_err(|why| {
        let stayed_here = matches!(why, LinkError::TooLong { .. } | LinkError::Here(_));
        NoAnswer { why, may_be_done: !stayed_here }
    })?;
    link.hang_up().ok(); // the answer is here: what happens to the line is no matter
    Ok(answer)
}

/// One question, on a line that is open.
pub fn ask_on(link: &mut Link, question: &[&str]) -> Result<Result<String, String>, LinkError> {
    let words: Vec<&[u8]> = question.iter().map(|word| word.as_bytes()).collect();
    link.say(&words)?;
    let answer = link.hear_within(PATIENCE)?.ok_or(LinkError::HungUp)?;
    let [verdict, words] = answer.as_slice() else {
        return Err(LinkError::NotTheOtherEnd);
    };
    let words = String::from_utf8_lossy(words).into_owned();
    Ok(if verdict == b"yes" { Ok(words) } else { Err(words) })
}
