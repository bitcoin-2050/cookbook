//! The bill of a month of electricity. The meter signs what it counted, the office adds a price, and the customer checks both alone, with
//! the key that is printed on their meter and the prices of their contract.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::verify;

use crate::clock::seconds_of;

/// Ties a signature of a meter to its months: nothing else that it signs is taken for one. Write the name of your network.
pub const CONTEXT: &[u8] = b"month of a meter of my-network v1";
const FIRST_LINE: &str = "electricity of a month v1";
const QUARTERS_IN_AN_HOUR: usize = 4;
const HOURS_IN_A_DAY: usize = 24;
const WH_IN_A_KWH: u64 = 1_000;
/// A price has four decimals of a euro, and a bill has two.
const TEN_THOUSANDTHS_IN_A_CENT: u64 = 100;
const CENTS_IN_A_EURO: u64 = 100;
/// 63 kilowatts for a quarter of an hour: no house takes more, and no sum of a month overflows.
const MOST_WH_IN_A_QUARTER: u32 = 65_535;
const NOT_THIS_METER: &str =
    "your meter did not say this: a number was changed, or this is the bill of another one";

/// What a meter counted in a month. Its clock ignores the summer time: each day has 96 quarters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Month {
    pub meter: String,
    /// `2027-03`.
    pub name: String,
    /// The index at the beginning and at the end, in watt-hours, as the meter shows them.
    pub from_wh: u64,
    pub to_wh: u64,
    /// The watt-hours of each quarter of an hour.
    pub quarters: Vec<u32>,
}

impl Month {
    /// The quarters of a month, from the index where the last one ended.
    pub fn new(meter: &str, month: &str, from_wh: u64, quarters: Vec<u32>) -> Result<Self, String> {
        let used: u64 = quarters.iter().map(|quarter| u64::from(*quarter)).sum();
        let to_wh = from_wh.checked_add(used).ok_or("this index is too large")?;
        let made =
            Self { meter: meter.to_owned(), name: month.to_owned(), from_wh, to_wh, quarters };
        made.check()?;
        Ok(made)
    }

    /// Whether the numbers hold together, whoever wrote them.
    fn check(&self) -> Result<(), String> {
        let is_plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
        if self.meter.is_empty() || !self.meter.chars().all(is_plain) {
            return Err(format!("{:?}: a meter has letters, digits and -", self.meter));
        }
        let expected = quarters_in(&self.name)?;
        if self.quarters.len() != expected {
            let found = self.quarters.len();
            return Err(format!("{} has {expected} quarters, and here are {found}", self.name));
        }
        if let Some(most) = self.quarters.iter().find(|quarter| **quarter > MOST_WH_IN_A_QUARTER) {
            return Err(format!("{most} Wh in a quarter of an hour: no house takes as much"));
        }
        let used: u64 = self.quarters.iter().map(|quarter| u64::from(*quarter)).sum();
        if self.from_wh.checked_add(used) != Some(self.to_wh) {
            return Err("the quarters do not lead from the first index to the last one".to_owned());
        }
        Ok(())
    }

    fn numbers(&self) -> String {
        let numbers: Vec<String> = self.quarters.iter().map(u32::to_string).collect();
        numbers.join(" ")
    }

    fn head(&self) -> String {
        let Self { meter, name, from_wh, to_wh, .. } = self;
        format!("{FIRST_LINE}\nmeter: {meter}\nmonth: {name}\nfrom: {from_wh}\nto: {to_wh}\n")
    }

    /// What the meter signs. The quarters are there by their SHA-256: somebody who must believe the index alone is shown these lines, and
    /// not at what hour the house wakes up.
    pub fn statement(&self) -> String {
        let quarters = hex::encode(&Sha256::digest(self.numbers().as_bytes()));
        format!("{}quarters: sha256 {quarters}\n", self.head())
    }
}

/// How many quarters of an hour the month `2027-03` has.
fn quarters_in(month: &str) -> Result<usize, String> {
    let is_a_day = |day: usize| seconds_of(&format!("{month}-{day:02}")).is_ok();
    let days = (1..=31).filter(|day| is_a_day(*day)).count();
    if days == 0 {
        return Err(format!("{month:?}: a month is written 2027-03"));
    }
    Ok(days * HOURS_IN_A_DAY * QUARTERS_IN_AN_HOUR)
}

/// An amount in cents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Euros(pub u64);

impl Display for Euros {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(text, "{}.{:02}", self.0 / CENTS_IN_A_EURO, self.0 % CENTS_IN_A_EURO)
    }
}

/// The prices of the contract, for a kilowatt-hour, in ten-thousandths of a euro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tariff {
    pub day: u64,
    pub night: u64,
    /// The hours when the night price begins and ends, 22 and 6 for example.
    pub night_from: usize,
    pub night_to: usize,
}

