//! The orders of a shop, and what the blocks pay to them. No wallet and no key: only addresses.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::fmt::Display;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use bitcoin2050_p2p::network::Network;
use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};
use bitcoin2050_primitives::{Block, SerializedAmount, Sha256, hex};

use crate::whole_file::write_whole;

/// A payment counts once its block is this deep, itself included: the last blocks of a chain may still lose to others. For a
/// coffee, 1 is enough; for a car, take 6.
pub const CONFIRMATIONS: u32 = 3;

/// Some editors of Windows write it at the start of a text. It would be the first letter of a name.
const BYTE_ORDER_MARK: char = '\u{feff}';

const NOTHING_READ: &str = "no block was read yet: is shop-watch watch running?";
/// What to do when `payments` is lost or damaged. No order is said to be paid, or not, meanwhile.
const PUT_BACK: &str = "put your last copy of it back. No copy? Write one line in it, read-up-to 870000 with the height of a block before your first order. The blocks since then are read again";

const NO_END: &str = "this line has no end. If you wrote it, press Enter after it. If not";

/// All the bitcoins that there will ever be, in satoshis.
const MOST_SATS: i64 = 21_000_000 * 100_000_000;

/// The folder of a shop. You write `orders` in it, a line for each: `order-17 bc1q… 1.25`, its name, an address that no other has, and its
/// price. This writes `payments`.
pub struct Shop {
    pub folder: PathBuf,
    pub network: Network,
}

struct Order {
    name: String,
    /// What an output holds when it pays the address of this order.
    script: Vec<u8>,
    price: SerializedAmount,
}

/// A line of `payments`: an output that pays an order.
struct Payment {
    order: String,
    amount: SerializedAmount,
    height: u32,
    /// The transaction, and the place of the output in it.
    origin: String,
}

/// Alone in `orders`, when every order is served. An empty file does not say it: an export that failed leaves the same.
const NO_ORDER: &str = "no order";
/// At the start of `payments`.
const HEIGHT: &str = "read-up-to ";
/// Between the height and the sum, in the first line of `payments`: `read-up-to 118 sha256 5d1c…`.
const SUM_MARK: &str = " sha256 ";

/// The file `payments`. The height of the last block read is in it too: both change together.
#[derive(Default)]
struct Ledger {
    height: u32,
    payments: Vec<Payment>,
}

impl Shop {
    /// Reads a block, and gives a line for each order whose state changes with it.
    ///
    /// The same block may come twice, after a stop, or another one of the same height: what we knew from this height on goes away first.
    pub fn read_block(&self, height: u32, block: &Block) -> Result<Vec<String>, Box<dyn Error>> {
        // Read each time: orders are added while we run.
        let (text, mut ledger) = (self.text_of_the_orders()?, self.ledger()?);
        let orders = self.orders_in(&text)?;
        if orders.is_empty() && text.trim() != NO_ORDER {
            // The export of your site failed, or is being written: read now, this block would never be read again for the orders that come back.
            let error = format!(
                "this file is empty, and block {height} waits for an order. All are served? Write `{NO_ORDER}` in it"
            );
            return Err(named(&self.orders_path(), &error).into());
        }
        if ledger.height > 0 && ledger.height + 1 < height {
            // Somebody put an old copy back while we were at work: what was paid in between would never be seen.
            let error = format!("it stops at block {}: start shop-watch again", ledger.height);
            return Err(named(&self.ledger_path(), &error).into());
        }
        let before = lines_for(&orders, &ledger);
        ledger.forget_above(height - 1);
        ledger.payments.extend(payments_in(block, height, &orders));
        ledger.height = height;
        write_whole(&self.ledger_path(), ledger.to_text().as_bytes())?;
        let after = lines_for(&orders, &ledger);
        Ok(after.into_iter().filter(|line| !before.contains(line)).collect())
    }

    /// Another branch won: the payments above this height are no longer in the chain.
    pub fn forget_above(&self, height: u32) -> Result<Vec<String>, Box<dyn Error>> {
        let (orders, mut ledger) = (self.orders()?, self.ledger()?);
        let before = lines_for(&orders, &ledger);
        ledger.forget_above(height);
        write_whole(&self.ledger_path(), ledger.to_text().as_bytes())?;
        let after = lines_for(&orders, &ledger);
        Ok(after.into_iter().filter(|line| !before.contains(line)).collect())
    }

    /// Up to where the blocks were read, 0 in a new shop. That one has its file from here on: without it, it was lost.
    pub fn read_up_to(&self) -> Result<u32, Box<dyn Error>> {
        let ledger = self.ledger()?;
        if ledger.height == 0 {
            write_whole(&self.ledger_path(), ledger.to_text().as_bytes())?;
        }
        Ok(ledger.height)
    }

