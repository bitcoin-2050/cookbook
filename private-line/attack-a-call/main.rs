//! Attacks a call between two programs of yours: listens to it, changes a bit of it, says it again, or stands in the middle.
//!
//! `attack-a-call <listen|change|replay|between> <address to listen on> <address of the program attacked>`, then give the first address to
//! the program that calls.

use std::process::ExitCode;

mod attacker;
#[path = "../../p2p/shared/listen.rs"]
mod listen;
#[path = "../../p2p/shared/nodes.rs"]
mod nodes;
#[path = "../shared/on_the_way.rs"]
mod on_the_way;
#[path = "../../p2p/record-messages/relay.rs"]
mod relay;

use attacker::{Attack, attack_next};
use listen::listen;
use nodes::{check_the_address, end_with, node_at, print, words_of_the_command};

fn main() -> ExitCode {
    let arguments = words_of_the_command();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let ([kind, own_address, target], option) = (match arguments.as_slice() {
        [first @ .., option] if first.len() == 3 => (first, Some(*option)),
        all => (all, None),
    }) else {
        return end_with(
            "usage: attack-a-call <listen|change|replay|between> <address to listen on> <address attacked>",
        );
    };
    match run(kind, own_address, target, option) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

/// Attacks one call after the other, for ever.
fn run(kind: &str, own_address: &str, target: &str, option: Option<&str>) -> Result<(), String> {
    let kind = Attack::called(kind)?;
    check_the_address(target)?;
    let listener = listen(own_address, option)?;
    print(format_args!("give {own_address} to the program that calls"));
    loop {
        // At each call: what is attacked may start after this program.
        match node_at(target).map_err(Into::into).and_then(|at| attack_next(&listener, at, kind)) {
            Ok(loot) => loot.shown().for_each(print),
            Err(error) => print(format_args!("this attack has failed: {error}")),
        }
    }
}

#[cfg(test)]
mod tests;
