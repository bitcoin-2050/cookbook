//! A cache that keeps its values compressed, so that the same memory holds several times more of them.
//!
//! `keep-in-memory [<megabytes>]` fills one with pages of JSON, and says what they take.

use std::process::ExitCode;
use std::time::Instant;

mod cache;
#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/recent.rs"]
mod recent;

use cache::Cache;
use command::{Outcome, run, say, tell};

const PAGES: u64 = 20_000;

const USAGE: &str = "usage: keep-in-memory [<megabytes>]";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [] => fill(64),
        [megabytes] => {
            let megabytes = megabytes.to_string_lossy();
            fill(
                megabytes
                    .parse()
                    .map_err(|_| format!("{megabytes}: give a number of megabytes"))?,
            )
        }
        _ => Err(USAGE.into()),
    })
}

fn fill(megabytes: usize) -> Outcome {
    let room_bytes = megabytes.checked_mul(1_000_000).ok_or("no computer has that much memory")?;
    let mut cache = Cache::with_room_for(room_bytes)?;
    let mut plain_bytes = 0;
    for number in 0..PAGES {
        let page = page_of_orders(number);
        plain_bytes += page.len();
        cache.put(&format!("orders/{number}"), page.as_bytes());
    }
    say(format!("{PAGES} pages of JSON, {} MB", plain_bytes / 1_000_000));
    say(format!("{} of them are kept in {} MB", cache.len(), cache.used_bytes() / 1_000_000));

    let last = format!("orders/{}", PAGES - 1);
    let start = Instant::now();
    let page = cache.get(&last)?.ok_or("this cache is too small for one page")?;
    tell(format!("a page of {} bytes came back in {:?}", page.len(), start.elapsed()));

    // One of its orders has just changed in the database: nobody must see the old page.
    cache.remove(&last);
    Ok(())
}

/// Stands for what your program would compute, or ask a database for.
fn page_of_orders(number: u64) -> String {
    let orders: Vec<String> = (number * 100..number * 100 + 100)
        .map(|order| {
            let cents = order.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 48;
            format!(r#"{{"order":{order},"status":"paid","currency":"EUR","cents":{cents}}}"#)
        })
        .collect();
    format!("[{}]", orders.join(","))
}

#[cfg(test)]
mod tests;
