//! till-closing: the day of a shop. Each ticket counts once, and changes the stock, the gift cards and the points in one step; each
//! evening is signed, and holds the evening before.
//!
//! till-closing                               plays two days, then a manager who rewrites them
//! till-closing keygen <secret> <public>      once, on the computer that signs
//! till-closing begin <shop> <public>         once: from the first evening on, no other key closes this shop
//! till-closing take  <shop> <file>           a ticket, or several with a line `---` between them
//! till-closing close <shop> <secret>         signs the day, and opens the next one
//! till-closing check <shop> <public>         every closing, then the ledger against the last one
//! till-closing show  <shop>                  the day that is open

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../../utxo-store/shared/things.rs"]
mod things;
mod till;
use counted::counted;

use signed_pages::{Binder, Page, Seal, begin_with_key, each_page, page_file};
use stage::Stage;
use till::{Refusal, Ticket, Till, value_of};

/// In the folder of the shop: the rows, and the signed pages of the evenings.
const LEDGER: &str = "ledger";
const CLOSINGS: &str = "closings";
/// Whose pages these are: a page signed for another binder is refused here.
const OWNER: &str = "shop";
const FIRST_DAY: u64 = 1;
const BETWEEN_TICKETS: &str = "---";
const NOT_SIGNED: &str = "a row was changed outside a ticket, or an older ledger was put back";
const USAGE: &str = "usage: till-closing
       till-closing keygen <secret> <public>
       till-closing begin <shop> <public>
       till-closing take  <shop> <file>
       till-closing close <shop> <secret>
       till-closing check <shop> <public>
       till-closing show  <shop>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(play_two_days()?.join("\n")),
        ["keygen", secret, public] => keys::keygen(Path::new(secret), Path::new(public)),
        ["begin", shop, public] => {
            let key = keys::read_public_key(Path::new(public))?;
            begin_with_key(&Path::new(shop).join(CLOSINGS), &key)?;
            Ok(format!("{shop}: closed by the key of {public}, and by no other"))
        }
        ["take", shop, file] => {
            let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
            if !text.ends_with('\n') {
                // A number that has lost its last digit is a number too, and a ticket counts once.
                let why = "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line";
                return Err(format!("{file}: {why}").into());
            }
            let Answers { lines, refused } = take_tickets(&mut open(Path::new(shop))?, &text)?;
            if refused == 0 {
                return Ok(lines.join("\n"));
            }
            // Those that were taken have their receipt all the same.
            command::say(lines.join("\n"))?;
            Err(format!("{} refused", counted(refused, "ticket")).into())
        }
        ["close", shop, secret] => close(Path::new(shop), Path::new(secret)),
        ["check", shop, public] => check(Path::new(shop), Path::new(public)),
        ["show", shop] => {
            let day = open_existing(Path::new(shop))?.day()?;
            let (number, tickets) = (day.number, day.tickets);
            Ok(format!(
                "day {number}: {}, {} sold, {} returned",
                counted(tickets, "ticket"),
                counted(day.sold_cents, "cent"),
                day.returned_cents
            ))
        }
        _ => Err(USAGE.into()),
    }
}

/// A shop begins with its first ticket.
fn open(shop: &Path) -> Result<Till, String> {
    Till::open_or_make(&shop.join(LEDGER)).map_err(|why| format!("{}: {why}", shop.display()))
}

fn open_existing(shop: &Path) -> Result<Till, String> {
    Till::open(&shop.join(LEDGER)).map_err(|why| format!("{}: {why}", shop.display()))
}

struct Answers {
    /// One for each ticket: the number of its step, for the receipt, or why it was not taken.
    lines: Vec<String>,
    /// Without those that came before: a till that sends a ticket again, for want of an answer, has what it wanted.
    refused: u64,
}

