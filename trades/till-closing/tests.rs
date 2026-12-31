use std::path::PathBuf;

use things::{Thing, Things, key_of};
use till::{Day, KEPT, Kind, Taken};

use super::*;

/// A shop that received ten lamps and five books, sold a card of 50.00 to nobody yet, and whose customer Ada has 200 points.
fn shop() -> (Stage, PathBuf, Till) {
    let stage = Stage::new("till-closing-test").unwrap();
    let shop = stage.at("shop");
    let mut till = open(&shop).unwrap();
    take(&mut till, DELIVERY).unwrap();
    take(&mut till, &format!("ticket R-2\nload {CARD} 5000\ncash 5000\npoints ada +200\n"))
        .unwrap();
    (stage, shop, till)
}

fn take(till: &mut Till, text: &str) -> Result<Taken, Refusal> {
    till.take(&Ticket::read(text)?)
}

fn rows(till: &Till) -> String {
    value_of(&till.closing().unwrap(), "rows").unwrap().to_owned()
}

fn keys_of(stage: &Stage) -> (PathBuf, PathBuf) {
    let (secret, public) = (stage.at("shop.secret"), stage.at("shop.public"));
    keys::make_keys(&secret, &public).unwrap();
    (secret, public)
}

fn refusal_of(checked: Result<String, Box<dyn Error>>) -> String {
    checked.unwrap_err().to_string()
}

#[test]
fn passing_a_ticket_changes_the_stock_a_card_and_the_points_in_one_step() {
    let (_stage, _shop, mut till) = shop();
    let ticket = format!(
        "ticket T1-1\nsell lamp 2 1999\nsell book 1 1500\ncard {CARD} 3000\npoints ada -200\ncash 2298\npoints ada +54\n"
    );
    let taken = take(&mut till, &ticket).unwrap();
    assert_eq!((taken.sold_cents, taken.returned_cents), (5_498, 0));
    assert_eq!(till.held(Kind::Stock, "lamp"), Ok(Some(8)));
    assert_eq!(till.held(Kind::Stock, "book"), Ok(Some(4)));
    assert_eq!(till.held(Kind::Card, CARD), Ok(Some(2_000)));
    assert_eq!(till.held(Kind::Points, "ada"), Ok(Some(54)));
    assert_eq!(
        till.day(),
        Ok(Day { number: 1, tickets: 3, sold_cents: 10_498, returned_cents: 0 })
    );
}

#[test]
fn passing_a_card_that_is_emptied_is_gone_and_an_article_at_zero_stays() {
    let (_stage, _shop, mut till) = shop();
    take(&mut till, &format!("ticket T1-1\nsell book 5 1000\ncard {CARD} 5000\n")).unwrap();
    assert_eq!(till.held(Kind::Card, CARD), Ok(None));
    assert_eq!(till.held(Kind::Stock, "book"), Ok(Some(0)));
    assert_eq!(
        take(&mut till, "ticket T1-2\nsell book 1 1000\ncash 1000\n"),
        Err(Refusal::NotEnoughStock { article: "book".to_owned(), held: 0, asked: 1 })
    );
}

