//! For the tests: other programs that start, one after the other, for as long as something is tried. For an instant, each of them has a copy of the files
//! that this one holds, and of their locks.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

/// Enough for one take in some hundreds to fall on the start of a program.
const PROGRAMS_AT_ONCE: usize = 4;

pub fn while_programs_start<Outcome>(act: impl FnOnce() -> Outcome) -> Outcome {
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        for _ in 0..PROGRAMS_AT_ONCE {
            scope.spawn(|| {
                while !is_over.load(Ordering::Relaxed) {
                    Command::new("true").status().unwrap();
                }
            });
        }
        let outcome = act();
        is_over.store(true, Ordering::Relaxed);
        outcome
    })
}
