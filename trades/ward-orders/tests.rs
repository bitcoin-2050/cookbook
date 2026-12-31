use std::fs;

use clock::seconds_of;
use demonstration::{Hospital, NIGHT, PHARMACY, morphine, play};
use signed_pages::page_file;

use super::*;

/// What the counter answers at 23:40, in a pharmacy that delivered nothing yet.
fn answer(hospital: &Hospital, slip: &Slip) -> Result<Vec<String>, String> {
    answer_at(hospital, slip, NIGHT)
}

fn answer_at(hospital: &Hospital, slip: &Slip, time: &str) -> Result<Vec<String>, String> {
    let mut pharmacy = hospital.pharmacy(PHARMACY)?;
    pharmacy.deliver(slip, &hospital.list()?, seconds_of(time)?)
}

#[test]
fn passing_two_doctors_and_the_medicine_leaves() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["chloe", "ana"]).unwrap();
    let read = Slip::read(&slip.text()).unwrap();
    assert_eq!(answer(&hospital, &read).unwrap(), ["chloe", "ana"]);
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = stage::Stage::new("ward-orders-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    fs::create_dir(stage.at("doctors")).unwrap();
    for name in ["ana", "ben"] {
        say(&["new-doctor", &place(name)]).unwrap();
        let public = format!("{name}.public");
        fs::copy(stage.at(&public), stage.at("doctors").join(&public)).unwrap();
    }
    say(&["new-pharmacy", &place("ward-b")]).unwrap();
    let (slip, doctors, register) = (place("order-7"), place("doctors"), place("register"));
    let (public, secret) = (place("ward-b.public"), place("ward-b.secret"));
    let give = "morphine 10 mg, 14 tablets";
    say(&["write", &slip, "7", "ward-b", "4471", "12", give]).unwrap();
    let signed = say(&["sign", &slip, &place("ana.secret")]).unwrap();
    assert!(
        signed.ends_with("signs order 7: morphine 10 mg, 14 tablets, for patient 4471"),
        "{signed}"
    );
    let deliver = ["deliver", &slip, &doctors, &register, &public];
    assert_eq!(say(&deliver).unwrap_err(), "2 doctors must sign it, and 1 did");
    say(&["sign", &slip, &place("ben.secret")]).unwrap();
    assert!(say(&deliver).unwrap().starts_with("give morphine 10 mg, 14 tablets: signed by "));
    assert!(say(&deliver).unwrap_err().starts_with("order 7 was delivered already, on "));
    say(&["close", &register, &secret]).unwrap();
    assert!(say(&deliver).unwrap_err().starts_with("order 7 was delivered already, on "));
    assert!(say(&["find", &slip, &register, &public]).unwrap().ends_with("page 1, signed"));
    let too_long = say(&["write", &place("order-8"), "8", "ward-b", "4471", "73", give]);
    assert_eq!(too_long.unwrap_err(), "an order is good for 1 to 72 hours");
}

#[test]
fn breaking_one_doctor_is_not_two() {
    let hospital = Hospital::open().unwrap();
    let mut slip = hospital.slip(morphine().unwrap(), &["ana"]).unwrap();
    assert_eq!(answer(&hospital, &slip).unwrap_err(), "2 doctors must sign it, and 1 did");
    let ana = &hospital.doctors[0].1;
    let again = slip.sign("ana", ana).unwrap_err();
    assert_eq!(again, "ana has signed it already, and another doctor is needed");
    // The same line twice, written by hand.
    let text = slip.text();
    let twice = Slip::read(&format!("{text}{}\n", text.lines().last().unwrap())).unwrap();
    assert_eq!(answer(&hospital, &twice).unwrap_err(), "2 doctors must sign it, and 1 did");
    // Under the name of Ben, with the key of Ana; then her key under a second name in the list.
    slip.sign("ben", ana).unwrap();
    let refused = answer(&hospital, &slip).unwrap_err();
    assert_eq!(refused, "ben did not sign this order as it is written here");
    fs::copy(hospital.stage.at("doctors/ana.public"), hospital.stage.at("doctors/zoe.public"))
        .unwrap();
    let why = hospital.list().err().unwrap();
    assert!(why.ends_with(": one doctor would be two"), "{why}");
}

