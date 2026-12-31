//! The box office of a hall, for the hour when everybody comes at once. The recipe is in `seats.rs`.
//!
//! `sell-seats serve <folder> <file of the seats> <port>`, then your site sends `POST /buy/<seat>`, with the buyer as its body.
//! `GET /sales` gives every seat that is sold; `sell-seats list <folder>` does it when nobody serves. `sell-seats rush <new folder> <buyers> <most at once>` simulates a rush.

use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::io::{self, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/http_message.rs"]
mod http_message;
mod seats;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[path = "../shared/things.rs"]
mod things;
use counted::counted;

use http_message::{Message, NotRead, Until, let_them_read, name_in_address};
use seats::{Answer, BoxOffice, KEPT, Sale, sales_in};
use things::{NotOpened, Things};

/// How many buyers one write to the disk may serve.
const MOST_AT_ONCE: usize = 1_000;
const SEATS_OF_A_RUSH: usize = 500;
const MAX_BODY_BYTES: u64 = 16 * 1024;
const MAX_BUYER_BYTES: usize = 500;
/// The others wait in the queue of the system. A program may open 256 files on macOS, and each client is one: the folder needs some too.
const MOST_CLIENTS_AT_ONCE: usize = 200;
/// What a client has for its whole request, however slowly it sends.
const PATIENCE: Duration = Duration::from_secs(5);
/// The system refuses a call when too many files are open: it goes better a moment later.
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);
const NOT_IN_AN_ADDRESS: &str = "this seat is not written as in an address: a % is written %25, a space %20, and letters are in UTF-8\n";
const MAYBE_SOLD: &str =
    "the seat may be sold all the same: look in /sales whose it is before you ask again\n";
const USAGE: &str = "usage: sell-seats serve <folder> <file of the seats> <port> | list <folder> | go-back <folder> \
                     | rush <new folder> <buyers> <most at once>";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["serve", folder, seats, port] => {
            let text = fs::read_to_string(seats).map_err(|error| format!("{seats}: {error}"))?;
            let hall = seats_in(&text).map_err(|error| format!("{seats}: {error}"))?;
            let port = port.parse().map_err(|_| format!("{port}: a port goes from 0 to 65535"))?;
            let seat_count = hall.len();
            let office = BoxOffice::open(Path::new(folder), hall, MOST_AT_ONCE);
            let office = office.map_err(|error| what_to_do(folder, &error))?;
            command::say(format!(
                "{}, {} sold",
                counted(seat_count, "seat"),
                office.sales()?.len()
            ))?;
            serve(port, &office)
        }
        ["list", folder] => {
            let sales = sales_in(Path::new(folder)).map_err(|error| what_to_do(folder, &error))?;
            sales.iter().try_for_each(|(number, sale)| command::say(format!("{number} {sale}")))
        }
        ["go-back", folder] => {
            let sold = Things::open_before_the_damage(Path::new(folder), KEPT);
            let last = sold.map_err(|error| what_to_do(folder, &error))?.last_step();
            command::say(format!(
                "the last sale is {last}: sell again the seats of the tickets after it"
            ))
        }
        ["rush", folder, buyers, most_at_once] => {
            let number = |text: &str| text.parse().map_err(|_| format!("{text}: give a number"));
            rush(Path::new(folder), number(buyers)?, number(most_at_once)?)
        }
        _ => Err(USAGE.into()),
    }
}

/// Spaces and ends of lines stand between two seats. One that has a space in its name is between quotation marks: `"Balcony 12"`.
fn seats_in(text: &str) -> Result<HashSet<String>, String> {
    // Excel, and some editors under Windows, write this mark in front of a file, and nobody sees it.
    let text = text.trim_start_matches('\u{feff}');
    let mut seats = HashSet::new();
    for (place, piece) in text.split('"').enumerate() {
        let is_between_marks = place % 2 == 1;
        let names = if is_between_marks { vec![piece] } else { piece.split_whitespace().collect() };
        for name in names {
            if name.trim().is_empty() || name.contains(char::is_control) {
                return Err("a quotation mark is alone, or has no seat after it".to_owned());
            }
            if !seats.insert(name.to_owned()) {
                return Err(format!(
                    "the seat {name} is there twice. When a name has a space in it, write it between quotation marks: \"Balcony 12\""
                ));
            }
        }
    }
    if seats.is_empty() { Err("there is no seat in it".to_owned()) } else { Ok(seats) }
}

fn what_to_do(folder: &str, error: &NotOpened) -> String {
    match error {
        NotOpened::Damaged { last_step, lost_steps } => format!(
            "{folder}: a file is damaged or missing, and the {} after number {last_step} cannot be read. Nothing was \
             changed. Put back your last copy of the folder, or run `sell-seats go-back {folder}`; then sell again, to the same buyers, \
             the seats of the tickets that are missing, before you open to anybody else",
            counted(*lost_steps, "sale")
        ),
        NotOpened::NoWayBack(reason) => format!(
            "{folder}: a file is damaged or missing, and no sale can be read. Nothing was changed. Put back your last copy of the folder: \
             then sell again, to the same buyers, the seats of the tickets that came after it, before you open to anybody else ({reason})"
        ),
        NotOpened::InUse => format!(
            "{folder}: the box office is open, and has this folder. Ask it: curl http://127.0.0.1:<port>/sales"
        ),
        other => format!("{folder}: {other}"),
    }
}

fn lines_of(sales: &[Sale]) -> String {
    sales.iter().map(|(number, sale)| format!("{number} {sale}\n")).collect()
}

