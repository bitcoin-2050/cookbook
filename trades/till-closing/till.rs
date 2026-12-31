//! The ledger of a shop: the stock, the gift cards, the points of the customers, and the tickets that were taken. A ticket is one step:
//! the stock falls, the card pays, the points move and the ticket is remembered, all of it or nothing. In the evening, `closing` gives
//! the text to sign: the totals of the day, and a fingerprint of every row.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fmt::{self, Display};
use std::path::Path;

use bitcoin2050_primitives::{Sha256, hex};

use crate::counted::counted;
use crate::things::{Key, NotDone, NotOpened, Thing, Things, key_of};

/// What a row may hold: the folder takes no more.
const MOST_NUMBER: u64 = 2_100_000_000_000_000;
/// The longest name of an article, of a customer or of a ticket.
const MOST_NAME_BYTES: usize = 200;
const FIRST_LINE: &str = "the first line is `ticket <number>`";
/// What the folder keeps, as it is written there.
pub(crate) const KEPT: &str = "the ledger of a till";

/// The kinds of rows. Each has its letter: it goes in the name that is hashed, so that an article and a customer of the same name are
/// two rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Stock,
    Card,
    Points,
    Ticket,
    /// One row: the day that is open, and what it has seen.
    Day,
}

impl Kind {
    fn letter(self) -> u8 {
        match self {
            Self::Stock => b'S',
            Self::Card => b'C',
            Self::Points => b'P',
            Self::Ticket => b'T',
            Self::Day => b'D',
        }
    }
}

/// Why a ticket was not taken. The ledger is then as it was, but after `Failed`: open it again.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The line of the ticket, from 1, and what is wrong with it.
    Line(usize, String),
    /// The same ticket came before, line for line: it is not counted twice.
    Known(String),
    /// A ticket came before under this number, and said something else: two tills that count alike, or a file that was cut on the way.
    OtherLines(String),
    UnknownArticle(String),
    NotEnoughStock {
        article: String,
        held: u64,
        asked: u64,
    },
    NoSuchCard,
    OnlyOnCard {
        held: u64,
        asked: u64,
    },
    OnlyPoints {
        customer: String,
        held: u64,
        asked: u64,
    },
    /// What the lines sell is not what the lines pay, to the cent.
    DoesNotBalance {
        owed_cents: i128,
        paid_cents: i128,
    },
    TooLarge(String),
    /// The disk: nothing is sure.
    Failed(String),
}

/// One line of a ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// A delivery: the stock rises, and the article is known from then on.
    Receive {
        article: String,
        units: u64,
    },
    Sell {
        article: String,
        units: u64,
        unit_cents: u64,
    },
    /// A customer brings an article back: the stock rises, and the ticket owes them its price.
    Return {
        article: String,
        units: u64,
        unit_cents: u64,
    },
    /// A gift card is sold, or filled again: it is paid like an article.
    Load {
        code: String,
        cents: u64,
    },
    Card {
        code: String,
        cents: u64,
    },
    Cash {
        cents: u64,
    },
    /// Cash given back, for a return.
    Change {
        cents: u64,
    },
    Earn {
        customer: String,
        points: u64,
    },
    /// A point pays one cent.
    Spend {
        customer: String,
        points: u64,
    },
}

/// A ticket: the number that makes it count once, and its lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub number: String,
    pub lines: Vec<Line>,
}

/// The day that is open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Day {
    pub number: u64,
    pub tickets: u64,
    pub sold_cents: u64,
    pub returned_cents: u64,
}

/// What a ticket did: the number of its step goes on the receipt of the customer.
#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub step: u64,
    pub sold_cents: u64,
    pub returned_cents: u64,
}

pub struct Till {
    things: Things,
}

impl Ticket {
    /// `ticket T1-000123`, then a line for each thing sold, brought back or paid. An empty line, and one that starts with `#`, say
    /// nothing.
    pub fn read(text: &str) -> Result<Self, Refusal> {
        let mut number = None;
        let mut lines = Vec::new();
        let said = text.lines().map(str::trim);
        for (position, line) in (1..).zip(said).filter(|(_, line)| !is_for_nobody(line)) {
            let at_line = |reason: String| Refusal::Line(position, reason);
            match (line.strip_prefix("ticket "), &number) {
                (Some(given), None) => number = Some(one_word(given).map_err(at_line)?),
                (Some(_), Some(_)) => return Err(at_line("a ticket has one number".to_owned())),
                (None, None) => return Err(at_line(FIRST_LINE.to_owned())),
                (None, Some(_)) => lines.push(read_line(line).map_err(at_line)?),
            }
        }
        let number = number.ok_or_else(|| Refusal::Line(1, FIRST_LINE.to_owned()))?;
        Ok(Self { number, lines })
    }

