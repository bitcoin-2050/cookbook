//! Two programs of a shop: the server of the warehouse, and the till that asks it what is left.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::path::Path;

use bitcoin2050_private_line::{CallError, Caller, KnownPeer, Person};

use crate::on_screen::on_screen;

/// Both ends give this name: a call to the warehouse is worth nothing in another program that has the same keys.
pub const PURPOSE: &str = "stock of the shop v1";

/// The till: asks how many are left.
pub fn ask(
    address: &str,
    caller: &Caller,
    warehouse: &Person,
    item: &str,
) -> Result<String, CallError> {
    let mut warehouse = caller.call(address, warehouse)?;
    warehouse.say("how-many", item.as_bytes())?;
    let left = warehouse.hear("left")?;
    warehouse.hang_up()?;
    Ok(on_screen(left))
}

/// The warehouse: answers somebody who was let in, until they hang up.
pub fn answer(mut till: KnownPeer, stock: &Path) -> Result<String, CallError> {
    let item = till.hear("how-many")?;
    let mut asked = format!("{} asked for {}", till.person().name, on_screen(&item));
    match left_of(&item, stock) {
        Ok(left) => till.say("left", left.as_bytes())?,
        Err(reason) => {
            // Whoever is in the list may know why.
            till.decline(&reason.to_string())?;
            asked = format!("{asked}: {reason}");
        }
    }
    till.hang_up()?;
    Ok(asked)
}

/// The file has a line for each item: `blue mug: 12`.
fn left_of(item: &[u8], stock: &Path) -> Result<String, Box<dyn Error>> {
    let lines = fs::read_to_string(stock)?;
    let mut items = lines.lines().filter_map(|line| line.split_once(": "));
    let (_, left) =
        items.find(|(name, _)| name.as_bytes() == item).ok_or("there is no such thing here")?;
    Ok(left.to_owned())
}
