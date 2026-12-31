use bitcoin2050_partial_archives::{ArchiveAnnouncement, ArchiveClasses, UnitSize};

use super::*;

fn payload_of(classes: &str) -> Vec<u8> {
    let kept = ArchiveClasses::parse(classes).unwrap();
    ArchiveAnnouncement::announcing(&kept, UnitSize::STANDARD).to_feature_payload().unwrap()
}

#[test]
fn passing_a_block_is_with_the_peer_that_keeps_its_class() {
    let has_it = |class: &u16| asked(&payload_of(&format!("20:{class}")), 800_000) == Answer::HasIt;
    assert_eq!((0..20).filter(has_it).count(), 1);
}

#[test]
fn breaking_what_cannot_be_read_is_an_answer_and_says_why() {
    let payload = payload_of("20:3");
    let answer = asked(&payload[..payload.len() - 1], 0);
    let reason = "archive feature data of 43 bytes, shorter than its fields";
    assert_eq!(answer, Answer::Damaged(reason.to_owned()));
    assert_eq!(answer.to_string(), format!("it says nothing that can be read: {reason}"));
}

#[test]
fn neutral_another_feature_says_nothing_of_the_blocks() {
    let mut other = payload_of("20:3");
    other[1] ^= 1; // the first byte of the name of the feature
    assert_eq!(asked(&other, 6_048), Answer::DoesNot);
}

#[test]
fn inverse_what_a_node_keeps_is_what_it_says() {
    let kept = ArchiveClasses::parse("10:7").unwrap();
    for height in (0..400_000).step_by(997) {
        let has_it = asked(&payload_of("10:7"), height) == Answer::HasIt;
        assert_eq!(has_it, kept.keeps_height(height, UnitSize::STANDARD), "{height}");
    }
}

#[test]
fn derived_a_peer_that_keeps_everything_has_every_block() {
    let everything = payload_of("1:0");
    assert!(
        (0..1_000_000).step_by(1_999).all(|height| asked(&everything, height) == Answer::HasIt)
    );
}
