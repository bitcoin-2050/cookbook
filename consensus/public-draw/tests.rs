use std::collections::BTreeSet;

use bitcoin2050_consensus::{ChainParameters, UnixTimeSeconds, check_proof_of_work};
use bitcoin2050_primitives::{BlockHeader, Hash256, Sha256, hex};

use super::*;

const NOW: UnixTimeSeconds = UnixTimeSeconds::new(1_900_000_000);

fn headers() -> Vec<BlockHeader> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    read_headers(&folder.join("../sample/headers.hex")).unwrap()
}

fn chain() -> CheckedChain {
    CheckedChain::check_whole(headers(), &ChainParameters::REGTEST, NOW).unwrap()
}

fn block(height: usize) -> BlockHash {
    chain().hash_at(height).unwrap()
}

/// As many entrants as asked, called by their number.
fn entrants(count: usize) -> Entrants {
    let names: Vec<String> = (1..=count).map(|number| number.to_string()).collect();
    Entrants::read(&names.join("\n")).unwrap()
}

#[test]
fn passing_as_many_winners_as_asked_are_drawn_among_the_entrants() {
    let entrants = entrants(500);
    let winners = draw(&block(110), &entrants, 20).unwrap();
    let different: BTreeSet<_> = winners.iter().collect();
    assert_eq!(different.len(), 20);
    assert!(winners.iter().all(|name| entrants.names.iter().any(|known| known == name)));
}

#[test]
fn breaking_a_block_that_can_still_be_replaced_is_not_drawn_from() {
    let chain = chain();
    assert_eq!(block_of_the_draw(&chain, 116).unwrap(), block(116));
    for height in [117, 122, 5_000] {
        let wanted = height + 6;
        assert_eq!(
            block_of_the_draw(&chain, height).unwrap_err(),
            format!("too early: wait for block {wanted}, the last one here is 122")
        );
    }
    assert!(block_of_the_draw(&chain, usize::MAX).unwrap_err().starts_with("too early: "));
    let two = entrants(2);
    assert_eq!(draw(&block(110), &two, 3).unwrap_err(), "2 entrants cannot give 3 winners");
    assert_eq!(draw(&block(110), &two, 0).unwrap_err(), "2 entrants cannot give 0 winners");
}

/// Who wants a friend to win makes a few headers of the test network signet, which take seconds, and chooses the block of the draw. Every
/// rule is followed, and the work of the real chain is missing.
#[test]
fn breaking_a_short_chain_made_for_the_draw_is_refused() {
    let first = BlockHeader {
        version: 1,
        previous_block_hash: BlockHash::from_hash(Hash256::ZERO),
        merkle_root: "4a5e1e4baab89f3a32518a88c31bc87f618f76673e2cc77ab2127b7afdeda33b"
            .parse()
            .unwrap(),
        time: 1_598_918_400,
        bits: 0x1e03_77ae,
        nonce: 52_613_770,
    };
    let previous_block_hash = first.block_hash();
    let mut made = BlockHeader { version: 4, previous_block_hash, time: first.time + 600, ..first };
    while check_proof_of_work(&made, ChainParameters::SIGNET.consensus()) != Ok(()) {
        made.nonce += 1;
    }
    let false_chain = vec![first, made];
    assert!(CheckedChain::check(false_chain.clone(), &ChainParameters::SIGNET, NOW).is_ok());
    let refusal =
        CheckedChain::check_whole(false_chain, &ChainParameters::SIGNET, NOW).unwrap_err();
    assert_eq!(refusal, "these headers are not the whole chain, or not the real one");
}

#[test]
fn breaking_a_header_changed_for_the_draw_is_refused() {
    let mut changed = headers();
    changed[110].merkle_root = changed[109].merkle_root;
    let error = CheckedChain::check(changed, &ChainParameters::REGTEST, NOW).unwrap_err();
    assert!(error.starts_with("header 110: its hash a30e7435"), "{error}");
    assert!(error.ends_with("of its difficulty 0x207fffff: the work was not done"), "{error}");
}