impl Tariff {
    /// Two lines: `day 0.2516`, then `night 0.1840 from 22 to 6`.
    pub fn read(text: &str) -> Result<Self, String> {
        let refused =
            || "the prices are two lines: `day 0.2516`, `night 0.1840 from 22 to 6`".to_owned();
        let words: Vec<Vec<&str>> = text.lines().map(|line| line.split(' ').collect()).collect();
        let [day, night] = &words[..] else { return Err(refused()) };
        let (["day", day], ["night", night, "from", from, "to", to]) = (&day[..], &night[..])
        else {
            return Err(refused());
        };
        let hour = |word: &str| word.parse().ok().filter(|hour| *hour < HOURS_IN_A_DAY);
        Ok(Self {
            day: price(day).ok_or_else(refused)?,
            night: price(night).ok_or_else(refused)?,
            night_from: hour(from).ok_or_else(refused)?,
            night_to: hour(to).ok_or_else(refused)?,
        })
    }

    fn is_night(&self, hour: usize) -> bool {
        if self.night_from <= self.night_to {
            (self.night_from..self.night_to).contains(&hour)
        } else {
            hour >= self.night_from || hour < self.night_to
        }
    }

    /// The price of a month, rounded once, at the end, to the nearest cent.
    pub fn price_of(&self, month: &Month) -> Euros {
        let mut total = 0;
        for (place, quarter) in month.quarters.iter().enumerate() {
            let hour = place / QUARTERS_IN_AN_HOUR % HOURS_IN_A_DAY;
            let price = if self.is_night(hour) { self.night } else { self.day };
            total += u64::from(*quarter) * price;
        }
        let one_cent = WH_IN_A_KWH * TEN_THOUSANDTHS_IN_A_CENT;
        Euros((total + one_cent / 2) / one_cent)
    }
}

/// `0.2516` is 2516.
fn price(text: &str) -> Option<u64> {
    let (euros, decimals) = text.split_once('.')?;
    let is_number = |digits: &str| digits.bytes().all(|digit| digit.is_ascii_digit());
    if euros.len() != 1 || decimals.len() != 4 || !is_number(euros) || !is_number(decimals) {
        return None;
    }
    format!("{euros}{decimals}").parse().ok()
}

/// What the office sends: the month as the meter signed it, and a price.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bill {
    pub month: Month,
    pub signature: Vec<u8>,
    pub price: Euros,
}

impl Bill {
    pub fn text(&self) -> String {
        let signature = hex::encode(&self.signature);
        let (head, numbers) = (self.month.head(), self.month.numbers());
        format!("{head}quarters: {numbers}\nsignature: {signature}\nprice: {}\n", self.price)
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some(FIRST_LINE) {
            return Err("this is no bill of electricity".to_owned());
        }
        let mut value = |field: &str| {
            let line = lines.next().and_then(|line| line.strip_prefix(field)?.strip_prefix(": "));
            line.ok_or_else(|| format!("the line `{field}` is not in its place"))
        };
        let number = |text: &str| text.parse::<u64>().map_err(|_| format!("{text:?} is no index"));
        let (meter, name) = (value("meter")?.to_owned(), value("month")?.to_owned());
        let (from_wh, to_wh) = (number(value("from")?)?, number(value("to")?)?);
        let quarters: Result<Vec<u32>, _> = value("quarters")?.split(' ').map(str::parse).collect();
        let quarters = quarters.map_err(|_| "a quarter of an hour is no number")?;
        let signature = hex::decode(value("signature")?).map_err(|_| "the signature is damaged")?;
        let price = value("price")?.split_once('.').and_then(|(euros, cents)| {
            let cents = Some(cents).filter(|cents| cents.len() == 2)?;
            Some(Euros(
                euros.parse::<u64>().ok()?.checked_mul(CENTS_IN_A_EURO)?
                    + cents.parse::<u64>().ok()?,
            ))
        });
        let price = price.ok_or("the price is not written 66.79")?;
        let month = Month { meter, name, from_wh, to_wh, quarters };
        Ok(Self { month, signature, price })
    }
}

/// Everything that a customer can check without asking anybody. `before` is the last bill that they paid: a month that is billed twice, or a
/// gap between two, shows only with it.
pub fn check(
    bill: &Bill,
    meter_key: &[u8],
    tariff: &Tariff,
    before: Option<&Bill>,
) -> Result<(), String> {
    let month = &bill.month;
    is_said_by_the_meter(bill, meter_key)?;
    let due = tariff.price_of(month);
    if due != bill.price {
        return Err(format!(
            "the prices of your contract make {due}, and this bill says {}",
            bill.price
        ));
    }
    let Some(before) = before else { return Ok(()) };
    is_said_by_the_meter(before, meter_key).map_err(|why| format!("the bill before: {why}"))?;
    if before.month.to_wh != month.from_wh {
        let (last, first) = (before.month.to_wh, month.from_wh);
        return Err(format!("you paid up to the index {last}, and this bill begins at {first}"));
    }
    Ok(())
}

fn is_said_by_the_meter(bill: &Bill, meter_key: &[u8]) -> Result<(), String> {
    let statement = bill.month.statement();
    verify(statement.as_bytes(), &bill.signature, CONTEXT, meter_key)
        .map_err(|_| NOT_THIS_METER)?;
    bill.month.check()
}
