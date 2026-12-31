use super::*;

const LINE: &str = "2026-07-14T10:05:09Z GET /cart 500 1200 ms";

fn picks(rule: &str, line: &str) -> Result<bool, String> {
    read_rule(rule)?.picks(&fields_of(line).unwrap())
}

fn printed(rule: &str, log: &[u8]) -> String {
    let mut output = Vec::new();
    pick(&read_rule(rule).unwrap(), log, &mut output).unwrap();
    String::from_utf8(output).unwrap()
}

#[test]
fn passing_a_rule_reads_numbers_and_texts() {
    for (rule, expected) in [
        ("status 500 NUMEQUAL", true),
        ("status 400 500 WITHIN", false),
        ("status 500 NUMEQUAL ms 1000 GREATERTHAN BOOLAND", true),
        ("path \"/cart\" EQUAL", true),
        ("path \"/my cart\" EQUAL", false),
        ("hour 12 LESSTHAN day \"2026-07-14\" EQUAL BOOLAND", true),
        ("method \"POST\" EQUAL ms 5000 GREATERTHAN BOOLOR", false),
        ("method \"GET\" EQUAL IF ms 1000 GREATERTHAN ELSE 0 ENDIF", true),
        ("ms -1 GREATERTHAN", true),
    ] {
        assert_eq!(picks(rule, LINE), Ok(expected), "{rule}");
    }
}

#[test]
fn breaking_a_rule_that_means_nothing_says_why() {
    let fields =
        "the fields are day, hour, method, path, status, ms, failed, and a text is in quotes";
    let whole = "a number is whole, two billion at most: count in cents, for example";
    let nothing = "this rule cannot be run: an operation has nothing to work on";
    let text = "this rule cannot be run: a text, or a number above two billion, stands where a number is wanted";
    let two =
        "this rule cannot be run: it has more than one answer: join them with BOOLAND, or BOOLOR";
    let unbalanced = "this rule cannot be run: an IF without its ENDIF, or the other way round";
    for (rule, words) in [
        (
            "status CHECKSIG",
            format!("CHECKSIG: a rule has no such operation. If you meant a field, {fields}"),
        ),
        ("ms 2 MUL", format!("MUL: a rule has no such operation. If you meant a field, {fields}")),
        ("price 3 ADD", format!("price: {fields}")),
        ("status 500 numequal", "numequal: write it in capitals, NUMEQUAL".to_owned()),
        ("ms 1.5 GREATERTHAN", format!("1.5: {whole}")),
        ("ms 99999999999999999999 GREATERTHAN", format!("99999999999999999999: {whole}")),
        ("path /cart EQUAL", format!("/cart: {fields}")),
        ("path \"/cart EQUAL", "a text has no quote at its end".to_owned()),
        ("status \"500\" EQUAL", "\"500\": status is a number, written without quotes".to_owned()),
        ("path 12 EQUAL", "12: path is a text, write it in quotes".to_owned()),
        ("12 path EQUAL", "12: path is a text, write it in quotes".to_owned()),
        // The most common mistake: one BOOLAND forgotten, and the first condition would count for nothing.
        ("path \"/login\" EQUAL status 500 NUMEQUAL", two.to_owned()),
        ("status 500", two.to_owned()),
        ("ms 2147483647 ADD 1 GREATERTHAN", text.to_owned()),
        ("ms 2147483648 LESSTHAN", "2147483648: too large a number".to_owned()),
        ("ms -9223372036854775808 LESSTHAN", "-9223372036854775808: too large a number".to_owned()),
        ("  ", "this rule is empty".to_owned()),
        ("ADD", nothing.to_owned()),
        ("path 3 ADD", text.to_owned()),
        ("method 3 GREATERTHAN", text.to_owned()),
        ("status IF", unbalanced.to_owned()),
    ] {
        assert_eq!(read_rule(rule).err(), Some(words), "{rule}");
    }
}

/// The door of a freezer is open, or it is not: nobody has to write `open 1 NUMEQUAL`.
#[test]
fn passing_a_field_may_be_a_yes_or_a_no() {
    assert_eq!(picks("failed", LINE), Ok(true));
    assert_eq!(picks("failed NOT", LINE), Ok(false));
    let freezer = |open| [("open", Value::YesOrNo(open)), ("tenths", Value::Number(-120))];
    let rule = Rule::read("open tenths -150 GREATERTHAN BOOLAND", &freezer(false)).unwrap();
    assert_eq!(rule.picks(&freezer(true)), Ok(true));
    assert_eq!(rule.picks(&freezer(false)), Ok(false));
    // A field of a customer may have the name of an operation, in small letters.
    let sizes = [("size", Value::Number(3))];
    let rule = Rule::read("size 3 NUMEQUAL", &sizes).unwrap();
    assert_eq!(rule.picks(&sizes), Ok(true));
}