/// A name added, taken out or moved after the announcement: the fingerprint is another one.
#[test]
fn breaking_a_list_changed_after_the_announcement_has_another_fingerprint() {
    let announced = Entrants::read("Ana\nBoris\nChloe").unwrap().fingerprint;
    for changed in
        ["Ana\nBoris\nChloe\nDaniel", "Ana\nBoris", "Boris\nAna\nChloe", "Ana\nBoris\nChloé"]
    {
        assert_ne!(Entrants::read(changed).unwrap().fingerprint, announced, "{changed}");
    }
    let refusal = Entrants::read("\n \n").unwrap_err();
    assert_eq!(refusal, "nobody is on this list");
}

/// Only the list was in the fingerprint. An organizer who "forgets" to say how many win, or in which block, chose it once the winners were known.
#[test]
fn breaking_a_number_of_winners_or_a_block_chosen_later_is_refused() {
    let twenty = entrants(20);
    let announced = Announcement::new(&twenty, 110, 3).unwrap();
    let changed = [
        Announcement::new(&twenty, 110, 4),
        Announcement::new(&twenty, 111, 3),
        Announcement::new(&entrants(21), 110, 3),
        Announcement::new(&Entrants::read("Ana\nBoris\nChloe").unwrap(), 110, 3),
    ];
    for changed in changed.map(Result::unwrap) {
        let refusal = changed.check(&announced.fingerprint()).unwrap_err();
        let expected = format!(
            "this is not what was announced. Now it is `{changed}`, whose fingerprint is {}",
            changed.fingerprint()
        );
        assert_eq!(refusal, expected);
    }
    assert_eq!(announced.check(&announced.fingerprint()), Ok(()));
    // Not on the day of the draw, in front of everybody.
    let refusal = Announcement::new(&twenty, 110, 21).unwrap_err();
    assert_eq!(refusal, "20 entrants cannot give 21 winners");
}

/// What anybody computes by hand, with the line of Python that the page gives.
#[test]
fn derived_an_announcement_is_the_hash_of_its_words() {
    let three = Entrants::read("Ana\nBoris\nChloe").unwrap();
    let announced = Announcement::new(&three, 983_000, 2).unwrap();
    let words = "block 983000, winners 2, entrants 3, list b570e5d73b487f5141df1b19a51131f98e460b66244d9724747efe0a9dd6c6db";
    assert_eq!(announced.to_string(), words);
    assert_eq!(announced.fingerprint(), hex::encode(&Sha256::digest(words.as_bytes())));
}

fn assert_twice(first: &str, second: &str) {
    let refusal = Entrants::read(&format!("{first}\nBoris\n\n{second}\n")).unwrap_err();
    let words = format!(
        "somebody is on the list twice, or two people whom nobody can tell apart: {first}, number 1, and {second}, number 3"
    );
    assert_eq!(refusal, words, "{second:?}");
}

/// The same person with two tickets, in ways that nobody sees in a list of two hundred names.
#[test]
fn breaking_a_name_that_is_there_twice_is_refused_however_it_is_written() {
    for (first, second) in [
        ("Ana", "Ana"),
        ("José", "Jose\u{301}"),
        ("Jose\u{301}", "JOSÉ"),
        ("Ana Maria", "ana  maria"),
        ("Ana Maria", "Ana\u{a0}Maria"),
        ("Ana", "A\u{200b}na"),
        ("Ana", "\u{ff21}na"), // a wide letter, of a Japanese keyboard
    ] {
        assert_twice(first, second);
    }
    // Letters that show nothing, and those that a social network makes bold, penned or in circles.
    for unseen in [
        '\u{34f}',
        '\u{61c}',
        '\u{180e}',
        '\u{202c}',
        '\u{202e}',
        '\u{2062}',
        '\u{2066}',
        '\u{2800}',
        '\u{3164}',
        '\u{fe0f}',
        '\u{ffa0}',
        '\u{e0020}',
        '\u{7}',
    ] {
        for second in [format!("Ana{unseen}"), format!("{unseen}Ana"), format!("A{unseen}na")] {
            assert_twice("Ana", &second);
        }
    }
    for (first, second) in [
        ("Ana", "𝐀na"),
        ("Ana", "𝘈na"),
        ("ANA", "ⓐⓝⓐ"),
        ("Hans", "ℌans"),
        ("José", "𝒥𝑜𝓈𝑒\u{301}"),
        ("Strauß", "STRAUSS"),
        ("Σωκράτης", "ΣΩΚΡΆΤΗΣ"),
    ] {
        assert_twice(first, second);
    }
    let refusal = Entrants::read("Ana\n\u{200b}\nBoris").unwrap_err();
    assert_eq!(refusal, "nobody can read the name number 2: it has no letter");
    // These are four people.
    assert_eq!(Entrants::read("José\nJose\nJosé B\nJosè").unwrap().names.len(), 4);
}

