use super::*;
use crate::halving::Halving;

const LAST_HEIGHT_THAT_CREATES: u32 = 6_929_999;

#[test]
fn passing_the_halving_of_2028_is_found() {
    let halving = next_halving(930_000).unwrap();
    assert_eq!(halving, Halving { height: 1_050_000, blocks_left: 120_000, days_left: 833 });
    assert_eq!(in_bitcoins(created_after(930_000)).unwrap(), "3.12500000");
}

#[test]
fn breaking_after_the_last_halving_nothing_is_left() {
    assert_eq!(next_halving(LAST_HEIGHT_THAT_CREATES), None);
    assert_eq!(created_after(u32::MAX), 0);
}

#[test]
fn neutral_the_heights_after_the_last_coin_create_nothing_more() {
    let every_coin = created_up_to(LAST_HEIGHT_THAT_CREATES);
    assert_eq!(created_up_to(u32::MAX), every_coin);
    assert_eq!(in_bitcoins(every_coin).unwrap(), "20999999.97690000");
}

#[test]
fn inverse_the_block_before_a_halving_and_the_halving_itself() {
    let before = next_halving(839_998).unwrap();
    assert_eq!((before.height, before.blocks_left), (840_000, 2));
    // The block after 839,999 is the halving: the next one is four years away.
    assert_eq!(created_after(839_998), 2 * created_after(839_999));
    let after = next_halving(839_999).unwrap();
    assert_eq!((after.height, after.blocks_left), (1_050_000, 210_001));
    assert_eq!(next_halving(840_000).unwrap().height, 1_050_000);
}

/// The three sentences speak of the same block: the one after the last.
#[test]
fn derived_the_sentences_around_a_halving_agree() {
    let expected = "20343750.00000000 bitcoins were created up to block 1049999\n\
                    block 1050000 creates 1.56250000\n\
                    it is cut in half at block 1260000, in 210001 blocks: about 1458 days\n";
    assert_eq!(sentences(1_049_999).unwrap(), expected);
}

/// Each block that the program announces creates half of the one before it.
#[test]
fn derived_what_is_announced_is_where_the_blocks_change() {
    for height in [0, 209_998, 209_999, 210_000, 839_999, 900_000, 6_719_999] {
        let next = next_halving(height).unwrap().height;
        assert_eq!(created_after(height), created_after(next - 2), "{height}");
        assert_eq!(created_after(next - 1), created_after(next - 2) / 2, "{height}");
    }
}

#[test]
fn derived_the_total_grows_by_what_each_block_creates() {
    for height in [0, 209_999, 210_000, 839_999, 900_000] {
        let growth = created_up_to(height + 1) - created_up_to(height);
        assert_eq!(growth, created_after(height), "{height}");
    }
}