/// A zip code, a telephone: digits, and a text.
/// The rule was tried with the values of the example: one entry with a very large number, given as the example, refused a rule that is right.
#[test]
fn neutral_the_values_of_the_example_do_not_matter() {
    let rule = "one other SUB ABS 5 GREATERTHAN note \"\" EQUAL NOT BOOLAND";
    let long_note = "x".repeat(600);
    for example in [
        [
            ("one", Value::Number(-2_000_000_000)),
            ("other", Value::Number(2_000_000_000)),
            ("note", Value::Text("")),
        ],
        [
            ("one", Value::Number(i64::MAX)),
            ("other", Value::Number(0)),
            ("note", Value::Text(&long_note)),
        ],
    ] {
        let rule = Rule::read(rule, &example).unwrap();
        let apart = [
            ("one", Value::Number(215)),
            ("other", Value::Number(221)),
            ("note", Value::Text("two sensors")),
        ];
        assert_eq!(rule.picks(&apart), Ok(true));
    }
    // What is too large whatever the entry is stays a mistake of the rule.
    let too_large = "one 2147483647 ADD 2147483647 ADD 1 ADD 5 GREATERTHAN";
    let error = Rule::read(too_large, &[("one", Value::Number(1))]).err().unwrap();
    let expected = "this rule cannot be run: a text, or a number above two billion, stands where a number is wanted";
    assert_eq!(error, expected);
}

/// The names come from the first line of a table that somebody sends: they had to be written in the program.
#[test]
fn passing_the_fields_may_be_read_from_a_file() {
    let table = "station,wind,rain\nBrest,87,12\nNice,14,0\n".to_owned();
    let mut lines = table.lines().map(|line| line.split(',').collect::<Vec<_>>());
    let titles = lines.next().unwrap();
    let entries: Vec<Vec<(&str, Value)>> = lines
        .map(|cells| {
            let value = |cell: &str| cell.parse().map_or(Value::Text(""), Value::Number);
            titles.iter().zip(cells).map(|(title, cell)| (*title, value(cell))).collect()
        })
        .collect();
    let rule = Rule::read("wind 80 GREATERTHAN rain 0 GREATERTHAN BOOLAND", &entries[0]).unwrap();
    let picked: Vec<bool> = entries.iter().map(|entry| rule.picks(entry).unwrap()).collect();
    assert_eq!(picked, [true, false]);
}

/// The limits that the page gives for a control room.
#[test]
fn passing_a_rule_watches_a_measure() {
    let page = include_str!("../README.md");
    let fields = |pressure, left, right| {
        [
            ("pressure", Value::Number(pressure)),
            ("left", Value::Number(left)),
            ("right", Value::Number(right)),
        ]
    };
    for (rule, calm, alarm) in [
        ("pressure 900 GREATERTHAN", fields(900, 0, 0), fields(901, 0, 0)),
        ("pressure 100 900 WITHIN NOT", fields(100, 0, 0), fields(99, 0, 0)),
        ("left right SUB ABS 5 GREATERTHAN", fields(0, 215, 220), fields(0, 215, 221)),
    ] {
        assert!(page.contains(&format!("`{rule}`")), "{rule}");
        let rule = Rule::read(rule, &calm).unwrap();
        assert_eq!((rule.picks(&calm), rule.picks(&alarm)), (Ok(false), Ok(true)));
    }
}

#[test]
fn passing_a_text_may_be_made_of_digits() {
    let order = |zip| [("zip", Value::Text(zip)), ("cents", Value::Number(1_200))];
    let rule = Rule::read("zip \"75001\" EQUAL cents 1000 GREATERTHAN BOOLAND", &order("33000"));
    let rule = rule.unwrap();
    assert_eq!(rule.picks(&order("75001")), Ok(true));
    assert_eq!(rule.picks(&order("75002")), Ok(false));
}

