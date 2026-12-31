use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::every_processor::on_every_processor;

/// Two things that each wait for the other: a single thread would never do both.
#[test]
fn passing_two_things_are_done_at_once() {
    if thread::available_parallelism().map_or(1, NonZeroUsize::get) == 1 {
        return;
    }
    let begun = AtomicUsize::new(0);
    let end = Instant::now() + Duration::from_secs(20);
    let met_the_other = on_every_processor(&[1, 2], |_| {
        begun.fetch_add(1, Ordering::SeqCst);
        while begun.load(Ordering::SeqCst) < 2 && Instant::now() < end {
            thread::yield_now();
        }
        begun.load(Ordering::SeqCst) == 2
    });
    assert_eq!(met_the_other, [true, true]);
}

/// The first things take the longest, and are finished last.
#[test]
fn derived_the_answers_are_in_the_order_of_the_things() {
    let things: Vec<u64> = (0..1_000).collect();
    let answers = on_every_processor(&things, |thing| {
        thread::sleep(Duration::from_micros(200_u64.saturating_sub(*thing)));
        thing * 2
    });
    assert_eq!(answers, things.iter().map(|thing| thing * 2).collect::<Vec<_>>());
}

#[test]
fn neutral_nothing_to_do_gives_no_answer() {
    assert_eq!(on_every_processor(&[] as &[u8], |thing| *thing), []);
}
