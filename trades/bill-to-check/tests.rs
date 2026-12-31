use bill::{Euros, Month};
use demonstration::{FIRST_INDEX, House, PRICES, play, quarters};
use stage::Stage;

use super::*;

const NOT_THIS_METER: &str =
    "your meter did not say this: a number was changed, or this is the bill of another one";

fn house(stage: &Stage) -> House {
    House::new(&stage.at("meter"), "M-20441").unwrap()
}

#[test]
fn passing_three_months_follow_one_another() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let house = house(&stage);
    let mut before: Option<Bill> = None;
    for (month, days) in [("2028-01", 31), ("2028-02", 29), ("2028-03", 31)] {
        let first = before.as_ref().map_or(FIRST_INDEX, |bill| bill.month.to_wh);
        let bill = house.bill(month, days, first).unwrap();
        assert_eq!(check(&bill, &house.key, &PRICES, before.as_ref()), Ok(()));
        before = Some(bill);
    }
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = Stage::new("bill-to-check-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    stage.put("march.txt", include_str!("sample/march.txt")).unwrap();
    stage.put("prices.txt", include_str!("sample/prices.txt")).unwrap();
    let (memory, prices, key) =
        (place("meter"), place("prices.txt"), place("meter/key/key.public"));
    say(&["new-meter", &memory]).unwrap();
    let close = |month: &str, statement: &str| {
        say(&[
            "close",
            &memory,
            "M-20441",
            month,
            "18691673",
            &place("march.txt"),
            &place(statement),
        ])
    };
    assert_eq!(
        close("2027-03", "signed").unwrap(),
        "2027-03: 548 bytes signed, 255 short signatures left"
    );
    // The answer was lost on the way: the office asks again.
    assert_eq!(
        close("2027-03", "again").unwrap(),
        "2027-03: 548 bytes signed, as it was closed the first time"
    );
    assert_eq!(
        close("2027-02", "short").unwrap_err(),
        "2027-02 has 2688 quarters, and here are 2976"
    );
    // The meter was still writing: 39 would be signed as 3, and the month is closed once.
    let cut = include_str!("sample/march.txt").trim_end();
    stage.put("march.txt", &cut[..cut.len() - 1]).unwrap();
    let refusal = close("2027-05", "cut").unwrap_err();
    assert!(
        refusal.ends_with("the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line"),
        "{refusal}"
    );
    say(&["price", &place("signed"), &prices, &place("bill")]).unwrap();
    let answer = say(&["check", &key, &prices, &place("bill")]).unwrap();
    // The price was worked out apart, with fractions.
    assert_eq!(
        answer,
        "2027-03: 320 kWh and 76.43 euros, as M-20441 counted and as your contract says"
    );
    assert!(
        say(&["check", &key, &prices, &place("signed")])
            .unwrap_err()
            .ends_with("and this bill says 0.00")
    );
}

#[test]
fn breaking_each_number_of_a_bill_counts() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let house = house(&stage);
    let bill = house.bill("2027-03", 31, FIRST_INDEX).unwrap();
    let refused = |change: &dyn Fn(&mut Bill)| {
        let mut changed = bill.clone();
        change(&mut changed);
        check(&changed, &house.key, &PRICES, None).unwrap_err()
    };
    assert_eq!(refused(&|bill| bill.month.to_wh += 1), NOT_THIS_METER);
    assert_eq!(refused(&|bill| bill.month.from_wh -= 1), NOT_THIS_METER);
    assert_eq!(refused(&|bill| bill.month.quarters.swap(8, 80)), NOT_THIS_METER);
    assert_eq!(refused(&|bill| "2027-05".clone_into(&mut bill.month.name)), NOT_THIS_METER);
    assert_eq!(refused(&|bill| "M-20442".clone_into(&mut bill.month.meter)), NOT_THIS_METER);
    assert_eq!(refused(&|bill| bill.signature[100] ^= 1), NOT_THIS_METER);
    let one_cent = refused(&|bill| bill.price = Euros(bill.price.0 + 1));
    assert_eq!(one_cent, "the prices of your contract make 76.43, and this bill says 76.44");
}

#[test]
fn breaking_the_bill_of_somebody_else() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let house = house(&stage);
    // The same name on the face of another meter does not make it the same meter.
    let other = House::new(&stage.at("other"), "M-20441").unwrap();
    let theirs = other.bill("2027-03", 31, FIRST_INDEX).unwrap();
    assert_eq!(check(&theirs, &house.key, &PRICES, None).unwrap_err(), NOT_THIS_METER);
}

