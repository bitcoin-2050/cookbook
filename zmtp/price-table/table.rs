//! A table of names and prices, and what changed in it since any moment.

#![allow(dead_code, reason = "the office takes a part of it, and a shop another")]

use std::collections::BTreeMap;

pub type Prices = BTreeMap<String, String>;

/// A name and its price. The table has as many lines as you like.
pub const LONGEST_LINE_BYTES: usize = 4_000;

/// Reads lines such as `garden chair,40`, as a spreadsheet writes them: what has a comma in it is between quotes (RFC 4180).
pub fn read_prices(text: &str) -> Result<Prices, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text); // some programs start a file with it
    let mut prices = Prices::new();
    for (number, line) in (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty()) {
        let (name, price) = read_line(line).map_err(|reason| format!("line {number}: {reason}"))?;
        if prices.insert(name.clone(), price).is_some() {
            return Err(format!("line {number}: {name} is there twice"));
        }
    }
    Ok(prices)
}

fn read_line(line: &str) -> Result<(String, String), String> {
    let fields = fields_of(line)?;
    let [name, price] = fields.as_slice() else {
        return Err(match fields.len() {
            1 => "a name, a comma, a price".to_owned(),
            count => format!(
                "{count} fields: put quotes around the one that has a comma, as in lamp,\"12,50\""
            ),
        });
    };
    let (name, price) = (name.trim(), price.trim());
    check_line(name, price)?;
    Ok((name.to_owned(), price.to_owned()))
}

/// A line that no shop can take is refused here, before it stands in front of the others.
fn check_line(name: &str, price: &str) -> Result<(), String> {
    let bytes = name.len() + price.len();
    if name.is_empty() {
        return Err(format!("the name is missing before {price}"));
    }
    if price.is_empty() {
        return Err(format!("the price of {name} is missing"));
    }
    if bytes > LONGEST_LINE_BYTES {
        return Err(format!("{bytes} bytes, and a line has {LONGEST_LINE_BYTES} at most"));
    }
    Ok(())
}

fn fields_of(line: &str) -> Result<Vec<String>, String> {
    let (mut fields, mut field) = (Vec::new(), String::new());
    let mut is_quoted = false;
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            // Two quotes in a row stand for one.
            '"' if is_quoted && letters.next_if_eq(&'"').is_some() => field.push('"'),
            '"' if is_quoted => is_quoted = false,
            '"' if field.trim().is_empty() => is_quoted = true,
            ',' if !is_quoted => fields.push(std::mem::take(&mut field)),
            ';' if !is_quoted => {
                return Err(
                    "a semicolon: a comma goes between the name and the price, and a name with a semicolon in it goes between quotes".to_owned()
                );
            }
            _ => field.push(letter),
        }
    }
    if is_quoted {
        return Err("a quote is not closed".to_owned());
    }
    fields.push(field);
    Ok(fields)
}

pub fn write_prices(prices: &Prices) -> String {
    let lines = prices.iter().map(|(name, price)| format!("{},{}\n", quoted(name), quoted(price)));
    lines.collect()
}

fn quoted(field: &str) -> String {
    if field.contains([',', ';', '"']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// The table of the office. Each line knows in which change it was last touched.
#[derive(Debug, Default)]
pub struct Numbered {
    /// Those that are no longer sold stay, without a price: a shop that was away must hear of it.
    lines: BTreeMap<String, Line>,
    pub changes: u64,
}

#[derive(Debug)]
struct Line {
    price: Option<String>,
    changed_in: u64,
}

impl Numbered {
    /// Takes the table as it is now, and says how many lines are not as they were. A table with a line that no shop can take is refused
    /// whole.
    pub fn take(&mut self, prices: &Prices) -> Result<usize, String> {
        for (name, price) in prices {
            check_line(name, price)?;
        }
        let next = self.changes + 1;
        let mut touched = 0;
        for (name, line) in &mut self.lines {
            if line.price.is_some() && !prices.contains_key(name) {
                *line = Line { price: None, changed_in: next };
                touched += 1;
            }
        }
        for (name, price) in prices {
            let known = self.lines.get(name).and_then(|line| line.price.as_ref());
            if known != Some(price) {
                let line = Line { price: Some(price.clone()), changed_in: next };
                self.lines.insert(name.clone(), line);
                touched += 1;
            }
        }
        if touched > 0 {
            self.changes = next;
        }
        Ok(touched)
    }

    /// The lines that somebody who has the first `changes` lacks. No price: it is no longer sold.
    pub fn since(&self, changes: u64) -> Vec<(String, Option<String>)> {
        let lines = self.lines.iter().filter(|(_, line)| line.changed_in > changes);
        lines.map(|(name, line)| (name.clone(), line.price.clone())).collect()
    }
}