    /// The SHA-256 of its lines: a ticket that comes again has the same one, and another sale under its number has not.
    fn print(&self) -> [u8; 32] {
        let lines: Vec<String> = self.lines.iter().map(Line::to_string).collect();
        Sha256::digest(lines.join("\n").as_bytes())
    }
}

/// The line, as a ticket writes it.
impl Display for Line {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Receive { article, units } => write!(formatter, "receive {article} {units}"),
            Self::Sell { article, units, unit_cents } => {
                write!(formatter, "sell {article} {units} {unit_cents}")
            }
            Self::Return { article, units, unit_cents } => {
                write!(formatter, "return {article} {units} {unit_cents}")
            }
            Self::Load { code, cents } => write!(formatter, "load {code} {cents}"),
            Self::Card { code, cents } => write!(formatter, "card {code} {cents}"),
            Self::Cash { cents } => write!(formatter, "cash {cents}"),
            Self::Change { cents } => write!(formatter, "change {cents}"),
            Self::Earn { customer, points } => write!(formatter, "points {customer} +{points}"),
            Self::Spend { customer, points } => write!(formatter, "points {customer} -{points}"),
        }
    }
}

fn is_for_nobody(line: &str) -> bool {
    line.is_empty() || line.starts_with('#')
}

fn one_word(given: &str) -> Result<String, String> {
    let given = given.trim();
    if given.is_empty() || given.contains(char::is_whitespace) {
        return Err("the number of a ticket is one word".to_owned());
    }
    name_of(Some(given), "the number")
}

fn name_of(word: Option<&str>, what: &str) -> Result<String, String> {
    let word = word.ok_or_else(|| format!("{what} is missing"))?;
    if word.len() > MOST_NAME_BYTES {
        return Err(format!("{what} has more than {MOST_NAME_BYTES} bytes"));
    }
    Ok(word.to_owned())
}

/// From 1: a line that sells nothing, or pays nothing, is a typing error.
fn number_of(word: Option<&str>, what: &str) -> Result<u64, String> {
    let word = word.ok_or_else(|| format!("{what} is missing"))?;
    let is_digits = !word.is_empty() && word.bytes().all(|letter| letter.is_ascii_digit());
    let number = word.parse::<u64>().ok().filter(|_| is_digits);
    let in_range = number.filter(|number| (1..=MOST_NUMBER).contains(number));
    in_range.ok_or_else(|| format!("{what} goes from 1 to {MOST_NUMBER}, and this is {word}"))
}

fn read_line(line: &str) -> Result<Line, String> {
    let mut words = line.split_whitespace();
    let verb = words.next().unwrap_or_default();
    let mut name = |what: &str| name_of(words.next(), what);
    let read = match verb {
        "receive" | "sell" | "return" => {
            let article = name("the article")?;
            let units = number_of(words.next(), "the number of units")?;
            match verb {
                "receive" => Line::Receive { article, units },
                "sell" => {
                    Line::Sell { article, units, unit_cents: number_of(words.next(), "the price")? }
                }
                _ => Line::Return {
                    article,
                    units,
                    unit_cents: number_of(words.next(), "the price")?,
                },
            }
        }
        "load" => {
            Line::Load { code: name("the code")?, cents: number_of(words.next(), "the amount")? }
        }
        "card" => {
            Line::Card { code: name("the code")?, cents: number_of(words.next(), "the amount")? }
        }
        "cash" => Line::Cash { cents: number_of(words.next(), "the amount")? },
        "change" => Line::Change { cents: number_of(words.next(), "the amount")? },
        "points" => read_points(name("the customer")?, words.next())?,
        other => return Err(format!("{other}: not a word of a ticket")),
    };
    match words.next() {
        Some(more) => Err(format!("{more}: a word too many")),
        None => Ok(read),
    }
}

fn read_points(customer: String, change: Option<&str>) -> Result<Line, String> {
    let change = change.ok_or("+n or -n is missing")?;
    if let Some(points) = change.strip_prefix('+') {
        return Ok(Line::Earn { customer, points: number_of(Some(points), "the points")? });
    }
    let points =
        change.strip_prefix('-').ok_or_else(|| format!("{change}: points are +n or -n"))?;
    Ok(Line::Spend { customer, points: number_of(Some(points), "the points")? })
}