#[test]
fn passing_the_demonstration_takes_the_good_tickets_and_names_what_the_manager_did() {
    let lines = play_two_days().unwrap().join("\n");
    for said in [
        "ticket T1-1: taken, step 2, 8998 cents sold, 0 returned",
        "ticket T1-1: REFUSED, ticket T1-1 came before",
        "ticket T1-2: REFUSED, lamp: 8 in stock, and 9 asked",
        "ticket T1-3: REFUSED, the ticket does not balance: 1500 cents owed, 1499 paid",
        "ticket T1-4: taken, step 3",
        "day 1 is closed: 3 tickets, 10498 cents sold, 0 returned",
        "day 2 is closed: 1 ticket, 0 cents sold, 1999 returned",
        "the inspector, with the public key:      the ledger is as closing 2 signed it",
        "lowers the first day:         closing 1: BAD, it was changed, or was not signed by this key",
        "second closing in its place:     closing 1: BAD, it is page 2 in its place",
        "a key of their own:   closing 1: BAD, it was changed, or was not signed by this key",
        "ledger of the first morning: the ledger is NOT the one that closing 2 signed",
    ] {
        assert!(lines.contains(said), "{said}\nis not in\n{lines}");
    }
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = Stage::new("till-closing-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|refusal| refusal.to_string())
    };
    stage.put("morning.txt", DELIVERY).unwrap();
    stage.put("tickets.txt", first_day()).unwrap();
    say(&["keygen", &place("shop.secret"), &place("shop.public")]).unwrap();
    say(&["keygen", &place("other.secret"), &place("other.public")]).unwrap();
    let begun = say(&["begin", &place("shop"), &place("shop.public")]).unwrap();
    assert!(begun.ends_with("shop.public, and by no other"), "{begun}");
    assert_eq!(
        say(&["take", &place("shop"), &place("morning.txt")]).unwrap(),
        "ticket R-1: taken, step 1, 0 cents sold, 0 returned"
    );
    let refused = say(&["take", &place("shop"), &place("tickets.txt")]).unwrap_err();
    assert_eq!(refused, "2 tickets refused");
    assert_eq!(
        say(&["show", &place("shop")]).unwrap(),
        "day 1: 3 tickets, 10498 cents sold, 0 returned"
    );
    assert_eq!(
        say(&["check", &place("shop"), &place("shop.public")]).unwrap(),
        "no day is closed yet"
    );
    // `cron` has the key of another shop, from the first evening on: it is told, and the day stays open.
    let refusal = say(&["close", &place("shop"), &place("other.secret")]).unwrap_err();
    let why = "this is not the key that signs here: signer.public says which one does";
    assert!(refusal.ends_with(why), "{refusal}");
    let closed = say(&["close", &place("shop"), &place("shop.secret")]).unwrap();
    assert!(
        closed.starts_with(
            "day 1 is closed: 3 tickets, 10498 cents sold, 0 returned\nclosing 1, seal "
        ),
        "{closed}"
    );
    assert!(closed.ends_with("\nday 2 is open"), "{closed}");
    let checked = say(&["check", &place("shop"), &place("shop.public")]).unwrap();
    assert!(
        checked.starts_with(
            "closing 1: day 1, 3 tickets, 10498 cents sold\nthe ledger is as closing 1 signed it\n"
        ),
        "{checked}"
    );
    assert_eq!(
        say(&["show", &place("shop")]).unwrap(),
        "day 2: 0 tickets, 0 cents sold, 0 returned"
    );
    assert_eq!(say(&["close"]).unwrap_err(), USAGE);
}

#[test]
fn breaking_a_ticket_sent_again_counts_once() {
    let (_stage, _shop, mut till) = shop();
    let ticket = "ticket T1-1\nsell lamp 1 1999\ncash 1999\npoints ada +19\n";
    take(&mut till, ticket).unwrap();
    assert_eq!(take(&mut till, ticket), Err(Refusal::Known("T1-1".to_owned())));
    // Spaces, empty lines and notes say nothing: it is still the same one.
    let with_a_note =
        "# sent again\nticket T1-1\n\n  sell  lamp 1 1999\ncash 1999\npoints ada +19\n";
    assert_eq!(take(&mut till, with_a_note), Err(Refusal::Known("T1-1".to_owned())));
    assert_eq!(till.held(Kind::Stock, "lamp"), Ok(Some(9)));
    assert_eq!(till.held(Kind::Points, "ada"), Ok(Some(219)));
}

