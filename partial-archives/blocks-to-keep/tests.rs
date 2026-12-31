use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use bitcoin2050_partial_archives::ArchiveClasses;

use super::*;

const HEIGHT: u32 = 200_000;

fn block_count(ranges: &[RangeInclusive<u32>]) -> u32 {
    ranges.iter().map(|range| range.end() - range.start() + 1).sum()
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_fifty_gigabytes_keep_one_class_of_twenty() {
    let mine = classes_for(50, Some(3)).unwrap();
    assert_eq!((mine.class_count().get(), mine.kept().len()), (20, 1));
    let ranges = kept(&mine, HEIGHT);
    // Units of two weeks.
    assert!(ranges.iter().all(|range| range.end() - range.start() < 2 * 2_016), "{ranges:?}");
}

#[test]
fn breaking_too_little_room_and_an_impossible_class_are_refused() {
    assert_eq!(refusal(classes_for(10, None)), "10 GB: the smallest part of the chain takes 23");
    assert_eq!(
        refusal(classes_for(50, Some(20))),
        "archive class 20 is not below the class count 20"
    );
}

#[test]
fn neutral_the_same_class_keeps_the_same_blocks_as_the_chain_grows() {
    let mine = classes_for(50, Some(3)).unwrap();
    let before = kept(&mine, HEIGHT);
    let after = kept(&mine, HEIGHT + 100_000);
    assert_eq!(after[..before.len() - 1], before[..before.len() - 1]);
}

#[test]
fn inverse_all_the_classes_together_keep_every_block_once() {
    let counts =
        (0..20).map(|class| block_count(&kept(&classes_for(50, Some(class)).unwrap(), HEIGHT)));
    assert_eq!(counts.sum::<u32>(), HEIGHT + 1);
}

#[test]
fn derived_a_class_drawn_is_one_of_those_that_exist_and_not_always_the_same() {
    let drawn: BTreeSet<u16> =
        (0..200).flat_map(|_| classes_for(50, None).unwrap().kept().clone()).collect();
    assert!(drawn.len() > 10 && drawn.last() < Some(&20), "{drawn:?}");
    assert_eq!(classes_for(800, None).unwrap().kept().first(), Some(&0));
}

/// What the page says for the day when a disk is full: half of the blocks go, and none comes.
#[test]
fn derived_with_twice_as_many_classes_half_of_the_blocks_stay() {
    let [before, after] = ["20:3", "40:3"].map(|text| ArchiveClasses::parse(text).unwrap());
    let heights = |classes: &ArchiveClasses| -> BTreeSet<u32> {
        kept(classes, 806_399).into_iter().flatten().collect()
    };
    let (before, after) = (heights(&before), heights(&after));
    assert!(after.is_subset(&before) && 2 * after.len() == before.len());
}