/// The rows that a ticket names: what they hold before it, and what it leaves in them.
struct Touched {
    before: BTreeMap<(Kind, String), Option<u64>>,
    after: BTreeMap<(Kind, String), u64>,
}

impl Touched {
    /// Adds to a row, which is made when it is not there.
    fn add(&mut self, kind: Kind, name: &str, more: u64) -> Result<(), Refusal> {
        let held = self.after.entry((kind, name.to_owned())).or_insert(0);
        let sum = held.checked_add(more).filter(|sum| *sum <= MOST_NUMBER);
        *held = sum.ok_or_else(|| Refusal::TooLarge(name.to_owned()))?;
        Ok(())
    }

    /// Takes from a row. Gives what it holds when that is not enough, and `None` when there is no such row.
    fn take(&mut self, kind: Kind, name: &str, less: u64) -> Result<(), Option<u64>> {
        let held = self.after.get_mut(&(kind, name.to_owned())).ok_or(None)?;
        *held = held.checked_sub(less).ok_or(Some(*held))?;
        Ok(())
    }
}

/// What a ticket sells, and what it is paid with, in cents.
#[derive(Default)]
struct Sums {
    sold: u128,
    returned: u128,
    paid: u128,
    given_back: u128,
}

impl Till {
    /// Opens the ledger of a shop. The first time makes it, with day 1 open.
    pub fn open_or_make(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: Things::open_or_make(folder, KEPT)? })
    }

    /// The ledger of a shop that has one: a name with a wrong letter would open an empty shop, and nothing would be wrong in it.
    pub fn open(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: Things::open(folder, KEPT)? })
    }

    /// The day that is open: day 1 until the first closing.
    pub fn day(&self) -> Result<Day, Refusal> {
        let Some(row) = self.things.get(&key(Kind::Day, ""))? else {
            return Ok(Day { number: 1, ..Day::default() });
        };
        let text = String::from_utf8_lossy(row.text.get(1..).unwrap_or_default()).into_owned();
        day_of(&text)
            .ok_or_else(|| Refusal::Failed(format!("the row of the day cannot be read: {text}")))
    }

    /// What a row holds: the units of an article, the cents of a card, the points of a customer.
    pub fn held(&self, kind: Kind, name: &str) -> Result<Option<u64>, Refusal> {
        Ok(self.things.get(&key(kind, name))?.map(|row| row.number))
    }

    /// Takes a ticket: one step, on the disk before this returns. Refused, it changes nothing.
    pub fn take(&mut self, ticket: &Ticket) -> Result<Taken, Refusal> {
        let mut touched = self.touched_by(ticket)?;
        if let Some(row) = self.things.get(&key(Kind::Ticket, &ticket.number))? {
            // A ledger of before has the number alone: such a ticket passes for the same one, as it did.
            let is_of_before = row.text == row_of_ticket_before(&ticket.number);
            let is_the_same = is_of_before || row.text.ends_with(&ticket.print());
            let why = if is_the_same { Refusal::Known } else { Refusal::OtherLines };
            return Err(why(ticket.number.clone()));
        }
        let mut sums = Sums::default();
        for line in &ticket.lines {
            play(line, &mut touched, &mut sums)?;
        }
        // What is sold, less what comes back, is what is paid, less what is given back: to the cent.
        let owed_cents = sums.sold.cast_signed() - sums.returned.cast_signed();
        let paid_cents = sums.paid.cast_signed() - sums.given_back.cast_signed();
        if owed_cents != paid_cents {
            return Err(Refusal::DoesNotBalance { owed_cents, paid_cents });
        }
        let mut day = self.day()?;
        let too_large = || Refusal::TooLarge("the total of the day".to_owned());
        let (sold_cents, returned_cents) = (cents_of(sums.sold)?, cents_of(sums.returned)?);
        day.tickets += 1;
        day.sold_cents = day.sold_cents.checked_add(sold_cents).ok_or_else(too_large)?;
        day.returned_cents =
            day.returned_cents.checked_add(returned_cents).ok_or_else(too_large)?;
        touched.after.insert((Kind::Ticket, ticket.number.clone()), day.number);
        let step = self.things.change(&taken_from(&touched), put_by(&touched, day, ticket))?;
        Ok(Taken { step, sold_cents, returned_cents })
    }

    /// Reads, in one call, every row that the ticket names.
    fn touched_by(&self, ticket: &Ticket) -> Result<Touched, Refusal> {
        let mut names = vec![(Kind::Ticket, ticket.number.clone()), (Kind::Day, String::new())];
        for line in &ticket.lines {
            match line {
                Line::Receive { article, .. }
                | Line::Sell { article, .. }
                | Line::Return { article, .. } => {
                    names.push((Kind::Stock, article.clone()));
                }
                Line::Load { code, .. } | Line::Card { code, .. } => {
                    names.push((Kind::Card, code.clone()));
                }
                Line::Earn { customer, .. } | Line::Spend { customer, .. } => {
                    names.push((Kind::Points, customer.clone()));
                }
                Line::Cash { .. } | Line::Change { .. } => {}
            }
        }
        names.sort();
        names.dedup();
        let keys: Vec<Key> = names.iter().map(|(kind, name)| key(*kind, name)).collect();
        let rows = self.things.get_all(&keys)?;
        let numbers = rows.iter().map(|row| row.as_ref().map(|row| row.number));
        let before: BTreeMap<_, _> = names.into_iter().zip(numbers).collect();
        let there = before.iter().filter_map(|(name, number)| Some((name.clone(), (*number)?)));
        Ok(Touched { after: there.collect(), before })
    }

    /// The text that the evening signs: the totals of the day, how much of each kind the ledger holds, and a fingerprint of every
    /// row. The row of the day is not in it: the same ledger gives the same fingerprint before and after `next_day`.
    pub fn closing(&self) -> Result<String, Refusal> {
        let day = self.day()?;
        let (mut all, mut counts, mut sums) = (Vec::new(), [0_u64; 4], [0_u128; 4]);
        self.things.now()?.each(|key, row| {
            let slot = match row.text.first() {
                Some(b'S') => 0,
                Some(b'C') => 1,
                Some(b'P') => 2,
                Some(b'T') => 3,
                _ => return,
            };
            counts[slot] += 1;
            sums[slot] += u128::from(row.number);
            all.extend_from_slice(&key.txid);
            all.extend_from_slice(&row.number.to_be_bytes());
            all.extend_from_slice(&row.text);
            all.push(b'\n');
        })?;
        Ok(format!(
            "day {}\ntickets {}\nsold {}\nreturned {}\narticles {} units {}\ncards {} owed {}\ncustomers {} points {}\ntickets-known {}\nrows {}\n",
            day.number,
            day.tickets,
            day.sold_cents,
            day.returned_cents,
            counts[0],
            sums[0],
            counts[1],
            sums[1],
            counts[2],
            sums[2],
            counts[3],
            hex::encode(&Sha256::digest(&all)),
        ))
    }

    /// Opens the next day, once the closing of this one is signed and kept. Gives its number.
    pub fn next_day(&mut self) -> Result<u64, Refusal> {
        let next = Day { number: self.day()?.number + 1, ..Day::default() };
        let day_key = key(Kind::Day, "");
        let taken = if self.things.get(&day_key)?.is_some() { vec![day_key] } else { Vec::new() };
        self.things.change(&taken, vec![(day_key, row_of_day(next))])?;
        Ok(next.number)
    }
}