/// Two tills that both count from 1: the second sale was dropped, with the words and the code of a ticket sent again.
#[test]
fn breaking_another_sale_under_a_number_that_was_used_is_a_fault() {
    let stage = Stage::new("till-closing-used").unwrap();
    let mut till = open(&stage.at("shop")).unwrap();
    take(&mut till, DELIVERY).unwrap();
    take(&mut till, "ticket T1-1\nsell lamp 1 1999\ncash 1999\npoints ada +1\n").unwrap();
    let before = rows(&till);
    for other in [
        "ticket T1-1\nsell book 1 1500\ncash 1500\n",
        "ticket T1-1\nsell lamp 1 1999\ncash 1999\npoints ada +19\n",
        "ticket T1-1\n",
    ] {
        assert_eq!(take(&mut till, other), Err(Refusal::OtherLines("T1-1".to_owned())));
        assert_eq!(take_tickets(&mut till, other).unwrap().refused, 1);
    }
    assert_eq!(rows(&till), before);
}

/// It had the number of each ticket, and nothing of its lines.
#[test]
fn neutral_a_ledger_of_before_still_knows_its_tickets() {
    let (_stage, folder, mut till) = shop();
    let ticket = "ticket T1-1\nsell lamp 1 1999\ncash 1999\n";
    take(&mut till, ticket).unwrap();
    drop(till);
    let mut things = Things::open(&folder.join(LEDGER), KEPT).unwrap();
    let key = key_of(b"T|T1-1");
    let Thing { number, mut text } = things.get(&key).unwrap().unwrap();
    text.truncate(text.len() - 32);
    things.change(&[key], vec![(key, Thing { number, text })]).unwrap();
    drop(things);
    let mut till = open(&folder).unwrap();
    assert_eq!(take(&mut till, ticket), Err(Refusal::Known("T1-1".to_owned())));
}

#[test]
fn inverse_a_line_is_written_as_it_was_read() {
    let lines = "receive lamp 10\nsell lamp 2 1999\nreturn lamp 1 1999\nload A-1 5000\ncard A-1 1400\ncash 8998\nchange 1999\npoints ada +89\npoints ada -89";
    let ticket = Ticket::read(&format!("ticket T1-1\n{lines}\n")).unwrap();
    let written: Vec<String> = ticket.lines.iter().map(ToString::to_string).collect();
    assert_eq!(written.join("\n"), lines);
}

#[test]
fn breaking_more_than_the_stock_is_refused() {
    let (_stage, _shop, mut till) = shop();
    let refusal = Refusal::NotEnoughStock { article: "lamp".to_owned(), held: 10, asked: 11 };
    assert_eq!(take(&mut till, "ticket T1-1\nsell lamp 11 100\ncash 1100\n"), Err(refusal));
    // Two lines of one ticket take from the same row.
    let refusal = Refusal::NotEnoughStock { article: "lamp".to_owned(), held: 4, asked: 5 };
    assert_eq!(
        take(&mut till, "ticket T1-2\nsell lamp 6 100\nsell lamp 5 100\ncash 1100\n"),
        Err(refusal)
    );
}

#[test]
fn breaking_an_article_that_was_never_received_is_refused() {
    let (_stage, _shop, mut till) = shop();
    let unknown = || Err(Refusal::UnknownArticle("vase".to_owned()));
    assert_eq!(take(&mut till, "ticket T1-1\nsell vase 1 100\ncash 100\n"), unknown());
    assert_eq!(take(&mut till, "ticket T1-2\nreturn vase 1 100\nchange 100\n"), unknown());
    assert_eq!(till.held(Kind::Stock, "vase"), Ok(None));
}

#[test]
fn breaking_a_card_pays_no_more_than_it_holds() {
    let (_stage, _shop, mut till) = shop();
    let too_much = format!("ticket T1-1\nsell lamp 3 1999\ncard {CARD} 5001\ncash 996\n");
    assert_eq!(take(&mut till, &too_much), Err(Refusal::OnlyOnCard { held: 5_000, asked: 5_001 }));
    let twice = format!("ticket T1-2\nsell lamp 3 1999\ncard {CARD} 3000\ncard {CARD} 2997\n");
    assert_eq!(take(&mut till, &twice), Err(Refusal::OnlyOnCard { held: 2_000, asked: 2_997 }));
    assert_eq!(
        take(&mut till, "ticket T1-3\nsell lamp 1 1999\ncard AAAA-BBBB-CCCC-DDDD 1999\n"),
        Err(Refusal::NoSuchCard)
    );
    assert_eq!(till.held(Kind::Card, CARD), Ok(Some(5_000)));
}