    /// The shop opens when the chain has this height. Should it close before the next block, it knows from where to go on.
    pub fn begin_at(&self, height: u32) -> Result<(), Box<dyn Error>> {
        let mut ledger = self.ledger()?;
        if ledger.height == 0 {
            ledger.height = height;
            write_whole(&self.ledger_path(), ledger.to_text().as_bytes())?;
        }
        Ok(())
    }

    /// Where each order is.
    pub fn states(&self) -> Result<Vec<String>, Box<dyn Error>> {
        Ok(lines_for(&self.orders()?, &self.ledger()?))
    }

    /// Where each order is, then which block was read last. The file is read once: a block that came between two readings would date the orders of before.
    pub fn report(&self) -> Result<Vec<String>, Box<dyn Error>> {
        let (orders, ledger) = (self.orders()?, self.ledger()?);
        let mut lines = lines_for(&orders, &ledger);
        lines.push(self.age_of(&ledger)?);
        Ok(lines)
    }

    /// Which block was read last, and when: a program that stopped a week ago shows the orders of a week ago.
    pub fn last_read(&self) -> Result<String, Box<dyn Error>> {
        self.age_of(&self.ledger()?)
    }

    fn age_of(&self, ledger: &Ledger) -> Result<String, Box<dyn Error>> {
        let path = self.ledger_path();
        if ledger.height == 0 {
            return Ok(NOTHING_READ.to_owned());
        }
        let written = fs::metadata(&path).and_then(|metadata| metadata.modified());
        let written = written.map_err(|error| named(&path, &error))?;
        let age = SystemTime::now().duration_since(written).unwrap_or_default();
        Ok(format!("block {} was read last, {} ago", ledger.height, in_words(age)))
    }

    fn orders(&self) -> Result<Vec<Order>, String> {
        self.orders_in(&self.text_of_the_orders()?)
    }

    fn text_of_the_orders(&self) -> Result<String, String> {
        let path = self.orders_path();
        let text = fs::read_to_string(&path).map_err(|error| named(&path, &error))?;
        Ok(text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&text).to_owned())
    }

    fn orders_in(&self, text: &str) -> Result<Vec<Order>, String> {
        let path = self.orders_path();
        let mut orders: Vec<Order> = Vec::new();
        if text.trim() == NO_ORDER {
            return Ok(orders);
        }
        for (number, line) in (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty()) {
            let in_line = |error: &dyn Display| named(&path, &format!("line {number}: {error}"));
            let order = self.read_order(line).map_err(|error| in_line(&error))?;
            let twin = |known: &&Order| known.script == order.script || known.name == order.name;
            if let Some(twin) = orders.iter().find(twin) {
                let error = format!("{} has this name or this address already", twin.name);
                return Err(in_line(&error));
            }
            orders.push(order);
        }
        Ok(orders)
    }

    fn read_order(&self, line: &str) -> Result<Order, Box<dyn Error>> {
        let [name, address, price] = line.split_whitespace().collect::<Vec<_>>()[..] else {
            return Err("an order is a name, an address and a price".into());
        };
        let prefixes = match self.network {
            Network::Mainnet => AddressPrefixes::MAINNET,
            Network::Regtest => AddressPrefixes::REGTEST,
            Network::Testnet3 | Network::Testnet4 | Network::Signet => AddressPrefixes::TEST_CHAINS,
            Network::Own(_) => {
                return Err("the addresses of a network of your own are not known here".into());
            }
        };
        let destination = decode_destination(address, &prefixes);
        if destination.is_err() && AddressPrefixes::of_address(address).is_some() {
            return Err(format!("{address} is an address of another network").into());
        }
        let script = destination?.script_pubkey();
        let price = SerializedAmount::parse_payment(price)?;
        Ok(Order { name: name.to_owned(), script, price })
    }

    /// Empty in a new shop. One that has headers had this file too.
    fn ledger(&self) -> Result<Ledger, String> {
        let path = self.ledger_path();
        let refused = |reason: &str| Err(named(&path, &format!("{reason}: {PUT_BACK}")));
        match fs::read_to_string(&path) {
            Ok(text) => {
                let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&text);
                let reason = if is_a_line_by_hand(text) { NO_END } else { "this file is damaged" };
                Ledger::of_text(text).map_or_else(|| refused(reason), Ok)
            }
            Err(error) if error.kind() == ErrorKind::InvalidData => refused("this file is damaged"),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let is_lost = self.headers_path().exists();
                if is_lost { refused("this file is missing") } else { Ok(Ledger::default()) }
            }
            Err(error) => Err(named(&path, &error)),
        }
    }

    /// The headers of the blocks that were read.
    pub fn headers_path(&self) -> PathBuf {
        self.folder.join("headers.dat")
    }

    fn orders_path(&self) -> PathBuf {
        self.folder.join("orders")
    }

    fn ledger_path(&self) -> PathBuf {
        self.folder.join("payments")
    }
}