/// A mistake in a branch that few lines take: it is said when the rule is written, and not at three in the morning.
#[test]
fn breaking_a_mistake_in_any_branch_is_said_at_once() {
    let nothing = "this rule cannot be run: an operation has nothing to work on";
    for rule in [
        "status 500 NUMEQUAL IF ADD ELSE 0 ENDIF",
        "status 500 NUMEQUAL IF 1 ELSE ADD ENDIF",
        "status 500 NUMEQUAL NOTIF ADD ELSE 0 ENDIF",
        "status 500 NUMEQUAL IF ms 1 NUMEQUAL IF ADD ELSE 1 ENDIF ELSE 0 ENDIF",
    ] {
        assert_eq!(read_rule(rule).err().as_deref(), Some(nothing), "{rule}");
    }
    let nine = "1 IF ".repeat(9) + "1 " + &"ENDIF ".repeat(9);
    let words = "this rule has 9 conditions, 8 at most";
    assert_eq!(read_rule(&nine).err().as_deref(), Some(words));
}

/// A VERIFY stops the entries that are not wanted. What comes after it is read all the same, and an answer must be left.
#[test]
fn breaking_a_mistake_behind_a_verify_is_said_at_once() {
    let nothing = "this rule cannot be run: an operation has nothing to work on";
    let no_answer = "this rule cannot be run: it leaves no answer: a VERIFY or a DROP takes one away, and an IF without its ELSE has none for a no";
    let unbalanced = "this rule cannot be run: an IF without its ENDIF, or the other way round";
    for (rule, words) in [
        ("status 500 NUMEQUAL VERIFY ADD", nothing),
        ("status 500 NUMEQUAL VERIFY", no_answer),
        ("status 500 NUMEQUAL DROP", no_answer),
        ("status 0 NUMEQUAL IF 1 ENDIF", no_answer),
        ("status 500 NUMEQUAL VERIFY ADD ADD ENDIF", unbalanced),
        ("0 VERIFY ADD", nothing),
    ] {
        assert_eq!(read_rule(rule).err().as_deref(), Some(words), "{rule}");
    }
    let expected = Ok(true);
    assert_eq!(picks("status 500 NUMEQUAL VERIFY ms 1000 GREATERTHAN", LINE), expected);
}

/// `FR` would be 21,062 for a script: a comparison of a text with a number would pick every visitor, or none.
#[test]
fn breaking_a_short_text_is_not_taken_for_a_number() {
    let visitor = |country| [("country", Value::Text(country)), ("cents", Value::Number(1_200))];
    let text = "this rule cannot be run: a text, or a number above two billion, stands where a number is wanted";
    for (rule, words) in [
        ("country 500 GREATERTHAN", text),
        ("country \"FR\" NUMEQUAL", text),
        ("country ABS 0 GREATERTHAN", text),
        ("cents \"500\" NUMEQUAL", "\"500\": cents is a number, written without quotes"),
        ("country cents EQUAL", "this rule cannot be run: a number is never equal to a text"),
        (
            "country NOT",
            "this rule cannot be run: NOT wants a yes or a no: compare what comes before it",
        ),
        (
            "cents SIZE 2 LESSTHAN",
            "this rule cannot be run: SIZE measures a text, and not a number",
        ),
    ] {
        // Whatever the example is.
        for example in ["FR", "", "a country of many letters"] {
            assert_eq!(Rule::read(rule, &visitor(example)).err().as_deref(), Some(words), "{rule}");
        }
    }
    let rule = Rule::read("country \"FR\" EQUAL", &visitor("BE")).unwrap();
    assert_eq!([rule.picks(&visitor("FR")), rule.picks(&visitor("ES"))], [Ok(true), Ok(false)]);
}

/// What is left at the end is not an answer: the sentence says how to make it one.
#[test]
fn breaking_a_rule_that_ends_without_a_yes_or_a_no_is_refused() {
    let behind =
        "it leaves a text behind: SIZE keeps the text that it measures, write SIZE SWAP DROP";
    let no_answer = "it ends with a number or a text, and not with a yes or a no: compare it";
    let not_compared = "BOOLAND wants a yes or a no: compare what comes before it";
    for (rule, words) in [
        ("path SIZE 10 GREATERTHAN", behind),
        ("ms", no_answer),
        ("path", no_answer),
        // `500 NUMEQUAL` was forgotten, and each status is a yes.
        ("path \"/login\" EQUAL status BOOLAND", not_compared),
    ] {
        assert_eq!(
            read_rule(rule).err(),
            Some(format!("this rule cannot be run: {words}")),
            "{rule}"
        );
    }
    assert_eq!(picks("path SIZE SWAP DROP 5 NUMEQUAL", LINE), Ok(true));
}