#[test]
fn breaking_points_that_a_customer_does_not_have_pay_nothing() {
    let (_stage, _shop, mut till) = shop();
    let only = |customer: &str, held| Refusal::OnlyPoints {
        customer: customer.to_owned(),
        held,
        asked: 201,
    };
    assert_eq!(
        take(&mut till, "ticket T1-1\nsell lamp 1 201\npoints ada -201\n"),
        Err(only("ada", 200))
    );
    assert_eq!(
        take(&mut till, "ticket T1-2\nsell lamp 1 201\npoints ben -201\n"),
        Err(only("ben", 0))
    );
}

#[test]
fn breaking_a_ticket_one_cent_short_or_one_cent_over_is_refused() {
    let (_stage, _shop, mut till) = shop();
    let short = Refusal::DoesNotBalance { owed_cents: 1_999, paid_cents: 1_998 };
    assert_eq!(take(&mut till, "ticket T1-1\nsell lamp 1 1999\ncash 1998\n"), Err(short));
    let over = Refusal::DoesNotBalance { owed_cents: -1_999, paid_cents: -2_000 };
    assert_eq!(take(&mut till, "ticket T1-2\nreturn lamp 1 1999\nchange 2000\n"), Err(over));
}

#[test]
fn breaking_a_line_that_is_wrong_is_named_with_its_number() {
    let line = |text: &str| match Ticket::read(text) {
        Err(Refusal::Line(number, _)) => number,
        other => panic!("{text:?} gives {other:?}"),
    };
    assert_eq!(line("sell lamp 1 100\n"), 1);
    assert_eq!(line(""), 1);
    assert_eq!(line("ticket T 1\n"), 1);
    assert_eq!(line("ticket T1\nticket T2\n"), 2);
    assert_eq!(line("ticket T1\n\n# a note\nsteal lamp 1\n"), 4);
    assert_eq!(line("ticket T1\nsell lamp 0 100\n"), 2);
    assert_eq!(line("ticket T1\nsell lamp -1 100\n"), 2);
    assert_eq!(line("ticket T1\nsell lamp 1\n"), 2);
    assert_eq!(line("ticket T1\nsell lamp 1 100 100\n"), 2);
    assert_eq!(line("ticket T1\ncash 2100000000000001\n"), 2);
    assert_eq!(line("ticket T1\npoints ada 5\n"), 2);
}

#[test]
fn breaking_a_closing_that_was_changed_is_named_and_the_check_fails() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    close(&shop, &secret).unwrap();
    close(&shop, &secret).unwrap();
    let first = page_file(&shop.join(CLOSINGS), 1);
    let mut page = fs::read(&first).unwrap();
    let at = page.windows(5).position(|window| window == b"sold ").unwrap();
    page[at + 5] ^= 1;
    fs::write(&first, page).unwrap();
    let said = refusal_of(check(&shop, &public));
    assert!(
        said.starts_with("closing 1: BAD, it was changed, or was not signed by this key\n"),
        "{said}"
    );
}

/// A manager who removes one closing is seen by the day of the ledger. Who removes them all was not.
#[test]
fn breaking_a_shop_whose_closings_were_all_removed_is_not_a_new_shop() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    assert_eq!(check(&shop, &public).unwrap(), "no day is closed yet");
    close(&shop, &secret).unwrap();
    let removed = "the ledger is at day 2, and NOT ONE closing is here: they were removed";
    fs::remove_file(page_file(&shop.join(CLOSINGS), 1)).unwrap();
    assert_eq!(refusal_of(check(&shop, &public)), removed);
    fs::remove_dir_all(shop.join(CLOSINGS)).unwrap();
    assert_eq!(refusal_of(check(&shop, &public)), removed);
}