/// Only the disk stops the others.
fn take_tickets(till: &mut Till, text: &str) -> Result<Answers, Refusal> {
    let mut answers = Answers { lines: Vec::new(), refused: 0 };
    let mut ticket = String::new();
    for line in text.lines().chain([BETWEEN_TICKETS]) {
        if line.trim() != BETWEEN_TICKETS {
            ticket.push_str(line);
            ticket.push('\n');
            continue;
        }
        let name = ticket.lines().next().unwrap_or_default().to_owned();
        match Ticket::read(&ticket).and_then(|ticket| till.take(&ticket)) {
            Ok(taken) => {
                let (step, sold, returned) = (taken.step, taken.sold_cents, taken.returned_cents);
                answers.lines.push(format!(
                    "{name}: taken, step {step}, {} sold, {returned} returned",
                    counted(sold, "cent")
                ));
            }
            Err(Refusal::Failed(why)) => return Err(Refusal::Failed(why)),
            Err(refusal) => {
                answers.refused += u64::from(!matches!(refusal, Refusal::Known(_)));
                answers.lines.push(format!("{name}: REFUSED, {refusal}"));
            }
        }
        ticket.clear();
    }
    Ok(answers)
}

/// Signs the day and opens the next one. The page is on the disk first: a power cut between the two leaves a day that is signed and
/// still open, and the next closing signs it again, with whatever came since.
fn close(shop: &Path, secret: &Path) -> Result<String, Box<dyn Error>> {
    // A key that the disk has damaged signs nothing: `read_secret_key` checks it.
    let secret_key = keys::read_secret_key(secret, keys::structure_of_keys()?)?;
    let mut till = open_existing(shop)?;
    let day = till.day()?;
    let mut binder = Binder::open(&shop.join(CLOSINGS), OWNER)?;
    let seal = binder.add(till.closing()?.as_bytes(), &secret_key)?;
    let next = till.next_day()?;
    Ok(format!(
        "day {} is closed: {}, {} sold, {} returned\nclosing {}, seal {}\nday {next} is open",
        day.number,
        counted(day.tickets, "ticket"),
        counted(day.sold_cents, "cent"),
        day.returned_cents,
        binder.count(),
        hex::encode(&seal),
    ))
}

/// A closing whose signature and place in the binder are good.
struct Closing {
    number: u64,
    day: u64,
    text: String,
    seal: Seal,
}

impl Closing {
    fn read(number: u64, page: Page) -> Result<Self, String> {
        let not_one = "it is not a closing";
        let text = String::from_utf8(page.body).map_err(|_| not_one)?;
        let has_all =
            ["tickets", "sold", "rows"].iter().all(|name| value_of(&text, name).is_some());
        let day = value_of(&text, "day").and_then(|day| day.parse().ok()).filter(|_| has_all);
        Ok(Self { number, day: day.ok_or(not_one)?, text, seal: page.seal })
    }

    fn count(&self, name: &str) -> u64 {
        value_of(&self.text, name).and_then(|count| count.parse().ok()).unwrap_or(0)
    }
}

/// Every closing in one line, with the public key alone, then the last one. When one of them is bad, all the lines are the error.
fn read_closings(shop: &Path, public_key: &[u8]) -> Result<(Vec<String>, Option<Closing>), String> {
    let (mut lines, mut is_one_bad, mut last) = (Vec::new(), false, None::<Closing>);
    each_page(&shop.join(CLOSINGS), OWNER, public_key, |number, page| {
        let last_day = last.as_ref().map_or(0, |closing| closing.day);
        let closing = page.and_then(|page| Closing::read(number, page));
        // A day may be signed twice, after a power cut; it never comes back once a later one was signed.
        let closing = closing.and_then(|closing| match closing.day {
            day if day < last_day => {
                Err(format!("it closes day {day}, after day {last_day} was closed"))
            }
            _ => Ok(closing),
        });
        match closing {
            Ok(closing) => {
                let (day, tickets, sold) =
                    (closing.day, closing.count("tickets"), closing.count("sold"));
                lines.push(format!(
                    "closing {number}: day {day}, {}, {} sold",
                    counted(tickets, "ticket"),
                    counted(sold, "cent")
                ));
                last = Some(closing);
            }
            Err(why) => {
                lines.push(format!("closing {number}: BAD, {why}"));
                is_one_bad = true;
            }
        }
    })?;
    if is_one_bad { Err(lines.join("\n")) } else { Ok((lines, last)) }
}