/// `3 minutes`, `7 days`.
fn in_words(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    let (count, unit) = match minutes {
        0..120 => (minutes, "minute"),
        120..2_880 => (minutes / 60, "hour"),
        _ => (minutes / 1_440, "day"),
    };
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

/// What this block pays to the orders.
fn payments_in(block: &Block, height: u32, orders: &[Order]) -> Vec<Payment> {
    let by_script: HashMap<&[u8], &Order> =
        orders.iter().map(|order| (order.script.as_slice(), order)).collect();
    let mut payments = Vec::new();
    for transaction in &block.transactions {
        for (place, output) in transaction.outputs.iter().enumerate() {
            let is_possible = (1..=MOST_SATS).contains(&output.value.0);
            let order = by_script.get(&output.script_pubkey[..]).filter(|_| is_possible);
            if let Some(order) = order {
                payments.push(Payment {
                    order: order.name.clone(),
                    amount: output.value,
                    height,
                    origin: format!("{}:{place}", transaction.txid()),
                });
            }
        }
    }
    payments
}

fn lines_for(orders: &[Order], ledger: &Ledger) -> Vec<String> {
    orders.iter().map(|order| ledger.line_of(order)).collect()
}

impl Ledger {
    fn forget_above(&mut self, height: u32) {
        self.payments.retain(|payment| payment.height <= height);
        self.height = self.height.min(height);
    }

    fn line_of(&self, order: &Order) -> String {
        let is_deep = |payment: &&Payment| payment.height + CONFIRMATIONS <= self.height + 1;
        let ours = || self.payments.iter().filter(|payment| payment.order == order.name);
        let sum = |payments: &mut dyn Iterator<Item = &Payment>| {
            let amounts = payments.map(|payment| payment.amount.0);
            SerializedAmount(amounts.fold(0, i64::saturating_add))
        };
        let (came, sure) = (sum(&mut ours()), sum(&mut ours().filter(is_deep)));
        let name = &order.name;
        if sure.0 > order.price.0 {
            let excess = SerializedAmount(sure.0 - order.price.0);
            format!("{name}: paid, {sure}, {excess} too much")
        } else if sure == order.price {
            format!("{name}: paid, {sure}")
        } else if came.0 >= order.price.0 {
            let newest = ours().map(|payment| payment.height).max().unwrap_or(self.height);
            let deep_enough_at = newest + CONFIRMATIONS - 1;
            format!("{name}: {came} came, sure at block {deep_enough_at}")
        } else {
            format!("{name}: {came} came, {} to come", SerializedAmount(order.price.0 - came.0))
        }
    }

    fn to_text(&self) -> String {
        let payments = self.payments.iter().map(|payment| {
            let Payment { order, amount, height, origin } = payment;
            format!("{order} {} {height} {origin}\n", amount.to_decimal())
        });
        let (first, payments) = (format!("{HEIGHT}{}", self.height), payments.collect::<String>());
        format!("{first}{SUM_MARK}{}\n{payments}", sum_of(&first, &payments))
    }

    /// `None` when the disk has changed it: one letter of it may be money. A file of before has no sum, nor has the line that somebody writes to have the
    /// blocks read again.
    fn of_text(text: &str) -> Option<Self> {
        let (first, payments) = text.split_once('\n')?;
        let first = first.trim_end();
        let first = match first.split_once(SUM_MARK) {
            Some((first, sum)) if sum == sum_of(first, payments) => first,
            Some(_) => return None,
            None => first,
        };
        let height = first.strip_prefix(HEIGHT)?.parse().ok()?;
        let payments =
            payments.lines().map(|line| match line.split(' ').collect::<Vec<_>>().as_slice() {
                [order, amount, height, origin] => Some(Payment {
                    order: (*order).to_owned(),
                    amount: amount.parse().ok()?,
                    height: height.parse().ok()?,
                    origin: (*origin).to_owned(),
                }),
                _ => None,
            });
        Some(Self { height, payments: payments.collect::<Option<_>>()? })
    }
}

/// Somebody wrote it, and it lacks its end alone. It is not taken as it is: a file that was cut there has lost its payments.
fn is_a_line_by_hand(text: &str) -> bool {
    let height = text.strip_prefix(HEIGHT);
    height.is_some_and(|height| height.trim().parse::<u32>().is_ok()) && !text.contains('\n')
}

fn sum_of(first: &str, payments: &str) -> String {
    hex::encode(&Sha256::digest(format!("{first}\n{payments}").as_bytes()))
}

fn named(path: &Path, error: &dyn Display) -> String {
    format!("{}: {error}", path.display())
}