/// The value of a line of a closing: `value_of(text, "rows")`.
pub fn value_of<'text>(closing: &'text str, name: &str) -> Option<&'text str> {
    closing.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
}

fn play(line: &Line, touched: &mut Touched, sums: &mut Sums) -> Result<(), Refusal> {
    match line {
        Line::Receive { article, units } => touched.add(Kind::Stock, article, *units)?,
        Line::Sell { article, units, unit_cents } => {
            touched.take(Kind::Stock, article, *units).map_err(|held| match held {
                None => Refusal::UnknownArticle(article.clone()),
                Some(held) => {
                    Refusal::NotEnoughStock { article: article.clone(), held, asked: *units }
                }
            })?;
            sums.sold += u128::from(*units) * u128::from(*unit_cents);
        }
        Line::Return { article, units, unit_cents } => {
            if !touched.after.contains_key(&(Kind::Stock, article.clone())) {
                return Err(Refusal::UnknownArticle(article.clone()));
            }
            touched.add(Kind::Stock, article, *units)?;
            sums.returned += u128::from(*units) * u128::from(*unit_cents);
        }
        Line::Load { code, cents } => {
            touched.add(Kind::Card, code, *cents)?;
            sums.sold += u128::from(*cents);
        }
        Line::Card { code, cents } => {
            let refusal = |held: Option<u64>| {
                held.map_or(Refusal::NoSuchCard, |held| Refusal::OnlyOnCard { held, asked: *cents })
            };
            touched.take(Kind::Card, code, *cents).map_err(refusal)?;
            sums.paid += u128::from(*cents);
        }
        Line::Cash { cents } => sums.paid += u128::from(*cents),
        Line::Change { cents } => sums.given_back += u128::from(*cents),
        Line::Earn { customer, points } => touched.add(Kind::Points, customer, *points)?,
        Line::Spend { customer, points } => {
            let refusal = |held: Option<u64>| Refusal::OnlyPoints {
                customer: customer.clone(),
                held: held.unwrap_or(0),
                asked: *points,
            };
            touched.take(Kind::Points, customer, *points).map_err(refusal)?;
            sums.paid += u128::from(*points);
        }
    }
    Ok(())
}