/// The fields of another list, in the place of those that the rule was read with.
#[test]
fn breaking_an_entry_with_other_fields_is_not_judged() {
    let rule = Rule::read("cents 5 GREATERTHAN", &[("cents", Value::Number(1))]).unwrap();
    let words = Err("cents is not where it was".to_owned());
    for entry in [("age", Value::Number(9)), ("cents", Value::Text("99"))] {
        assert_eq!(rule.picks(&[entry]), words);
    }
    assert_eq!(rule.picks(&[]), words);
}

#[test]
fn neutral_a_rule_of_201_operations_is_not_too_long() {
    let rule = |count| format!("1 {}", "NOT ".repeat(count));
    assert_eq!(picks(&rule(200), LINE), Ok(true));
    assert_eq!(picks(&rule(201), LINE), Ok(false));
    let words = "this rule cannot be run: it has more than 201 operations";
    assert_eq!(read_rule(&rule(202)).err().as_deref(), Some(words));
}

/// Somebody who tries to take the server down: a rule made to run for ever, or to fill the memory.
#[test]
fn breaking_a_rule_made_to_cost_too_much_is_stopped() {
    let many_operations = format!("1 {}", "DUP DROP ".repeat(101));
    let many_items = "1 ".repeat(1_001);
    let long = "100 DROP ".repeat(4_000);
    for (rule, words) in [
        (many_operations, "it has more than 201 operations"),
        (many_items, "it keeps more than 1,000 items"),
        (long, "it is longer than 10,000 bytes"),
    ] {
        let error = read_rule(&rule).err();
        assert_eq!(error, Some(format!("this rule cannot be run: {words}")));
    }
}

/// Anybody can ask for a page with a very long name. One such line must not silence the rules for the others.
#[test]
fn breaking_a_line_that_cannot_be_judged_stops_nothing() {
    let long = format!("2026-07-14T10:05:09Z GET /{} 200 50 ms", "a".repeat(520));
    let slow = "2026-07-14T10:05:09Z GET /cart 200 2147483648 ms";
    let mut log = [long.as_str(), slow, "", "no line of ours", LINE].join("\n").into_bytes();
    log.extend(b"\n2026-07-14T10:05:09Z GET /\xff 200 50 ms\n");
    let both = "path \"/cart\" EQUAL ms 0 GREATERTHAN BOOLAND";
    let expected = format!("{LINE}\n1 out of 6 lines\ncould not be judged: 5\n");
    assert_eq!(printed(both, &log), expected);
    // A rule that does not read the duration does not mind it.
    let expected = format!("{slow}\n{LINE}\n2 out of 6 lines\ncould not be judged: 4\n");
    assert_eq!(printed("path \"/cart\" EQUAL", &log), expected);
}

#[test]
fn neutral_a_rule_gives_the_same_answer_whatever_ran_before() {
    let rule = read_rule("ms 1000 GREATERTHAN").unwrap();
    let fast = LINE.replace("1200", "3");
    for _ in 0..3 {
        assert_eq!(rule.picks(&fields_of(LINE).unwrap()), Ok(true));
        assert_eq!(rule.picks(&fields_of(&fast).unwrap()), Ok(false));
    }
}

#[test]
fn inverse_not_picks_exactly_the_other_lines() {
    let log = include_str!("../../sample/access.log");
    let slow = read_rule("ms 100 GREATERTHAN").unwrap();
    let others = read_rule("ms 100 GREATERTHAN NOT").unwrap();
    let mut slow_lines = 0;
    for line in log.lines().take(2_000) {
        let fields = fields_of(line).unwrap();
        let is_slow = slow.picks(&fields).unwrap();
        assert_eq!(others.picks(&fields), Ok(!is_slow), "{line}");
        slow_lines += u32::from(is_slow);
    }
    assert!((1..2_000).contains(&slow_lines), "{slow_lines}");
}

/// Every number that a script counts with, on both sides of each change of length.
#[test]
fn derived_numbers_are_written_as_the_script_reads_them() {
    for number in [0_i64, 1, 16, 17, 127, 128, 255, 256, 32_767, 32_768, 8_388_608, 2_147_483_646] {
        for number in [number, -number] {
            let rule = format!("{number} 1 ADD {} NUMEQUAL", number + 1);
            assert_eq!(picks(&rule, LINE), Ok(true), "{number}");
        }
    }
}

