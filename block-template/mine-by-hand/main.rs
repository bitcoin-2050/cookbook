//! What a miner does, at the keyboard: look at a block, try numbers, mine it, cheat, and see why nodes refuse.
//!
//! `mine-by-hand`, then `help`. The chain is a new one, in memory, and starts again each time.

use std::error::Error;
use std::io::{self, BufRead, IsTerminal, Write};
use std::process::ExitCode;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/memory_chain.rs"]
mod memory_chain;

mod miner;
use miner::Miner;

fn main() -> ExitCode {
    command_line::ended("mine-by-hand", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    if !command_line::arguments()?.is_empty() {
        return Err("usage: mine-by-hand, then type `help`".into());
    }
    let mut miner = Miner::start()?;
    let mut output = command_line::screen();
    let is_a_person = io::stdin().is_terminal();
    writeln!(output, "You are a miner. `help` lists the words.")?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        match line.trim() {
            "" => {}
            "quit" => break,
            line => {
                writeln!(output, "{}", miner.answer(line).unwrap_or_else(|refusal| refusal))?;
            }
        }
        if is_a_person {
            write!(output, "> ")?;
            output.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