#[test]
fn breaking_a_word_that_was_changed() {
    let hospital = Hospital::open().unwrap();
    let text = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap().text();
    let changes = [
        ("14 tablets", "140 tablets"),
        ("patient: 4471", "patient: 4472"),
        ("-07\n", "-08\n"),
        ("08:00", "09:00"),
        ("pharmacy-b", "pharmacy-c"),
    ];
    for (old, new) in changes {
        let changed = Slip::read(&text.replace(old, new)).unwrap();
        let refused = answer(&hospital, &changed).unwrap_err();
        assert_eq!(refused, "ana did not sign this order as it is written here", "{new}");
    }
}

#[test]
fn breaking_a_slip_that_is_written_in_another_way() {
    let hospital = Hospital::open().unwrap();
    let text = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap().text();
    let refused = |text: &str| Slip::read(text).unwrap_err();
    assert_eq!(refused(&text.replace(", one", "\none")), "a line after the order is no signature");
    assert_eq!(
        refused(&text.replace("patient: 4471\n", "")),
        "the line `patient` is not in its place"
    );
    assert_eq!(
        refused(&text.replace("my-hospital", "another")),
        "this is no order of this hospital"
    );
    let two_spaces = refused(&text.replace("signed: ana ", "signed: ana  "));
    assert_eq!(two_spaces, "it is not written as this program writes it");
    let in_capitals = text.lines().last().unwrap().rsplit_once(' ').unwrap().1;
    let in_capitals = text.replace(in_capitals, &in_capitals.to_uppercase());
    assert_eq!(refused(&in_capitals), "it is not written as this program writes it");
    // A letter that nobody sees, or that turns the others around, would show another dose.
    let hidden = refused(&text.replace("14 tablets", "\u{202e}41 tablets"));
    assert!(hidden.contains("characters that nobody sees"), "{hidden}");
    let order = Order { give: "morphine\t10 mg".to_owned(), ..morphine().unwrap() };
    assert!(Slip::new(order).is_err());
}

#[test]
fn breaking_what_was_delivered_or_is_too_late_or_elsewhere() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    assert_eq!(
        answer_at(&hospital, &slip, "2027-03-13 08:00").unwrap_err(),
        "it was good until 2027-03-13 08:00"
    );
    let mut elsewhere = hospital.pharmacy("pharmacy-c").unwrap();
    let now = seconds_of(NIGHT).unwrap();
    let refused = elsewhere.deliver(&slip, &hospital.list().unwrap(), now).unwrap_err();
    assert_eq!(refused, "it is for pharmacy-b, and this is pharmacy-c");
    answer(&hospital, &slip).unwrap();
    let already = "order 2027-0312-07 was delivered already, on 2027-03-12 23:40";
    // The program was started again meanwhile, then the day was closed.
    assert_eq!(answer_at(&hospital, &slip, "2027-03-12 23:59").unwrap_err(), already);
    hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key).unwrap();
    assert_eq!(answer_at(&hospital, &slip, "2027-03-13 07:59").unwrap_err(), already);
}

#[test]
fn breaking_a_register_with_a_page_that_cannot_be_read() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    answer(&hospital, &slip).unwrap();
    hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key).unwrap();
    let page = page_file(&hospital.stage.at(PHARMACY), 1);
    let whole = fs::read(&page).unwrap();
    // Whoever damages the page of this morning would have the order delivered again.
    fs::write(&page, &whole[..whole.len() - 1]).unwrap();
    let why = "page 1: it was changed, or was not signed by this key: bring it back from the copy";
    assert_eq!(answer(&hospital, &slip).unwrap_err(), why);
}

