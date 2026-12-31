use std::path::PathBuf;

use bitcoin2050_primitives::{BlockHash, Hash256};

use super::stage::Stage;
use super::*;

const PLAN: &str = include_str!("sample/plan.txt");
const METERS: &str = include_str!("sample/meters.csv");

fn sample() -> Inspection {
    Inspection::read(PLAN, METERS).unwrap()
}

fn headers() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/headers.hex")
}

/// An inspector who has announced their secret. It is always the same in these tests.
struct Inspector {
    secret: Secret,
    announced: String,
}

impl Inspector {
    fn of(inspection: &Inspection) -> Self {
        let stage = Stage::new("lot-inspection").unwrap();
        let secret = Secret::read(&stage.put_secret("secret", "07".repeat(32)).unwrap()).unwrap();
        let announced = inspection.announcement(&secret).fingerprint();
        Self { secret, announced }
    }

    fn draw<'lots>(&self, inspection: &'lots Inspection) -> Result<Sampled<'lots>, String> {
        let block = BlockHash::from_hash(Hash256::from_bytes([1; 32]));
        inspection.draw(&self.secret, &self.announced, &block)
    }
}

/// The table that the inspector brings back when every meter is good.
fn all_good(sampled: &Sampled) -> String {
    table_to_fill(sampled).replace(",\n", ",good\n") + "good\n"
}

/// The same with this many bad ones in the largest lot.
fn with_bad_ones(sampled: &Sampled, count: usize) -> String {
    let lines = all_good(sampled);
    let mut left = count;
    let line = |line: &str| {
        if line.starts_with("Birch Hill,") && left > 0 {
            left -= 1;
            return line.replace("good", "bad") + "\n";
        }
        line.to_owned() + "\n"
    };
    lines.lines().map(line).collect()
}

#[test]
fn passing_each_lot_has_the_sample_that_its_size_asks_for() {
    let inspection = sample();
    let sampled = Inspector::of(&inspection).draw(&inspection).unwrap();
    let sizes: Vec<(&str, usize, usize)> =
        sampled.iter().map(|(lot, drawn)| (*lot, drawn.taken.len(), drawn.out_of)).collect();
    assert_eq!(sizes, [("Aston", 8, 44), ("Birch Hill", 20, 126), ("Castle", 8, 38)]);
    for (lot, drawn) in &sampled {
        assert!(drawn.taken.iter().all(|meter| METERS.contains(&format!("{meter},{lot}\n"))));
    }
}

#[test]
fn passing_a_lot_is_refused_when_one_more_than_allowed_is_bad() {
    let inspection = sample();
    let sampled = Inspector::of(&inspection).draw(&inspection).unwrap();
    let answers = |bad| -> Vec<String> {
        judge(&sampled, &with_bad_ones(&sampled, bad)).unwrap().iter().map(sentence).collect()
    };
    assert_eq!(answers(1)[1], "Birch Hill: 20 inspected out of 126, 1 bad, 1 allowed: accepted");
    assert_eq!(answers(2)[1], "Birch Hill: 20 inspected out of 126, 2 bad, 1 allowed: REFUSED");
    assert_eq!(answers(2)[0], "Aston: 8 inspected out of 44, 0 bad, 0 allowed: accepted");
}

/// The script that pays looks at the code alone: it paid for a lot that was refused.
#[test]
fn breaking_a_refused_lot_ends_the_program_with_an_error() {
    let inspection = sample();
    let sampled = Inspector::of(&inspection).draw(&inspection).unwrap();
    let told = |bad| refused_lots(&judge(&sampled, &with_bad_ones(&sampled, bad)).unwrap());
    assert_eq!(told(1), None);
    assert_eq!(told(2), Some("1 lot is refused, out of 3".to_owned()));
}

/// The installer takes the worst meters out of the table once the block is known, or asks for a smaller sample.
#[test]
fn breaking_a_table_or_a_plan_changed_after_the_announcement_is_refused() {
    let inspector = Inspector::of(&sample());
    let without_one = METERS.replacen("W413293,Birch Hill\n", "", 1);
    assert_ne!(without_one, METERS);
    for (plan, meters) in [
        (PLAN, without_one.as_str()),
        (PLAN, &METERS.replacen("W413293,Birch Hill", "W413293,Aston", 1)),
        (&PLAN.replace("take 20", "take 19"), METERS),
        (&PLAN.replace("allow 1", "allow 2"), METERS),
        (&PLAN.replace("block 110", "block 111"), METERS),
    ] {
        let changed = Inspection::read(plan, meters).unwrap();
        let refusal = inspector.draw(&changed).unwrap_err();
        assert!(refusal.starts_with("this is not what was announced. Now it is `block 11"));
    }
}

/// A bad meter is left out of the results, or a good one that nobody drew is there in its place.
#[test]
fn breaking_results_that_are_not_those_of_the_draw_give_no_answer() {
    let inspection = sample();
    let sampled = Inspector::of(&inspection).draw(&inspection).unwrap();
    let results = all_good(&sampled);
    let refusal = |results: &str| judge(&sampled, results).unwrap_err();
    let first = *sampled["Aston"].taken.first().unwrap();
    let not_drawn = METERS
        .lines()
        .filter_map(|line| line.strip_suffix(",Aston"))
        .find(|meter| !sampled["Aston"].taken.contains(meter));
    let not_drawn = not_drawn.unwrap();

    let line = format!("Aston,{first},good\n");
    assert_eq!(
        refusal(&results.replace(&line, "")),
        format!("{first} of Aston was drawn, and has no result")
    );
    assert_eq!(
        refusal(&results.replace(&line, &format!("Aston,{not_drawn},good\n"))),
        format!("line 2: {not_drawn} of Aston was not drawn")
    );
    assert_eq!(
        refusal(&results.replace(&line, &format!("Castle,{first},good\n"))),
        format!("line 2: {first} of Castle was not drawn")
    );
    assert_eq!(
        refusal(&results.replace(&line, &format!("Aston,{first},bad\n{line}"))),
        format!("line 3: {first} has a result already")
    );
    assert_eq!(
        refusal(&results.replace(&line, &format!("Aston,{first},nearly\n"))),
        "line 2: `nearly`: it is good or bad"
    );
    assert_eq!(
        refusal(&table_to_fill(&sampled)),
        "line 2: `lot,meter,result` is expected, and no cell is empty"
    );
}

