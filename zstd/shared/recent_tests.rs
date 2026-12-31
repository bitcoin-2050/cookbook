//! The tests of `recent.rs`, in one recipe of the page.

use std::time::{Duration, Instant};

use crate::recent::Recent;

/// Room for ten values of 100 bytes.
fn ten() -> Recent<u32> {
    let mut recent = Recent::with_room_for(10 * (100 + 500 + 2 * 4));
    for number in 0..10 {
        recent.put(number, 4, vec![number as u8; 100]);
    }
    recent
}

#[test]
fn passing_what_nobody_asked_for_leaves_first() {
    let mut recent = ten();
    assert_eq!(recent.get(&0), Some([0; 100].as_slice()));
    recent.put(10, 4, vec![10; 100]);
    assert_eq!(recent.len(), 10);
    assert!(recent.get(&1).is_none() && recent.get(&0).is_some());
}

#[test]
fn breaking_a_value_larger_than_the_room_pushes_nothing_out() {
    let mut recent = ten();
    recent.put(3, 4, vec![0; 10_000]);
    assert_eq!(recent.len(), 9);
    assert_eq!(recent.get(&3), None);
}

#[test]
fn neutral_asking_for_what_is_not_there_changes_nothing() {
    let mut recent = ten();
    let used_bytes = recent.used_bytes();
    assert_eq!(recent.get(&99), None);
    recent.remove(&99);
    assert_eq!((recent.used_bytes(), recent.len()), (used_bytes, 10));
    assert_eq!(recent.value_bytes(), 1_000);
}

#[test]
fn inverse_all_that_goes_gives_its_room_back() {
    let mut recent = ten();
    recent.put(5, 4, vec![1; 7]);
    (0..10).for_each(|number| recent.remove(&number));
    assert_eq!((recent.used_bytes(), recent.len()), (0, 0));
}

/// Going through all the keys at each departure took 34 seconds here.
#[test]
fn derived_a_full_one_is_as_fast_as_an_empty_one() {
    let start = Instant::now();
    let mut recent = Recent::with_room_for(20_000_000);
    for number in 0..300_000_u32 {
        recent.put(number, 4, vec![0; 100]);
        assert!(recent.used_bytes() <= 20_000_000);
    }
    assert!(recent.len() > 30_000 && start.elapsed() < Duration::from_secs(10));
}