/// Somebody takes the page of last night away: the order that it holds left a second time.
#[test]
fn breaking_a_register_whose_last_page_is_gone_delivers_nothing() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    answer(&hospital, &slip).unwrap();
    hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key).unwrap();
    let page = page_file(&hospital.stage.at(PHARMACY), 1);
    let whole = fs::read(&page).unwrap();
    fs::remove_file(&page).unwrap();
    for _ in 0..2 {
        let why = answer(&hospital, &slip).unwrap_err();
        assert!(why.ends_with("would leave a second time: bring it back from the copy"), "{why}");
    }
    fs::write(&page, whole).unwrap();
    let already = "order 2027-0312-07 was delivered already, on 2027-03-12 23:40";
    assert_eq!(answer(&hospital, &slip).unwrap_err(), already);
}

/// One letter of the line of an order that left this evening is damaged: the order would leave again.
#[test]
fn breaking_a_line_of_today_that_cannot_be_read() {
    let hospital = Hospital::open().unwrap();
    let first = hospital
        .slip(Order { number: "06".to_owned(), ..morphine().unwrap() }, &["ana", "ben"])
        .unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    answer(&hospital, &first).unwrap();
    answer(&hospital, &slip).unwrap();
    let today = hospital.stage.at(PHARMACY).join("today.lines");
    let good = fs::read_to_string(&today).unwrap();
    let why = "the register of today, line 2 cannot be read, and an order may have left under it: find its slip, and write the line again";
    for (right, wrong) in
        [("number: 2027", "numbex: 2027"), ("tablets, one", "tablets\u{0} one"), ("-07\t", "-07 ")]
    {
        let place = good.rfind(right).unwrap();
        let damaged = [&good[..place], wrong, &good[place + right.len()..]].concat();
        fs::write(&today, damaged).unwrap();
        assert_eq!(answer(&hospital, &slip).unwrap_err(), why, "{wrong}");
    }
    fs::write(&today, good).unwrap();
    let already = "order 2027-0312-07 was delivered already, on 2027-03-12 23:40";
    assert_eq!(answer(&hospital, &slip).unwrap_err(), already);
}

#[test]
fn breaking_the_doctors_are_forged_twenty_years_later() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    answer(&hospital, &slip).unwrap();
    hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key).unwrap();
    let folder = hospital.stage.at(PHARMACY);
    let public = hospital.register_public();
    let found = find(&folder, PHARMACY, &public, &slip).unwrap();
    assert_eq!(found, (1, NIGHT.to_owned()));
    // A quantum computer has the secret keys of the doctors: their signatures are good, and the register does not know this order.
    let order = Order { give: "morphine 100 mg".to_owned(), ..morphine().unwrap() };
    let forged = hospital.slip(order, &["ana", "ben"]).unwrap();
    assert!(hospital.list().unwrap().approve(&forged).is_ok());
    let refused = find(&folder, PHARMACY, &public, &forged).unwrap_err();
    assert_eq!(refused, "pharmacy-b never delivered this: it is in no signed page");
    // A page that nobody can read any more is not a delivery that never was.
    fs::write(folder.join("000001.page"), "nothing of a page").unwrap();
    let lost = find(&folder, PHARMACY, &public, &slip).unwrap_err();
    assert_eq!(lost, "this is in no page that can be read\npage 1: it was cut: it may be there");
}