#[test]
fn breaking_a_table_that_nobody_can_draw_from_is_refused() {
    let refusal = |meters: &str| Inspection::read(PLAN, meters).unwrap_err();
    assert_eq!(
        refusal("meter,lot\nW1,Aston\nW1,Castle\n"),
        "meters.csv, line 3: W1 is there already, in the lot Aston"
    );
    assert_eq!(refusal("W1,Aston\n"), "meters.csv, line 1: `meter,lot` is expected");
    let two_cells = "meters.csv, line 2: `meter,lot` is expected, and no cell is empty";
    assert_eq!(refusal("meter,lot\nW1\n"), two_cells);
    assert_eq!(refusal("meter,lot\nW1,\n"), two_cells);
    assert_eq!(refusal("meter,lot\n"), "meters.csv, line 2: there is no meter");
    let large: String = (0..501).map(|number| format!("W{number},Aston\n")).collect();
    assert_eq!(
        refusal(&format!("meter,lot\n{large}")),
        "plan.txt: no line `lots` is for the 501 meters of Aston"
    );
}

#[test]
fn breaking_a_plan_that_decides_nothing_is_refused() {
    let refusal =
        |from: &str, to: &str| Inspection::read(&PLAN.replace(from, to), METERS).unwrap_err();
    let order = "plan.txt: the lines `lots` go from the smallest to the largest";
    assert_eq!(refusal("up to 50,", "up to 200,"), order);
    let first_three: String = PLAN.lines().take(3).map(|line| format!("{line}\n")).collect();
    assert_eq!(Inspection::read(&first_three, METERS).unwrap_err(), order);
    assert_eq!(
        refusal("take 8, allow 0", "take 8, allow 8"),
        "plan.txt: lots up to 50, take 8, allow 8: this refuses no lot, whatever is found"
    );
    assert_eq!(
        refusal("take 8, allow 0", "take 8"),
        "plan.txt: lots up to 50, take 8: `lots up to 150, take 20, allow 1` is expected"
    );
    assert_eq!(refusal("take 8", "take few"), "plan.txt: `few`: a whole number is expected");
    assert_eq!(refusal("block 110\n", ""), "plan.txt: the plan has no line `block`");
}

#[test]
fn breaking_nothing_is_drawn_before_the_block_is_there_for_good() {
    let stage = Stage::new("lot-inspection").unwrap();
    let secret = stage.put_secret("secret", "07".repeat(32)).unwrap();
    let inspection = Inspection::read(&PLAN.replace("block 110", "block 117"), METERS).unwrap();
    let announced = Inspector::of(&inspection).announced;
    let early =
        drawn(&inspection, secret.to_str().unwrap(), &announced, headers().to_str().unwrap());
    assert_eq!(early.unwrap_err(), "too early: wait for block 123, the last one here is 122");
}

/// A spreadsheet that sorts the table, or that saves it on Windows, changes nothing of what was delivered.
#[test]
fn neutral_the_order_of_the_table_and_its_line_ends_do_not_count() {
    let mut lines: Vec<&str> = METERS.lines().skip(1).collect();
    lines.sort_unstable();
    let sorted = format!("\u{feff}meter,lot\r\n{}\r\n", lines.join("\r\n"));
    let sorted = Inspection::read(PLAN, &sorted).unwrap();
    assert_eq!(sorted, sample());
    let inspector = Inspector::of(&sample());
    assert_eq!(inspector.draw(&sorted), inspector.draw(&sample()));
}

#[test]
fn inverse_the_table_to_fill_comes_back_as_the_same_meters() {
    let inspection = sample();
    let sampled = Inspector::of(&inspection).draw(&inspection).unwrap();
    let verdicts = judge(&sampled, &all_good(&sampled)).unwrap();
    let inspected: Vec<usize> = verdicts.iter().map(|verdict| verdict.inspected).collect();
    assert_eq!(inspected, [8, 20, 8]);
    assert!(verdicts.iter().all(Verdict::is_accepted));
}

/// Over a thousand draws, each meter of a lot is taken as often as the others: 8 times out of 44, within what chance allows.
#[test]
fn derived_no_meter_is_taken_more_often_than_another() {
    const DRAWS: u32 = 2_000;
    let inspection = sample();
    let inspector = Inspector::of(&inspection);
    let mut taken: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
    for turn in 0..DRAWS {
        let mut bytes = [0; 32];
        bytes[..4].copy_from_slice(&turn.to_be_bytes());
        let block = BlockHash::from_hash(Hash256::from_bytes(bytes));
        let sampled = inspection.draw(&inspector.secret, &inspector.announced, &block).unwrap();
        for meter in &sampled["Aston"].taken {
            *taken.entry(meter).or_default() += 1;
        }
    }
    assert_eq!(taken.len(), 44);
    let expected = DRAWS * 8 / 44;
    assert!(taken.values().all(|count| count.abs_diff(expected) < 80), "{taken:?}");
}