#[test]
fn breaking_a_shop_whose_name_has_a_wrong_letter_is_not_an_empty_one() {
    let stage = Stage::new("till-closing-wrong-name").unwrap();
    let (secret, public) = keys_of(&stage);
    let absent = stage.at("shpo");
    let there_is_nothing =
        format!("{}: nothing is kept here: is this the right folder?", absent.display());
    assert_eq!(refusal_of(check(&absent, &public)), there_is_nothing);
    assert_eq!(refusal_of(close(&absent, &secret)), there_is_nothing);
    let show = ["show".into(), absent.clone().into()];
    assert_eq!(refusal_of(run(&show)), there_is_nothing);
    assert!(!absent.exists());
}

#[test]
fn breaking_a_ledger_that_was_put_back_is_seen() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    copy_folder(&shop.join(LEDGER), &stage.at("before")).unwrap();
    take_tickets(&mut open(&shop).unwrap(), "ticket T1-1\nsell lamp 1 1999\ncash 1999\n").unwrap();
    close(&shop, &secret).unwrap();
    assert!(check(&shop, &public).is_ok());
    copy_folder(&stage.at("before"), &shop.join(LEDGER)).unwrap();
    let said = refusal_of(check(&shop, &public));
    assert!(said.ends_with("the ledger is NOT the one that closing 1 signed: a row was changed outside a ticket, or an older ledger was put back"), "{said}");
}

#[test]
fn breaking_a_key_that_the_disk_damaged_signs_nothing() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, _public) = keys_of(&stage);
    let mut key = fs::read(&secret).unwrap();
    key[3] ^= 1;
    fs::write(&secret, key).unwrap();
    assert!(close(&shop, &secret).is_err());
    assert!(!page_file(&shop.join(CLOSINGS), 1).exists());
    assert_eq!(open(&shop).unwrap().day().unwrap().number, 1);
}

#[test]
fn neutral_a_ticket_that_is_refused_changes_no_row() {
    let (_stage, _shop, mut till) = shop();
    let (before, day) = (rows(&till), till.day());
    // The first lines are good, the last one is not: nothing of the ticket stays.
    let ticket = format!(
        "ticket T1-1\nsell lamp 2 1999\ncard {CARD} 3998\npoints ada +39\nsell book 6 100\ncash 600\n"
    );
    assert!(matches!(take(&mut till, &ticket), Err(Refusal::NotEnoughStock { .. })));
    assert_eq!((rows(&till), till.day()), (before, day));
    assert_eq!(till.held(Kind::Ticket, "T1-1"), Ok(None));
}

#[test]
fn neutral_closing_a_day_changes_no_row() {
    let (_stage, _shop, mut till) = shop();
    let before = rows(&till);
    assert_eq!(till.next_day(), Ok(2));
    assert_eq!(rows(&till), before);
    assert_eq!(till.day(), Ok(Day { number: 2, ..Day::default() }));
}

#[test]
fn inverse_a_return_puts_back_what_a_sale_took() {
    let (_stage, _shop, mut till) = shop();
    take(&mut till, &format!("ticket T1-1\nsell lamp 2 1999\ncard {CARD} 3998\n")).unwrap();
    take(&mut till, &format!("ticket T1-2\nreturn lamp 2 1999\nload {CARD} 3998\n")).unwrap();
    assert_eq!(till.held(Kind::Stock, "lamp"), Ok(Some(10)));
    assert_eq!(till.held(Kind::Card, CARD), Ok(Some(5_000)));
    let day = till.day().unwrap();
    assert_eq!(day.sold_cents - day.returned_cents, 5_000 + 3_998);
}

#[test]
fn derived_the_same_tickets_in_another_order_sign_the_same_rows() {
    let (_first_stage, _first_shop, mut first) = shop();
    let (_second_stage, _second_shop, mut second) = shop();
    let lamp = "ticket T1-1\nsell lamp 1 1999\ncash 1999\n";
    let book = "ticket T2-1\nsell book 1 1500\ncash 1500\npoints ada +15\n";
    for ticket in [lamp, book] {
        take(&mut first, ticket).unwrap();
    }
    for ticket in [book, lamp] {
        take(&mut second, ticket).unwrap();
    }
    assert_eq!(first.closing(), second.closing());
    take(&mut second, "ticket T2-2\nsell book 1 1500\ncash 1500\n").unwrap();
    assert_ne!(rows(&first), rows(&second));
}