/// The page shows each word with a rule: all of them are there, and each rule picks the line that the page says.
#[test]
fn derived_the_words_of_the_page_do_what_it_says() {
    let page = include_str!("../README.md");
    let table = page.split_once("| Word | It leaves | A rule |").unwrap().1;
    let rows: Vec<Vec<&str>> = table
        .lines()
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| line.split('|').map(str::trim).collect())
        .collect();
    let said: String =
        rows.iter().map(|row| format!("{} ", row[1].replace(['`', ','], " "))).collect();
    let said: Vec<&str> = said.split_whitespace().collect();
    for operation in rule::OPERATIONS {
        assert!(said.contains(&operation), "{operation} is not in the table of the page");
    }
    assert!(page.contains(LINE), "the line that these rules pick is not in the page");
    for row in rows {
        assert_eq!(picks(row[3].trim_matches('`'), LINE), Ok(true), "{row:?}");
    }
}

/// An item of a rule, for the one who reads it below.
#[derive(Clone, Debug, PartialEq)]
enum Seen {
    Number(i64),
    Text(String),
}

/// What a rule means, by another road: one word after the other, with true texts and true numbers. Nothing when it means nothing.
fn meaning(rule: &str, entry: &rule::Fields) -> Option<bool> {
    let mut stack: Vec<Seen> = Vec::new();
    for word in rule.split(' ') {
        let number = |stack: &mut Vec<Seen>| match stack.pop()? {
            Seen::Number(number) => Some(number),
            Seen::Text(_) => None,
        };
        let seen = match entry.iter().find(|(name, _)| *name == word) {
            Some((_, Value::Number(number))) => Seen::Number(*number),
            Some((_, Value::Text(text))) => Seen::Text((*text).to_owned()),
            Some((_, Value::YesOrNo(is_so))) => Seen::Number((*is_so).into()),
            None if word.starts_with('"') => Seen::Text(word.trim_matches('"').to_owned()),
            None if word.parse::<i64>().is_ok() => Seen::Number(word.parse().ok()?),
            None => match word {
                "VERIFY" if number(&mut stack)? == 0 => return Some(false),
                "VERIFY" => continue,
                "DUP" => stack.last()?.clone(),
                "SWAP" => stack.remove(stack.len().checked_sub(2)?),
                "SIZE" => match stack.last()? {
                    Seen::Text(text) => Seen::Number(text.len().try_into().ok()?),
                    Seen::Number(_) => return None,
                },
                "DROP" => {
                    stack.pop()?;
                    continue;
                }
                "EQUAL" => match (stack.pop()?, stack.pop()?) {
                    (Seen::Text(one), Seen::Text(other)) => Seen::Number((one == other).into()),
                    (Seen::Number(one), Seen::Number(other)) => Seen::Number((one == other).into()),
                    _ => return None,
                },
                "NOT" => Seen::Number((number(&mut stack)? == 0).into()),
                _ => {
                    let (other, one) = (number(&mut stack)?, number(&mut stack)?);
                    Seen::Number(match word {
                        "ADD" => one + other,
                        "NUMEQUAL" => (one == other).into(),
                        "GREATERTHAN" => (one > other).into(),
                        _ => (one != 0 && other != 0).into(),
                    })
                }
            },
        };
        stack.push(seen);
    }
    match stack[..] {
        [Seen::Number(answer)] => Some(answer != 0),
        _ => None,
    }
}

/// Rules written at random: one that is accepted means something for every entry, and the server gives that answer.
#[test]
fn derived_an_accepted_rule_means_the_same_by_another_road() {
    const WORDS: [&str; 16] = [
        "country",
        "cents",
        "\"FR\"",
        "\"\"",
        "500",
        "1",
        "EQUAL",
        "NUMEQUAL",
        "BOOLAND",
        "NOT",
        "ADD",
        "VERIFY",
        "DUP",
        "SIZE SWAP DROP",
        "country \"FR\" EQUAL",
        "cents 1 GREATERTHAN",
    ];
    let entry =
        |country, cents| [("country", Value::Text(country)), ("cents", Value::Number(cents))];
    let entries = [entry("FR", 500), entry("", 0), entry("BE", -500), entry("Portugal", 1)];
    let mut accepted = 0;
    let mut dice = 1_u64;
    for _ in 0..200_000 {
        let mut words = Vec::new();
        dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let mut drawn = dice >> 20;
        for _ in 0..1 + (drawn & 3) + (drawn >> 2 & 3) {
            words.push(WORDS[(drawn >> 4 & 15) as usize]);
            drawn >>= 4;
        }
        let rule = words.join(" ");
        let Ok(read) = Rule::read(&rule, &entries[3]) else { continue };
        accepted += 1;
        for entry in &entries {
            assert_eq!(read.picks(entry).ok(), meaning(&rule, entry), "{rule}");
        }
    }
    assert!(accepted > 1_000, "{accepted}");
}