#[test]
fn breaking_a_month_that_is_billed_twice_or_forgotten() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let house = house(&stage);
    let march = house.bill("2027-03", 31, FIRST_INDEX).unwrap();
    let last = march.month.to_wh;
    let april = house.bill("2027-04", 30, last).unwrap();
    let june = house.bill("2027-06", 30, last + 400_000).unwrap();
    let refused = |bill, before| check(bill, &house.key, &PRICES, Some(before)).unwrap_err();
    assert_eq!(
        refused(&march, &march),
        format!("you paid up to the index {last}, and this bill begins at {FIRST_INDEX}")
    );
    assert!(refused(&june, &april).starts_with("you paid up to the index "));
    let mut false_before = march.clone();
    false_before.month.to_wh = june.month.from_wh;
    assert_eq!(refused(&june, &false_before), format!("the bill before: {NOT_THIS_METER}"));
}

#[test]
fn breaking_a_month_that_does_not_hold_together() {
    let refused =
        |month: &str, quarters: Vec<u32>| Month::new("M-1", month, 0, quarters).unwrap_err();
    assert_eq!(refused("2027-04", quarters(31)), "2027-04 has 2880 quarters, and here are 2976");
    assert_eq!(refused("2027-13", quarters(31)), "\"2027-13\": a month is written 2027-03");
    let mut broken = quarters(31);
    broken[5] = 70_000;
    assert_eq!(
        refused("2027-03", broken),
        "70000 Wh in a quarter of an hour: no house takes as much"
    );
    let named = Month::new("M 1\nto: 5", "2027-03", 0, quarters(31)).unwrap_err();
    assert!(named.ends_with("a meter has letters, digits and -"), "{named}");
    assert!(Month::new("M-1", "2027-03", u64::MAX, quarters(31)).is_err());
}

#[test]
fn breaking_a_meter_that_is_asked_for_another_month_of_march() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let house = house(&stage);
    house.bill("2027-03", 31, FIRST_INDEX).unwrap();
    let again = house.bill("2027-03", 31, FIRST_INDEX + 1).unwrap_err();
    assert_eq!(again, "2027-03 was closed already, with other numbers");
}

#[test]
fn breaking_prices_that_cannot_be_read() {
    for wrong in [
        "",
        "day 0.2516",
        "day 0.25\nnight 0.1840 from 22 to 6",
        "day 0.2516\nnight 0.1840 from 24 to 6",
        "day -0.2516\nnight 0.1840 from 22 to 6",
        "night 0.1840 from 22 to 6\nday 0.2516",
    ] {
        let why = "the prices are two lines: `day 0.2516`, `night 0.1840 from 22 to 6`";
        assert_eq!(Tariff::read(wrong).unwrap_err(), why, "{wrong}");
    }
}

#[test]
fn neutral_the_index_is_proved_without_the_hours_of_the_house() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let house = house(&stage);
    let bill = house.bill("2027-03", 31, FIRST_INDEX).unwrap();
    let statement = bill.month.statement();
    assert_eq!(statement.lines().count(), 6);
    assert!(!statement.contains(&bill.month.quarters[24].to_string().repeat(2)));
    let verified = bitcoin2050_shrincs::verify(
        statement.as_bytes(),
        &bill.signature,
        bill::CONTEXT,
        &house.key,
    );
    assert!(verified.is_ok());
}

#[test]
fn inverse_a_bill_is_read_as_it_was_written() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let bill = house(&stage).bill("2027-03", 31, FIRST_INDEX).unwrap();
    assert_eq!(Bill::read(&bill.text()).unwrap(), bill);
    let refused = Bill::read(&bill.text().replace("price: 76.43", "price: 76.4")).unwrap_err();
    assert_eq!(refused, "the price is not written 66.79");
}

#[test]
fn derived_a_memory_put_back_never_signs_twice_under_one_number() {
    let stage = Stage::new("bill-to-check-test").unwrap();
    let house = house(&stage);
    let state = stage.at("meter/key/state");
    house.bill("2027-01", 31, 0).unwrap();
    let old = std::fs::read(&state).unwrap();
    let february = house.bill("2027-02", 28, 0).unwrap();
    std::fs::write(&state, old).unwrap();
    let march = house.bill("2027-03", 31, 0).unwrap();
    assert_eq!((february.signature.len(), march.signature.len()), (564, keys::SIGNATURE_BYTES));
    assert_eq!(check(&march, &house.key, &PRICES, None), Ok(()));
}

#[test]
fn derived_the_night_price_goes_from_its_first_hour_to_its_last() {
    let one_kwh_at = |hour: usize| {
        let mut quarters = vec![0; 31 * 96];
        quarters[hour * 4] = 10_000;
        quarters[hour * 4 + 3] = 10_000;
        PRICES.price_of(&Month::new("M-1", "2027-03", 0, quarters).unwrap())
    };
    // Twenty kilowatt-hours: 3.68 euros by night, 5.03 by day.
    let prices = [21, 22, 5, 6].map(one_kwh_at);
    assert_eq!(prices, [Euros(503), Euros(368), Euros(368), Euros(503)]);
    let at_noon = Tariff { night_from: 12, night_to: 14, ..PRICES };
    let month = Month::new("M-1", "2027-03", 0, quarters(31)).unwrap();
    assert!(at_noon.price_of(&month).0 > PRICES.price_of(&month).0);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
