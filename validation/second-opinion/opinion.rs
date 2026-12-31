//! Judges each block that a node takes, and ends when the two disagree.

use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_block_files::NetworkMagic;
use bitcoin2050_consensus::ChainParameters;

use crate::branches::cut_in_words;
use crate::files::WatchedFiles;
use crate::ledger::{Ledger, Step};
use crate::node::{LONGEST_SILENCE, Node, Standing, height_told_by};

const PAUSE: Duration = Duration::from_secs(2);
/// A node that writes a block may be seen with half of it on the disk. After that many looks, the file is damaged.
const MOST_FAILED_LOOKS: u32 = 5;
const WAITING: &str =
    "the node is not at the last block of its files: it has a minute to get there";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looks {
    Once,
    /// Until the node and we disagree.
    ForEver,
}

/// An error is an alarm: the node is not on the chain that you think, or nobody judges its blocks any more. `command` gives the height of
/// the node: without it, a good block that the node refuses is not told.
pub fn watch(
    blocks: &Path,
    network: (NetworkMagic, &'static ChainParameters),
    folder: &Path,
    command: Option<&[&str]>,
    looks: Looks,
) -> Result<(), Box<dyn Error>> {
    let mut ledger = Ledger::open(blocks, network, folder)?;
    let mut files = WatchedFiles::new(blocks);
    let mut node = command.map(|command| Node::new(|| height_told_by(command)));
    let is_once = looks == Looks::Once;
    let (mut is_silent, mut is_with_us) = (false, node.is_none());
    let mut is_waiting = false;
    let mut failed_looks = 0;
    loop {
        if files.have_changed()? || failed_looks > 0 {
            match look(&mut ledger) {
                Ok(mut lines) => {
                    failed_looks = 0;
                    if is_once && lines.is_empty() {
                        lines.push(format!("valid up to block {}, nothing new", ledger.height()));
                    }
                    for line in lines {
                        writeln!(io::stdout(), "{line}").ok(); // nobody may be there to read it: the guard stays
                    }
                }
                Err(Alarm::Disagreement(words)) => return Err(words.into()),
                Err(Alarm::Unreadable(error)) => {
                    failed_looks += 1;
                    if is_once || failed_looks > MOST_FAILED_LOOKS {
                        return Err(error);
                    }
                }
            }
        }
        let compared = node.as_mut().filter(|_| failed_looks == 0);
        let standing = compared.and_then(|node| node.compare(ledger.height(), Instant::now()));
        match &standing {
            Some(Standing::Stuck { height }) => {
                return Err(refused_by_the_node(*height, ledger.height()).into());
            }
            Some(Standing::OutOfSight { height }) => {
                return Err(not_in_the_files(*height, ledger.height()).into());
            }
            Some(Standing::Lost(error)) => return Err(silent_for_long(error).into()),
            Some(Standing::Silent(error)) if is_once => return Err(error.clone().into()),
            Some(Standing::Silent(error)) if !is_silent => {
                writeln!(io::stderr(), "the node does not answer: {error}").ok();
            }
            Some(Standing::Late | Standing::Ahead) if is_once && !is_waiting => {
                writeln!(io::stderr(), "{WAITING}").ok(); // or nothing would show for a minute
                is_waiting = true;
            }
            _ => {}
        }
        if let Some(standing) = standing {
            is_silent = matches!(standing, Standing::Silent(_));
            is_with_us = standing == Standing::WithUs;
        }
        if is_once && is_with_us {
            return Ok(());
        }
        thread::sleep(PAUSE);
    }
}

/// Nobody knows whether this node takes the good blocks.
pub fn silent_for_long(error: &str) -> String {
    let minutes = LONGEST_SILENCE.as_secs() / 60;
    format!("the node has not answered for {minutes} minutes: {error}")
}

/// Our coins are those of a longer chain: one of the two programs is wrong, and you do not know which one yet.
pub fn refused_by_the_node(node_height: usize, our_height: usize) -> String {
    format!(
        "the node stays at block {node_height}, and its files are valid up to block {our_height}: \
         it refuses block {}, or it is stuck",
        node_height + 1
    )
}

/// Nobody judges the blocks of this node any more.
pub fn not_in_the_files(node_height: usize, our_height: usize) -> String {
    format!(
        "the node is at block {node_height}, and nothing after block {our_height} is valid in these files: \
         it took a bad block, a file is damaged, or this is the folder of another node"
    )
}

#[derive(Debug)]
pub enum Alarm {
    /// The node goes on after a block that breaks a rule: it is not on the chain that you think.
    Disagreement(String),
    Unreadable(Box<dyn Error>),
}

/// What there is to say after a look at the files. Nothing, most of the time.
pub fn look(ledger: &mut Ledger) -> Result<Vec<String>, Alarm> {
    let step = ledger.catch_up(0, &mut |height| {
        let _ = writeln!(io::stderr(), "valid up to block {height}"); // the first look is long
        Ok(())
    });
    in_words(&step.map_err(Alarm::Unreadable)?)
}

fn in_words(step: &Step) -> Result<Vec<String>, Alarm> {
    if let Some(words) = step.lost_in_words() {
        return Err(Alarm::Unreadable(words.into()));
    }
    let mut lines = Vec::new();
    if step.taken_back > 0 {
        let blocks = if step.taken_back == 1 { "block" } else { "blocks" };
        lines.push(format!("another branch won: {} {blocks} taken back", step.taken_back));
    }
    if step.new_blocks > 0 {
        let (height, new, coins) = (step.height, step.new_blocks, step.coin_count);
        let word = if coins == 1 { "coin" } else { "coins" };
        lines.push(format!("valid up to block {height}, {new} new, {coins} {word}"));
    }
    if let Some(refusal) = &step.refusal {
        let words = format!("block {} REFUSED: {}", refusal.height, refusal.why);
        if !refusal.may_be_refused_by_the_node {
            return Err(Alarm::Disagreement(words));
        }
        lines.push(format!("{words}. The node did not go on after it"));
    }
    if step.waiting_blocks > 0 {
        lines.push(match step.waiting_blocks {
            1 => "1 block waits for one that is missing".to_owned(),
            count => format!("{count} blocks wait for one that is missing"),
        });
    } else if let Some(height) = step.cut_after {
        lines.push(cut_in_words(height));
    }
    Ok(lines)
}