/// One bit of the end of the last line, or the file of the day gone, and the morphine left a second time.
#[test]
fn breaking_a_register_of_today_that_lost_its_end_or_itself_gives_nothing_twice() {
    let hospital = Hospital::open().unwrap();
    let first = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    answer(&hospital, &first).unwrap();
    hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key).unwrap();
    let next = Order { number: "2027-0313".to_owned(), ..morphine().unwrap() };
    let next = hospital.slip(next, &["ana", "ben"]).unwrap();
    answer(&hospital, &next).unwrap();
    let folder = hospital.stage.at(PHARMACY);
    let today = folder.join("today.lines");
    let good = fs::read(&today).unwrap();
    let ask = || find(&folder, PHARMACY, &hospital.register_public(), &next).unwrap_err();
    let already = "order 2027-0313 was delivered already, on 2027-03-12 23:40";
    for bit in 0..8 {
        let mut damaged = good.clone();
        *damaged.last_mut().unwrap() ^= 1 << bit;
        fs::write(&today, damaged).unwrap();
        assert!(ask().contains("delivered this on 2027-03-12 23:40"), "bit {bit}: {}", ask());
        assert_eq!(answer(&hospital, &next).unwrap_err(), already, "bit {bit}");
        assert_eq!(fs::read(&today).unwrap(), good, "bit {bit}: the line is whole again");
    }
    // One bit of its line, the number of the order included: the signatures, or the number, are still those of the slip.
    let line = good.iter().position(|letter| *letter == b'\n').unwrap() + 1;
    for bit in (line * 8..(good.len() - 1) * 8).step_by(11) {
        let mut damaged = good.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        fs::write(&today, damaged).unwrap();
        assert!(!ask().contains("never delivered this"), "bit {bit}: {}", ask());
        assert!(answer(&hospital, &next).is_err(), "bit {bit}");
    }
    // Half a line after a power cut: nobody was given anything, and the medicine leaves.
    for missing in [2, 3, 40, 263, 264, 300, 500] {
        fs::write(&today, &good[..good.len() - missing]).unwrap();
        assert!(ask().ends_with("it is in no signed page"), "{missing}: {}", ask());
        assert!(answer(&hospital, &next).is_ok(), "{missing} bytes less");
    }
    for gone in [true, false] {
        fs::write(&today, "").unwrap();
        if gone {
            fs::remove_file(&today).unwrap();
        }
        // Asked twice: the first answer has begun no empty day.
        for _ in 0..2 {
            let why = answer(&hospital, &next).unwrap_err();
            assert!(
                why.contains("the register of today, `today.lines`, is gone or empty"),
                "{why}"
            );
            assert!(ask().contains("is gone or empty"), "{}", ask());
        }
    }
    // Written again as it says, by hand, with nothing that left since the page.
    fs::write(&today, "page 2\n").unwrap();
    answer(&hospital, &next).unwrap();
}

/// The first day has no page yet, and an order has left all the same.
#[test]
fn breaking_a_register_that_lost_its_first_day_gives_nothing_twice() {
    for is_gone in [false, true] {
        let hospital = Hospital::open().unwrap();
        let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
        answer(&hospital, &slip).unwrap();
        let today = hospital.stage.at(PHARMACY).join("today.lines");
        fs::write(&today, "").unwrap();
        if is_gone {
            fs::remove_file(&today).unwrap();
        }
        for _ in 0..2 {
            let why = answer(&hospital, &slip).unwrap_err();
            assert!(why.contains("`today.lines`, is gone or empty"), "gone: {is_gone}: {why}");
        }
    }
}

/// Two damages at once. Somebody puts one right, as they were told, and the other must still be there to be seen: the last line had lost its end, and
/// it had been taken out meanwhile.
#[test]
fn breaking_two_damages_put_right_one_after_the_other_give_nothing_twice() {
    let (hospital, last) = a_second_day();
    let folder = hospital.stage.at(PHARMACY);
    let (today, page) = (folder.join("today.lines"), page_file(&folder, 1));
    let already = "order 2027-0313 was delivered already, on 2027-03-12 23:40";
    let (good_lines, good_page) = (fs::read(&today).unwrap(), fs::read(&page).unwrap());

    let without_its_end = [&good_lines[..good_lines.len() - 1], b"\x0b"].concat();
    fs::write(&today, &without_its_end).unwrap();
    fs::write(&page, &good_page[..good_page.len() / 2]).unwrap();
    let why = answer(&hospital, &last).unwrap_err();
    assert!(why.starts_with("page 1: "), "{why}");
    fs::write(&page, &good_page).unwrap();
    assert_eq!(answer(&hospital, &last).unwrap_err(), already);

    // A line in the middle, in the place of the page.
    let good = String::from_utf8(good_lines).unwrap();
    let (first, line) = good.split_once('\n').unwrap();
    let line = line.trim_end();
    fs::write(&today, format!("{first}\n?\n{line}")).unwrap();
    let why = answer(&hospital, &last).unwrap_err();
    assert!(why.contains("line 1 cannot be read"), "{why}");
    let mended = fs::read_to_string(&today).unwrap().replace("\n?\n", "\n");
    fs::write(&today, mended).unwrap();
    assert_eq!(answer(&hospital, &last).unwrap_err(), already);
}