#[test]
fn derived_a_day_signed_twice_after_a_power_cut_is_still_good() {
    let (stage, shop, till) = shop();
    let (secret, public) = keys_of(&stage);
    // The page is written, and the power goes before the next day is open.
    let secret_key = keys::read_secret_key(&secret, keys::structure_of_keys().unwrap()).unwrap();
    Binder::open(&shop.join(CLOSINGS), OWNER)
        .unwrap()
        .add(till.closing().unwrap().as_bytes(), &secret_key)
        .unwrap();
    drop(till);
    take_tickets(&mut open(&shop).unwrap(), "ticket T1-9\nsell lamp 1 1999\ncash 1999\n").unwrap();
    close(&shop, &secret).unwrap();
    let checked = check(&shop, &public).unwrap();
    assert!(checked.starts_with("closing 1: day 1, 2 tickets, 5000 cents sold\nclosing 2: day 1, 3 tickets, 6999 cents sold\n"), "{checked}");
    assert!(checked.contains("the ledger is as closing 2 signed it"), "{checked}");
}

#[test]
fn breaking_a_day_that_comes_back_after_a_later_one_is_refused() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    close(&shop, &secret).unwrap();
    close(&shop, &secret).unwrap();
    // Whoever has the key signs the first day once more, with another total.
    let secret_key = keys::read_secret_key(&secret, keys::structure_of_keys().unwrap()).unwrap();
    let again = b"day 1\ntickets 1\nsold 100\nreturned 0\ntickets-known 1\nrows 00\n";
    Binder::open(&shop.join(CLOSINGS), OWNER).unwrap().add(again, &secret_key).unwrap();
    let said = refusal_of(check(&shop, &public));
    assert!(said.ends_with("closing 3: BAD, it closes day 1, after day 2 was closed"), "{said}");
}

#[test]
fn neutral_a_day_that_is_signed_and_still_open_is_as_it_was_signed() {
    let (stage, shop, till) = shop();
    let (secret, public) = keys_of(&stage);
    let secret_key = keys::read_secret_key(&secret, keys::structure_of_keys().unwrap()).unwrap();
    let mut binder = Binder::open(&shop.join(CLOSINGS), OWNER).unwrap();
    binder.add(till.closing().unwrap().as_bytes(), &secret_key).unwrap();
    drop((till, binder));
    let said = check(&shop, &public).unwrap();
    assert!(said.contains("\nthe ledger is as closing 1 signed it\n"), "{said}");
    take_tickets(&mut open(&shop).unwrap(), "ticket T1-9\nsell lamp 1 1999\ncash 1999\n").unwrap();
    let said = check(&shop, &public).unwrap();
    assert!(said.contains("\n1 ticket since closing 1: "), "{said}");
}

#[test]
fn breaking_the_last_closing_taken_away_is_seen_by_the_day_of_the_ledger() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    for _ in 0..3 {
        close(&shop, &secret).unwrap();
    }
    fs::remove_file(page_file(&shop.join(CLOSINGS), 3)).unwrap();
    let said = refusal_of(check(&shop, &public));
    assert!(said.ends_with(NOT_AS_SIGNED), "{said}");
}

#[test]
fn breaking_the_ledger_of_another_shop_is_seen_even_with_tickets_since() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    close(&shop, &secret).unwrap();
    close(&shop, &secret).unwrap();
    // The next day is open there too, with a ticket: only the tickets that it has known are too few.
    let other = stage.at("other");
    let mut till = open(&other).unwrap();
    till.next_day().unwrap();
    till.next_day().unwrap();
    take(&mut till, DELIVERY).unwrap();
    drop(till);
    copy_folder(&other.join(LEDGER), &shop.join(LEDGER)).unwrap();
    let said = refusal_of(check(&shop, &public));
    assert!(said.ends_with(NOT_AS_SIGNED), "{said}");
}

