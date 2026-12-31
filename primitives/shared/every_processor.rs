//! The same work for each thing of a list, shared out between the processors of the computer.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

/// What `work` gives for each thing, in the order of the list. A processor that is free takes the next thing: a film keeps one of them, and the photos
/// go on with the others.
pub fn on_every_processor<Thing: Sync, Answer: Send>(
    things: &[Thing],
    work: impl Fn(&Thing) -> Answer + Sync,
) -> Vec<Answer> {
    if things.len() < 2 {
        return things.iter().map(work).collect();
    }
    let processors = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel();
    // When a thread panics, the scope does too: no answer is ever missing in silence.
    thread::scope(|scope| {
        for _ in 0..processors.min(things.len()) {
            let sender = sender.clone();
            let (next, work) = (&next, &work);
            scope.spawn(move || {
                loop {
                    let place = next.fetch_add(1, Ordering::Relaxed);
                    let Some(thing) = things.get(place) else { break };
                    sender.send((place, work(thing))).ok(); // the receiver is there until the end
                }
            });
        }
    });
    drop(sender); // the list of the answers ends with the last sender
    let mut answers: Vec<(usize, Answer)> = receiver.into_iter().collect();
    answers.sort_unstable_by_key(|(place, _)| *place);
    answers.into_iter().map(|(_, answer)| answer).collect()
}