fn cents_of(cents: u128) -> Result<u64, Refusal> {
    let cents = u64::try_from(cents).ok().filter(|cents| *cents <= MOST_NUMBER);
    cents.ok_or_else(|| Refusal::TooLarge("the total of the ticket".to_owned()))
}

/// Every row that was there goes out, and comes back with what the ticket leaves in it.
fn taken_from(touched: &Touched) -> Vec<Key> {
    let there = touched.before.iter().filter(|(_, number)| number.is_some());
    there.map(|((kind, name), _)| key(*kind, name)).collect()
}

fn put_by(touched: &Touched, day: Day, ticket: &Ticket) -> Vec<(Key, Thing)> {
    let mut put = vec![(key(Kind::Day, ""), row_of_day(day))];
    for ((kind, name), number) in &touched.after {
        match kind {
            Kind::Day => {}
            // An empty card is not kept. The folder has the hash of a code, and never the code.
            Kind::Card if *number == 0 => {}
            Kind::Card => put.push((key(*kind, name), row(*kind, *number, ""))),
            Kind::Ticket => {
                let mut of_ticket = row(*kind, *number, name);
                of_ticket.text.extend_from_slice(&ticket.print());
                put.push((key(*kind, name), of_ticket));
            }
            // An article and a customer stay at zero: they are known.
            Kind::Stock | Kind::Points => {
                put.push((key(*kind, name), row(*kind, *number, name)));
            }
        }
    }
    put
}

fn key(kind: Kind, name: &str) -> Key {
    key_of(&[&[kind.letter(), b'|'], name.as_bytes()].concat())
}

fn row_of_ticket_before(number: &str) -> Vec<u8> {
    row(Kind::Ticket, 0, number).text
}

fn row(kind: Kind, number: u64, name: &str) -> Thing {
    Thing { number, text: [&[kind.letter()], name.as_bytes()].concat() }
}

/// What `row_of_day` wrote: four numbers.
fn day_of(text: &str) -> Option<Day> {
    let mut numbers = text.split(' ').map(str::parse::<u64>);
    let mut next = || numbers.next().and_then(Result::ok);
    Some(Day { number: next()?, tickets: next()?, sold_cents: next()?, returned_cents: next()? })
}

fn row_of_day(day: Day) -> Thing {
    let text = format!("{} {} {} {}", day.number, day.tickets, day.sold_cents, day.returned_cents);
    row(Kind::Day, 0, &text)
}

impl From<NotDone> for Refusal {
    fn from(error: NotDone) -> Self {
        Self::Failed(error.to_string())
    }
}

impl Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(number, reason) => write!(formatter, "line {number}: {reason}"),
            Self::Known(ticket) => {
                write!(formatter, "ticket {ticket} came before: nothing was done again")
            }
            Self::OtherLines(ticket) => {
                write!(formatter, "ticket {ticket} came before with other lines: nothing was done")
            }
            Self::UnknownArticle(article) => {
                write!(formatter, "{article}: no such article was ever received")
            }
            Self::NotEnoughStock { article, held, asked } => {
                write!(formatter, "{article}: {held} in stock, and {asked} asked")
            }
            Self::NoSuchCard => formatter.write_str("no such card, or it is empty"),
            Self::OnlyOnCard { held, asked } => {
                write!(formatter, "the card holds {}, and {asked} asked", counted(*held, "cent"))
            }
            Self::OnlyPoints { customer, held, asked } => {
                write!(formatter, "{customer} has {}, and {asked} asked", counted(*held, "point"))
            }
            Self::DoesNotBalance { owed_cents, paid_cents } => {
                write!(
                    formatter,
                    "the ticket does not balance: {} owed, {paid_cents} paid",
                    counted(*owed_cents, "cent")
                )
            }
            Self::TooLarge(what) => write!(formatter, "{what}: more than the ledger holds"),
            Self::Failed(reason) => write!(formatter, "nothing is sure, try again: {reason}"),
        }
    }
}

impl std::error::Error for Refusal {}