/// What the ledger is beside the last closing.
enum Ledger {
    AsSigned,
    /// So many tickets came since: the next closing signs them.
    Ahead(u64),
    /// A row was changed outside a ticket, or an older ledger was put back.
    NotTheOneSigned,
}

/// Days and tickets only go forward: a ledger that knows fewer of them than a closing signed is an older one. While no ticket came
/// since, its rows are those that were signed.
fn compare(till: &Till, signed: &Closing) -> Result<Ledger, Refusal> {
    let (day, now) = (till.day()?, till.closing()?);
    let known = value_of(&now, "tickets-known").and_then(|count| count.parse().ok()).unwrap_or(0);
    let is_day_possible = day.number == signed.day || day.number == signed.day + 1;
    if !is_day_possible || known < signed.count("tickets-known") {
        return Ok(Ledger::NotTheOneSigned);
    }
    // After a power cut between the page and the next day, the day that was signed is still the open one.
    let already_signed = if day.number == signed.day { signed.count("tickets") } else { 0 };
    Ok(match day.tickets.saturating_sub(already_signed) {
        0 if value_of(&now, "rows") == value_of(&signed.text, "rows") => Ledger::AsSigned,
        0 => Ledger::NotTheOneSigned,
        tickets_since => Ledger::Ahead(tickets_since),
    })
}

/// Reads every closing, then the ledger beside the last one.
fn check(shop: &Path, public: &Path) -> Result<String, Box<dyn Error>> {
    let public_key = keys::read_public_key(public)?;
    let till = open_existing(shop)?;
    let (mut lines, last) = if shop.join(CLOSINGS).exists() {
        read_closings(shop, &public_key)?
    } else {
        (Vec::new(), None)
    };
    let Some(last) = last else {
        let day = till.day()?.number;
        // Each closing opens the next day: a ledger that is further on had closings, and somebody removed them.
        return if day == FIRST_DAY {
            Ok("no day is closed yet".to_owned())
        } else {
            Err(format!(
                "the ledger is at day {day}, and NOT ONE closing is here: they were removed"
            )
            .into())
        };
    };
    let number = last.number;
    lines.push(match compare(&till, &last)? {
        Ledger::AsSigned => format!("the ledger is as closing {number} signed it"),
        Ledger::Ahead(tickets) => {
            let them = if tickets == 1 { "it" } else { "them" };
            let tickets = counted(tickets, "ticket");
            format!("{tickets} since closing {number}: the next closing signs {them}")
        }
        Ledger::NotTheOneSigned => {
            lines.push(format!(
                "the ledger is NOT the one that closing {number} signed: {NOT_SIGNED}"
            ));
            return Err(lines.join("\n").into());
        }
    });
    let seal = hex::encode(&last.seal);
    lines.push(format!("the last seal is {seal}: compare it with the one that you kept"));
    Ok(lines.join("\n"))
}

const DELIVERY: &str = "ticket R-1\nreceive lamp 10\nreceive book 5\n";
const CARD: &str = "K7QM-3F0T-9XBA-52WE";
/// What the first day of the demonstration sold, and what its manager would rather read.
const TRUE_TOTAL: &[u8] = b"sold 10498";
const LOWER_TOTAL: &[u8] = b"sold 10000";

