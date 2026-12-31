use super::*;

#[path = "../shared/recent_tests.rs"]
mod recent_tests;

fn cache_with(pages: u64) -> Cache {
    let mut cache = Cache::with_room_for(1 << 20).unwrap();
    for number in 0..pages {
        cache.put(&format!("orders/{number}"), page_of_orders(number).as_bytes());
    }
    cache
}

#[test]
fn passing_every_value_comes_back() {
    let mut cache = cache_with(50);
    for number in 0..50 {
        let value = cache.get(&format!("orders/{number}")).unwrap().unwrap();
        assert_eq!(value, page_of_orders(number).as_bytes());
    }
}

/// It was taken without a word, and each `get` was an error.
#[test]
fn breaking_a_value_that_is_too_long_is_not_kept() {
    let mut cache = cache_with(1);
    let longest = vec![0; cache::MAX_VALUE_BYTES];
    cache.put("orders/0", &longest);
    assert!(cache.get("orders/0").unwrap().unwrap() == longest);
    cache.put("orders/0", &[&longest[..], b"x"].concat());
    assert_eq!(cache.get("orders/0").unwrap(), None);
    assert_eq!((cache.used_bytes(), cache.len()), (0, 0));
}

#[test]
fn neutral_asking_for_a_missing_value_changes_nothing() {
    let mut cache = cache_with(3);
    let used_bytes = cache.used_bytes();
    assert_eq!(cache.get("orders/3").unwrap(), None);
    cache.remove("orders/3");
    assert_eq!((cache.used_bytes(), cache.len()), (used_bytes, 3));
}

#[test]
fn inverse_a_new_value_takes_the_place_of_the_old_one() {
    let mut cache = cache_with(3);
    cache.put("orders/1", b"changed");
    assert_eq!(cache.get("orders/1").unwrap().unwrap(), b"changed");
    for number in 0..3 {
        cache.remove(&format!("orders/{number}"));
    }
    assert_eq!((cache.used_bytes(), cache.len()), (0, 0));
}

#[test]
fn derived_the_memory_stays_bounded_and_holds_more_than_plain_pages() {
    let mut cache = cache_with(4_000);
    assert!(cache.used_bytes() <= 1 << 20);
    let plain_bytes: usize = (3_999 - 500..3_999).map(|page| page_of_orders(page).len()).sum();
    assert!(plain_bytes > 3 << 20 && cache.len() > 500, "{} pages", cache.len());
    assert_eq!(cache.get("orders/0").unwrap(), None);
    assert!(cache.get("orders/3999").unwrap().is_some());
}