/// The first letter of `Аna` is the one of a Russian keyboard, or of a Greek one: it looks the same.
#[test]
fn breaking_letters_of_two_alphabets_in_a_word_are_refused() {
    for (name, alphabets) in [
        ("Аna", "Cyrillic and Latin"),
        ("Αna", "Greek and Latin"),
        ("Á\u{43d}\u{430}", "Latin and Cyrillic"),
        ("Maria Аna", "Cyrillic and Latin"),
        ("Jean-Рaul", "Cyrillic and Latin"),
        ("Iνan", "Latin and Greek"),
        ("Tսan", "Latin and Armenian"),
        ("Ꭺna", "Cherokee and Latin"),
    ] {
        let refusal = Entrants::read(&format!("Ben\n{name}")).unwrap_err();
        let words = format!(
            "{name}, number 2, has {alphabets} letters in one word: type it again in one alphabet"
        );
        assert_eq!(refusal, words);
    }
    // Whole words of another alphabet, that look like one of ours.
    for (ours, theirs) in
        [("Coco", "Сосо"), ("Jessica", "Јеѕѕіса"), ("TOMA", "Тома"), ("Kim", "Κιμ")]
    {
        assert_twice(ours, theirs);
    }
}

/// True names, of everywhere: each of them is taken, beside the others.
#[test]
fn neutral_the_names_of_the_world_are_all_taken() {
    let names = [
        "Сосо",
        "Анна-Мария",
        "Наталья О’Брайен",
        "Анна Smith",
        "Ивана",
        "Ivana",
        "Ελένη",
        "Νίκος Παπαδόπουλος",
        "Eleni",
        "Արամ",
        "ნინო",
        "محمد",
        "می\u{200c}خواهم",
        "שרה",
        "राम",
        "山田太郎",
        "山田 Taro",
        "김민준",
        "Nguyễn Thị Ánh",
        "Łukasz",
        "Ægir Þórsson",
        "Yasin",
        "Işık",
        "Đặng",
        "Mɛnsa",
        "Ŋũgĩ",
        "Zoë",
        "Zoé",
        "Zoe",
        "Ana, of the bakery",
        "Ana 2",
        "Ana",
        "Team Ω",
        "R2-D2",
        "👩\u{200d}🚀 Mei",
    ];
    assert_eq!(Entrants::read(&names.join("\n")).unwrap().names, names);
}

/// Windows, an old Mac and some spreadsheets end their lines in three ways, and Notepad puts a mark before the first name.
#[test]
fn neutral_the_ends_of_the_lines_are_not_part_of_the_list() {
    let list = Entrants::read("Ana\nBoris\nChloe").unwrap();
    assert_eq!(Entrants::read("Ana\r\nBoris\r\n\r\nChloe  \r\n").unwrap(), list);
    assert_eq!(Entrants::read("Ana\rBoris\rChloe\r").unwrap(), list);
    assert_eq!(Entrants::read("\u{feff}Ana\nBoris\nChloe\n").unwrap(), list);
    // As Python computes it, with the line of the page.
    assert_eq!(
        list.fingerprint,
        "b570e5d73b487f5141df1b19a51131f98e460b66244d9724747efe0a9dd6c6db"
    );
}