/// One letter of the line above the orders, that says which page comes: no slip was under it, and nobody has to look for one at three in the morning.
#[test]
fn neutral_a_damaged_first_line_stops_no_delivery() {
    let (hospital, last) = a_second_day();
    let today = hospital.stage.at(PHARMACY).join("today.lines");
    let good = fs::read(&today).unwrap();
    let already = "order 2027-0313 was delivered already, on 2027-03-12 23:40";
    let end = good.iter().position(|letter| *letter == b'\n').unwrap();
    for bit in 0..end * 8 {
        let mut damaged = good.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        fs::write(&today, damaged).unwrap();
        assert_eq!(answer(&hospital, &last).unwrap_err(), already, "bit {bit}");
        assert_eq!(fs::read(&today).unwrap(), good, "bit {bit}");
    }
}

/// A page is signed, and another order has left since.
fn a_second_day() -> (Hospital, Slip) {
    let hospital = Hospital::open().unwrap();
    let first = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    answer(&hospital, &first).unwrap();
    hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key).unwrap();
    let next = Order { number: "2027-0313".to_owned(), ..morphine().unwrap() };
    let next = hospital.slip(next, &["ana", "ben"]).unwrap();
    answer(&hospital, &next).unwrap();
    (hospital, next)
}

/// "never delivered this" was the answer until the evening signed the page.
#[test]
fn breaking_an_order_delivered_today_is_never_said_to_be_undelivered() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    answer(&hospital, &slip).unwrap();
    let ask = || find(&hospital.stage.at(PHARMACY), PHARMACY, &hospital.register_public(), &slip);
    let today = "pharmacy-b delivered this on 2027-03-12 23:40, in the day that is not signed yet";
    assert_eq!(ask().unwrap_err(), today);
    hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key).unwrap();
    assert_eq!(ask().unwrap(), (1, NIGHT.to_owned()));
}

#[test]
fn neutral_a_refused_slip_leaves_nothing_in_the_register() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana"]).unwrap();
    answer(&hospital, &slip).unwrap_err();
    assert_eq!(hospital.pharmacy(PHARMACY).unwrap().close_day(&hospital.register_key), Ok(None));
}

#[test]
fn neutral_the_ends_of_lines_that_a_mail_changes_count_for_nothing() {
    let hospital = Hospital::open().unwrap();
    let slip = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    for changed in [slip.text().replace('\n', "\r\n"), slip.text().trim_end().to_owned()] {
        assert_eq!(Slip::read(&changed).unwrap(), slip);
    }
}

#[test]
fn inverse_a_slip_is_read_as_it_was_written() {
    let hospital = Hospital::open().unwrap();
    for names in [&[][..], &["ben"], &["ben", "ana", "chloe"]] {
        let slip = hospital.slip(morphine().unwrap(), names).unwrap();
        assert_eq!(Slip::read(&slip.text()).unwrap(), slip);
    }
}

#[test]
fn derived_a_slip_with_its_two_signatures_fits_in_a_printed_code() {
    /// The most bytes in a square code, version 40 with the lowest correction.
    const MOST_BYTES_IN_A_CODE: usize = 2_953;
    let hospital = Hospital::open().unwrap();
    let order = Order { give: "x".repeat(1_000), ..morphine().unwrap() };
    let slip = hospital.slip(order, &["ana", "ben"]).unwrap();
    assert!(slip.text().len() < MOST_BYTES_IN_A_CODE, "{}", slip.text().len());
    let usual = hospital.slip(morphine().unwrap(), &["ana", "ben"]).unwrap();
    assert_eq!(usual.text().len(), 710);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
