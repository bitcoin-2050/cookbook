//! Two houses, three months, and everybody who would like the bill to say something else.

use std::path::Path;

use crate::bill::{Bill, Month, Tariff, check};
use crate::keys::read_public_key;
use crate::meter::Meter;
use crate::stage::Stage;
use crate::told;

pub const FIRST_INDEX: u64 = 18_402_377;
pub const PRICES: Tariff = Tariff { day: 2_516, night: 1_840, night_from: 22, night_to: 6 };

/// The quarters of a house: little at night, more in the morning and in the evening.
pub fn quarters(days: usize) -> Vec<u32> {
    let quarter = |place: usize| {
        let people = match place % 96 / 4 {
            0..6 => 0,
            6..9 => 140,
            9..18 => 35,
            18..23 => 190,
            _ => 10,
        };
        28 + people + u32::try_from(place * 7 % 19).unwrap_or(0)
    };
    (0..days * 96).map(quarter).collect()
}

/// A meter on a wall, and its key as anybody reads it there.
pub struct House {
    pub meter: Meter,
    pub key: Vec<u8>,
    name: String,
}

impl House {
    pub fn new(folder: &Path, name: &str) -> Result<Self, String> {
        let meter = Meter::make(folder).map_err(|error| error.to_string())?;
        let key = read_public_key(&meter.public_key_file())?.to_vec();
        Ok(Self { meter, key, name: name.to_owned() })
    }

    /// The bill of a month, with the price that the contract makes.
    pub fn bill(&self, month: &str, days: usize, from_wh: u64) -> Result<Bill, String> {
        let month = Month::new(&self.name, month, from_wh, quarters(days))?;
        let (bill, _) = self.meter.close(&month).map_err(|error| error.to_string())?;
        Ok(Bill { price: PRICES.price_of(&month), ..bill })
    }
}

pub fn play() -> Result<Vec<String>, String> {
    let stage = Stage::new("bill-to-check")?;
    let house = House::new(&stage.at("ours"), "M-20441")?;
    let neighbour = House::new(&stage.at("theirs"), "M-20442")?;
    let february = house.bill("2027-02", 28, FIRST_INDEX)?;
    let march = house.bill("2027-03", 31, february.month.to_wh)?;

    let mut said = Vec::new();
    let mut show = |what: &str, bill: &Bill, before: Option<&Bill>| {
        let answer = check(bill, &house.key, &PRICES, before);
        said.push(format!("{what}\n    {}", answer.map_or_else(|why| why, |()| told(bill))));
    };
    show("the bill of March, after that of February:", &march, Some(&february));

    let mut more = march.clone();
    more.month.to_wh += 200_000;
    show("the company adds 200 kWh to the index:", &more, None);
    let mut by_day = march.clone();
    by_day.month.quarters.swap(8, 80);
    show("it moves a quarter of the night to the day:", &by_day, None);
    let dearer = Bill { price: crate::bill::Euros(march.price.0 + 431), ..march.clone() };
    show("it forgets the night price:", &dearer, None);
    let theirs = neighbour.bill("2027-03", 31, 9_000_000)?;
    show("it sends the bill of the neighbour:", &theirs, None);
    show("it sends March again in April:", &march, Some(&march));

    let mut less = march.clone();
    less.month.quarters[80] -= 100;
    less.month.to_wh -= 100;
    show("the customer takes 100 Wh out of an evening:", &less, None);
    Ok(said)
}