const NOT_AS_SIGNED: &str = "the ledger is NOT the one that closing 2 signed: a row was changed outside a ticket, or an older ledger was put back";

#[test]
fn breaking_an_older_ledger_whose_day_was_busier_is_seen() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    let busy =
        "ticket T1-1\nsell lamp 1 1999\ncash 1999\n---\nticket T1-2\nsell lamp 1 1999\ncash 1999\n";
    take_tickets(&mut open(&shop).unwrap(), busy).unwrap();
    copy_folder(&shop.join(LEDGER), &stage.at("first evening")).unwrap();
    close(&shop, &secret).unwrap();
    take_tickets(&mut open(&shop).unwrap(), "ticket T2-1\nsell book 1 1500\ncash 1500\n").unwrap();
    close(&shop, &secret).unwrap();
    // Four tickets in its day, when the last closing signed one: it is not "three tickets since".
    copy_folder(&stage.at("first evening"), &shop.join(LEDGER)).unwrap();
    let said = refusal_of(check(&shop, &public));
    assert!(said.ends_with(NOT_AS_SIGNED), "{said}");
}

#[test]
fn breaking_a_ledger_with_as_many_tickets_and_another_stock_is_seen() {
    let (stage, shop, till) = shop();
    drop(till);
    let (secret, public) = keys_of(&stage);
    take_tickets(&mut open(&shop).unwrap(), "ticket T1-1\nsell lamp 1 1999\ncash 1999\n").unwrap();
    close(&shop, &secret).unwrap();
    close(&shop, &secret).unwrap();
    assert!(check(&shop, &public).is_ok());
    // The same days and the same tickets by their numbers, and one lamp more on the shelf.
    let other = stage.at("other");
    let mut till = open(&other).unwrap();
    take(&mut till, DELIVERY).unwrap();
    take(&mut till, &format!("ticket R-2\nload {CARD} 5000\ncash 5000\npoints ada +200\n"))
        .unwrap();
    take(&mut till, "ticket T1-1\nreturn lamp 1 1999\nchange 1999\n").unwrap();
    till.next_day().unwrap();
    till.next_day().unwrap();
    drop(till);
    copy_folder(&other.join(LEDGER), &shop.join(LEDGER)).unwrap();
    let said = refusal_of(check(&shop, &public));
    assert!(said.ends_with(NOT_AS_SIGNED), "{said}");
}

/// A script saw a success, and the ticket was refused.
#[test]
fn breaking_a_ticket_that_is_refused_makes_the_command_fail() {
    let stage = Stage::new("till-closing-refused").unwrap();
    let words = |file: &str, tickets: &str| {
        fs::write(stage.at(file), tickets).unwrap();
        ["take".into(), stage.at("shop").into_os_string(), stage.at(file).into_os_string()]
    };
    let good = "ticket R-1\nreceive lamp 1\n";
    assert!(run(&words("good", good)).is_ok());
    assert!(run(&words("good", good)).is_ok(), "sent again, it has what it wanted");
    let error =
        run(&words("cut", "ticket T-0\nsell lamp 1 1999\ncash 1999")).unwrap_err().to_string();
    assert!(
        error.ends_with("the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line"),
        "{error}"
    );
    let two = "ticket T-1\nsell lamp 2 1999\ncash 3998\nticket T-2\nsell lamp 1 1999\ncash 1999\n";
    let two = two.replace("ticket T-2", &format!("{BETWEEN_TICKETS}\nticket T-2"));
    let error = run(&words("two", &two)).unwrap_err().to_string();
    assert_eq!(error, "1 ticket refused");
}

#[test]
fn derived_a_row_that_holds_another_number_gives_another_fingerprint() {
    let (_first_stage, _first_shop, mut first) = shop();
    let (_second_stage, _second_shop, mut second) = shop();
    take(&mut first, "ticket T1-1\nsell lamp 1 1999\ncash 1999\n").unwrap();
    take(&mut second, "ticket T1-1\nsell lamp 2 1999\ncash 3998\n").unwrap();
    assert_ne!(rows(&first), rows(&second));
}