/// Many people and few seats, each person on a thread, all at the same instant.
fn rush(folder: &Path, buyers: usize, most_at_once: usize) -> Result<(), Box<dyn Error>> {
    if folder.exists() {
        return Err(format!("{}: it is there already, give a new folder", folder.display()).into());
    }
    let seats = (0..SEATS_OF_A_RUSH).map(|seat| format!("S{seat}")).collect();
    let office = BoxOffice::open(folder, seats, most_at_once)?;
    let start = Instant::now();
    let answers: Vec<Answer> = thread::scope(|scope| {
        let office = &office;
        let buy = |buyer: usize| {
            move || office.buy(&format!("S{}", buyer % SEATS_OF_A_RUSH), &format!("buyer {buyer}"))
        };
        let threads: Vec<_> = (0..buyers).map(|buyer| scope.spawn(buy(buyer))).collect();
        threads.into_iter().filter_map(|thread| thread.join().ok()).collect()
    });
    let milliseconds = start.elapsed().as_millis();
    let sold = answers.iter().filter(|answer| matches!(answer, Answer::Sold { .. })).count();
    let taken = answers.iter().filter(|answer| **answer == Answer::Taken).count();
    command::say(format!(
        "{buyers} people, {SEATS_OF_A_RUSH} seats: {sold} sold, {taken} too late"
    ))?;
    command::say(format!("in {milliseconds} milliseconds"))
}

/// Only the programs of this machine can call: your site stands before it.
fn serve(port: u16, office: &BoxOffice) -> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    command::say(format!("http://{}/", listener.local_addr()?))?;
    let places = Arc::new(Places::default());
    loop {
        let Ok((client, _address)) = listener.accept() else {
            thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
            continue;
        };
        let office = office.clone();
        let place = Place::wait_for_one(&places);
        // Each client has its thread: a slow one makes nobody wait.
        thread::spawn(move || {
            if let Err(error) = answer(&client, &office, PATIENCE) {
                writeln!(io::stderr(), "a client left: {error}").ok(); // nobody may be there to read it
            }
            drop(client);
            drop(place);
        });
    }
}

/// How many clients are answered now.
#[derive(Default)]
struct Places {
    taken: Mutex<usize>,
    one_is_free: Condvar,
}

/// The place of one client, free again once it is dropped.
struct Place(Arc<Places>);

impl Place {
    fn wait_for_one(places: &Arc<Places>) -> Self {
        let taken = places.taken.lock().unwrap_or_else(PoisonError::into_inner);
        let is_full = |taken: &mut usize| *taken >= MOST_CLIENTS_AT_ONCE;
        let taken = places.one_is_free.wait_while(taken, is_full);
        *taken.unwrap_or_else(PoisonError::into_inner) += 1;
        Self(Arc::clone(places))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        *self.0.taken.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.one_is_free.notify_one();
    }
}

fn answer(client: &TcpStream, office: &BoxOffice, patience: Duration) -> io::Result<()> {
    client.set_write_timeout(Some(patience))?;
    let mut source = BufReader::new(Until { client, end: Instant::now() + patience });
    let message = Message::read(&mut source, MAX_BODY_BYTES)
        .and_then(|message| message.refusal_of_a_page().map_or(Ok(message), Err));
    let request = match message {
        Ok(message) => read_request(message),
        // Nothing is sold to a buyer whose name did not come whole.
        Err(NotRead::Gone(error)) => return Err(error),
        Err(NotRead::Refused { status, reason }) => {
            write_answer(client, status, &format!("{reason}\n"))?;
            let_them_read(client, &mut source);
            return Ok(());
        }
    };
    let (status, text) = match request {
        Request::Unknown => {
            ("404 Not Found", "send POST /buy/<seat>, and who buys, or GET /sales\n".to_owned())
        }
        Request::BadName => ("400 Bad Request", NOT_IN_AN_ADDRESS.to_owned()),
        Request::Sales => match office.sales() {
            Ok(sales) => ("200 OK", lines_of(&sales)),
            Err(error) => ("500 Internal Server Error", format!("{error}\n")),
        },
        Request::Buy { seat, buyer } => match office.buy(&seat, &buyer) {
            Answer::Sold { sale } => ("201 Created", format!("{seat} is yours, sale {sale}\n")),
            Answer::Taken => ("409 Conflict", format!("{seat} is taken\n")),
            Answer::NoSuchSeat => ("404 Not Found", format!("there is no seat {seat}\n")),
            Answer::Failed(reason) => {
                ("500 Internal Server Error", format!("{reason}\n{MAYBE_SOLD}"))
            }
        },
    };
    write_answer(client, status, &text)
}

fn write_answer(mut client: &TcpStream, status: &str, text: &str) -> io::Result<()> {
    write!(client, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n", text.len())?;
    write!(client, "Connection: close\r\n\r\n{text}")
}

enum Request {
    Buy { seat: String, buyer: String },
    Sales,
    BadName,
    Unknown,
}

fn read_request(message: Message) -> Request {
    if message.first_line.starts_with("GET /sales ") {
        return Request::Sales;
    }
    let seat = message.first_line.strip_prefix("POST /buy/");
    let seat = seat.and_then(|rest| rest.split(' ').next()).map(name_in_address);
    let buyer = String::from_utf8(message.body).ok().filter(|buyer| is_a_buyer(buyer));
    match (seat, buyer) {
        (Some(Some(seat)), Some(buyer)) => Request::Buy { seat, buyer },
        (Some(None), Some(_)) => Request::BadName,
        _ => Request::Unknown,
    }
}

/// Nobody would know whose seat it is without a name; and on two lines, one buyer would be two sales in the list.
fn is_a_buyer(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= MAX_BUYER_BYTES && !name.contains(char::is_control)
}

#[cfg(test)]
mod tests;