/// The tickets of the first day: a sale, the same one sent again, more lamps than there are, a ticket that is one cent short, and
/// the same one paid in full with the card, the points and a coin.
fn first_day() -> String {
    [
        format!("ticket T1-1\nsell lamp 2 1999\nload {CARD} 5000\ncash 8998\npoints ada +89\n"),
        format!("ticket T1-1\nsell lamp 2 1999\nload {CARD} 5000\ncash 8998\npoints ada +89\n"),
        "ticket T1-2\nsell lamp 9 1999\ncash 17991\n".to_owned(),
        format!("ticket T1-3\nsell book 1 1500\ncard {CARD} 1400\npoints ada -89\ncash 10\n"),
        format!("ticket T1-4\nsell book 1 1500\ncard {CARD} 1400\npoints ada -89\ncash 11\n"),
    ]
    .join("---\n")
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    let named = |error: std::io::Error| format!("{}: {error}", from.display());
    fs::remove_dir_all(to).ok(); // it may not be there yet
    fs::create_dir_all(to).map_err(named)?;
    for entry in fs::read_dir(from).map_err(named)? {
        let entry = entry.map_err(named)?;
        fs::copy(entry.path(), to.join(entry.file_name())).map_err(named)?;
    }
    Ok(())
}

/// What `check` says of the shop, in one line: the first thing that is wrong, or that the ledger is as it was signed.
fn verdict(shop: &Path, public: &Path) -> String {
    let said = check(shop, public).unwrap_or_else(|refusal| refusal.to_string());
    let wrong = said.lines().find(|line| line.contains("BAD") || line.contains("NOT"));
    let right = || said.lines().find(|line| line.starts_with("the ledger is"));
    wrong.or_else(right).unwrap_or(&said).to_owned()
}

/// Two days of a shop, then its manager, who has the computer and the password, and would like the first day to have sold less.
fn play_two_days() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::new("till-closing")?;
    let (shop, secret, public) =
        (stage.at("shop"), stage.at("shop.secret"), stage.at("shop.public"));
    keys::make_keys(&secret, &public)?;
    let mut lines = take_tickets(&mut open(&shop)?, DELIVERY)?.lines;
    copy_folder(&shop.join(LEDGER), &stage.at("morning"))?;
    lines.extend(take_tickets(&mut open(&shop)?, &first_day())?.lines);
    lines.extend(close(&shop, &secret)?.lines().take(1).map(str::to_owned));
    let second_day = "ticket T2-1\nreturn lamp 1 1999\nchange 1999\n";
    lines.extend(take_tickets(&mut open(&shop)?, second_day)?.lines);
    lines.extend(close(&shop, &secret)?.lines().take(1).map(str::to_owned));
    lines.push(format!("the inspector, with the public key:      {}", verdict(&shop, &public)));

    let (first, second) = (page_file(&shop.join(CLOSINGS), 1), page_file(&shop.join(CLOSINGS), 2));
    let (true_first, true_second) = (fs::read(&first)?, fs::read(&second)?);
    let total = true_first.windows(TRUE_TOTAL.len()).position(|bytes| bytes == TRUE_TOTAL);
    let total = total.ok_or("the first closing has another total")?;
    let mut lowered = true_first.clone();
    lowered[total..total + TRUE_TOTAL.len()].copy_from_slice(LOWER_TOTAL);
    fs::write(&first, lowered)?;
    lines.push(format!("the manager lowers the first day:         {}", verdict(&shop, &public)));
    fs::write(&first, &true_second)?;
    lines.push(format!("puts the second closing in its place:     {}", verdict(&shop, &public)));
    let (own_secret, own_public) = (stage.at("own.secret"), stage.at("own.public"));
    keys::make_keys(&own_secret, &own_public)?;
    let own_key = keys::read_secret_key(&own_secret, keys::structure_of_keys()?)?;
    Binder::open(&stage.at("own"), OWNER)?
        .add(b"day 1\ntickets 1\nsold 100\nrows 00\n", &own_key)?;
    fs::copy(page_file(&stage.at("own"), 1), &first)?;
    lines.push(format!("signs it again with a key of their own:   {}", verdict(&shop, &public)));
    fs::write(&first, &true_first)?;
    copy_folder(&stage.at("morning"), &shop.join(LEDGER))?;
    lines.push(format!("puts back the ledger of the first morning: {}", verdict(&shop, &public)));
    Ok(lines)
}