/// A list that comes out of an old program ends its names with a character that nobody sees. Python takes it for a space, and the line of the page gave another
/// fingerprint than this program: the organizer was accused of a change.
#[test]
fn breaking_a_separator_that_nobody_sees_is_refused_with_its_place() {
    for (unseen, code) in [('\u{1c}', "001C"), ('\u{1d}', "001D"), ('\u{1f}', "001F")] {
        for name in [format!("Ben{unseen}"), format!("{unseen}Ben"), format!("B{unseen}en")] {
            let refusal = Entrants::read(&format!("Ana\n{name}\nEve\n")).unwrap_err();
            let why = "has a character that nobody sees";
            assert_eq!(refusal, format!("the name number 2 {why}, U+{code}: type it again"));
        }
    }
}

/// Around a name, Python and this program take the same characters for spaces: those of Unicode, all of them.
#[test]
fn derived_what_is_left_out_around_a_name_is_what_python_leaves_out() {
    let spaces_of_python = [
        0x9..=0xd,
        0x1c..=0x20,
        0x85..=0x85,
        0xa0..=0xa0,
        0x1680..=0x1680,
        0x2000..=0x200a,
        0x2028..=0x2029,
        0x202f..=0x202f,
        0x205f..=0x205f,
        0x3000..=0x3000,
    ];
    for letter in char::MIN..=char::MAX {
        let is_space = spaces_of_python.iter().any(|range| range.contains(&u32::from(letter)));
        let is_refused = ('\u{1c}'..='\u{1f}').contains(&letter);
        assert_eq!(letter.is_whitespace() || is_refused, is_space, "{letter:?}");
    }
}

/// Typed again from a poster, in capitals. What is no fingerprint at all does not accuse the list.
#[test]
fn neutral_a_fingerprint_in_capitals_is_the_same() {
    let fingerprint = entrants(20).fingerprint;
    assert_eq!(fingerprint_in(&fingerprint.to_uppercase()), Ok(fingerprint.clone()));
    for text in ["", "20", &fingerprint[1..], &format!("{}g", &fingerprint[1..])] {
        let words = format!("`{text}` is not a fingerprint: it has 64 letters and digits");
        assert_eq!(fingerprint_in(text), Err(words));
    }
}

#[test]
fn neutral_the_blocks_that_come_later_change_no_winner() {
    let mut shorter = headers();
    shorter.truncate(117);
    let shorter = CheckedChain::check_whole(shorter, &ChainParameters::REGTEST, NOW).unwrap();
    assert_eq!(block_of_the_draw(&shorter, 110), block_of_the_draw(&chain(), 110));
}

#[test]
fn inverse_more_winners_keep_the_first_ones_in_their_places() {
    let entrants = entrants(500);
    let three = draw(&block(110), &entrants, 3).unwrap();
    assert_eq!(draw(&block(110), &entrants, 10).unwrap()[..3], three);
    assert_eq!(draw(&block(110), &entrants, 500).unwrap().len(), 500);
    assert_ne!(draw(&block(111), &entrants, 3).unwrap(), three);
}

/// What anybody computes by hand, with the two lines of Python that the page gives.
#[test]
fn derived_a_ticket_is_the_hash_of_the_text_that_the_page_says() {
    let entrants = entrants(4);
    let mut tickets: Vec<(String, usize)> = (1..=4)
        .map(|line| {
            let text = format!("{} {line}", block(110));
            (hex::encode(Hash256::double_sha256(text.as_bytes()).as_bytes()), line)
        })
        .collect();
    tickets.sort();
    let expected: Vec<String> = tickets.iter().map(|(_, line)| line.to_string()).collect();
    assert_eq!(draw(&block(110), &entrants, 4).unwrap(), expected);
}

/// Over all the blocks of the sample, nobody is drawn much more than another.
#[test]
fn derived_everybody_has_the_same_chance() {
    let (chain, five) = (chain(), entrants(5));
    let mut wins = [0; 5];
    for height in 0..=chain.height() {
        let winner = draw(&chain.hash_at(height).unwrap(), &five, 1).unwrap()[0];
        wins[winner.parse::<usize>().unwrap() - 1] += 1;
    }
    assert_eq!(wins.iter().sum::<u32>(), 123);
    assert!(wins.iter().all(|count| (12..=38).contains(count)), "{wins:?}");
}
