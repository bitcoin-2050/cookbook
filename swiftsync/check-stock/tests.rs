use std::fs;
use std::path::{MAIN_SEPARATOR, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

const SHELVES: &str = include_str!("shelves.txt");
const WAREHOUSE: &str = include_str!("warehouse.txt");
const TILL: &str = include_str!("till.txt");

/// A line for each product, then the things that are wrong.
type Verdicts = (Vec<String>, Vec<(String, i64)>);

/// The files of a shop, removed at the end: the shelves first.
struct Shop {
    folder: PathBuf,
    files: Vec<String>,
}

impl Shop {
    fn new(files: &[&str]) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder =
            std::env::temp_dir().join(format!("check-stock-{}-{number}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let written = files.iter().enumerate().map(|(number, content)| {
            let file = folder.join(format!("{number}.txt"));
            fs::write(&file, content).unwrap();
            file.display().to_string()
        });
        let files = written.collect();
        Self { folder, files }
    }

    /// The verdict of each product, then the things that are wrong.
    fn verdicts(&self) -> Result<Verdicts, String> {
        let files: Vec<&str> = self.files.iter().map(String::as_str).collect();
        let stock = count(files[0], &files[1..]).map_err(|error| error.to_string())?;
        let wrong = wrong_things(&stock, files[0], &files[1..]).unwrap();
        let lines = stock.iter().map(|(product, count)| format!("{product}: {}", in_words(count)));
        Ok((lines.collect(), wrong.into_iter().collect()))
    }

    fn refusal(&self) -> String {
        let refusal = self.verdicts().unwrap_err();
        refusal.replace(&format!("{}{MAIN_SEPARATOR}", self.folder.display()), "")
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn verdicts(files: &[&str]) -> Verdicts {
    Shop::new(files).verdicts().unwrap()
}

const RIGHT_LAMPS: &str = "lamp: right, 4 in, 2 out, 2 on the shelves";

#[test]
fn passing_the_product_and_the_thing_that_do_not_add_up_are_named() {
    let (lines, wrong) = verdicts(&[SHELVES, WAREHOUSE, TILL]);
    assert_eq!(lines, ["chair: WRONG, 3 in, 1 out, 1 on the shelves", RIGHT_LAMPS]);
    assert_eq!(wrong, [("chair-00003".to_owned(), 1)]);
    let found = format!("{SHELVES}chair-00003\n");
    let (lines, wrong) = verdicts(&[&found, WAREHOUSE, TILL]);
    assert_eq!(lines, ["chair: right, 3 in, 1 out, 2 on the shelves", RIGHT_LAMPS]);
    assert_eq!(wrong, []);
}

/// The numbers add up, and the things are not the same ones: one lamp was sold in place of another.
#[test]
fn breaking_the_right_number_of_wrong_things_is_seen() {
    let swapped = SHELVES.replace("lamp-00004", "lamp-00005");
    let (lines, wrong) = verdicts(&[&swapped, WAREHOUSE, TILL]);
    assert_eq!(lines[1], "lamp: WRONG, 4 in, 2 out, 2 on the shelves");
    let lamps = [("lamp-00004".to_owned(), 1), ("lamp-00005".to_owned(), -1)];
    assert_eq!(wrong[1..], lamps);
}

#[test]
fn breaking_a_line_that_says_nothing_is_named() {
    for (movements, words) in [
        ("in lamp-1\nbroken lamp-2\n", "1.txt, line 2: neither `in` nor `out`"),
        ("in lamp-1\nout lamp\n", "1.txt, line 2: no serial number"),
        ("in\n", "1.txt, line 1: neither `in` nor `out`"),
    ] {
        assert_eq!(Shop::new(&["", movements]).refusal(), words);
    }
    let shop = Shop::new(&["", ""]);
    fs::remove_file(&shop.files[1]).unwrap();
    assert!(shop.refusal().starts_with("1.txt: "), "{}", shop.refusal());
}

#[test]
fn neutral_the_order_of_the_files_and_of_the_lines_does_not_count() {
    let mut lines: Vec<&str> = WAREHOUSE.lines().chain(TILL.lines()).collect();
    lines.reverse();
    let one_file = lines.join("\n");
    let expected = verdicts(&[SHELVES, WAREHOUSE, TILL]);
    assert_eq!(verdicts(&[SHELVES, TILL, WAREHOUSE]), expected);
    assert_eq!(verdicts(&[SHELVES, &one_file]), expected);
}

/// What an application writes around the lines: spaces, an empty line at the end, the ends of lines of Windows.
#[test]
fn neutral_spaces_and_empty_lines_make_no_other_product() {
    let spaced = WAREHOUSE.replace("in ", "in   ").replace('\n', " \r\n") + "\r\n\n";
    assert_eq!(verdicts(&[SHELVES, &spaced, TILL]), verdicts(&[SHELVES, WAREHOUSE, TILL]));
}

/// What goes out and comes back is where it was.
#[test]
fn inverse_a_thing_returned_changes_no_verdict() {
    let returned = format!("{TILL}out lamp-00001\nin lamp-00001\n");
    let (lines, wrong) = verdicts(&[SHELVES, WAREHOUSE, &returned]);
    assert_eq!(lines[1], "lamp: right, 5 in, 3 out, 2 on the shelves");
    assert_eq!(wrong, [("chair-00003".to_owned(), 1)]);
}

/// The three exports of the night failed together, and the program ended with 0 without a word.
#[test]
fn breaking_files_that_are_all_empty_are_no_answer() {
    let checked = |shop: &Shop| {
        let files: Vec<&str> = shop.files.iter().map(String::as_str).collect();
        check_the_stock(&files).map_err(|error| error.to_string())
    };
    let failed = checked(&Shop::new(&["", "", "\n"]));
    assert_eq!(failed, Err("every file is empty: nothing was counted".to_owned()));
    assert_eq!(checked(&Shop::new(&["", "in lamp-1\nout lamp-1\n"])), Ok(ExitCode::SUCCESS));
}

#[test]
fn derived_an_empty_shop_with_no_movement_has_no_product() {
    assert_eq!(verdicts(&["", "", ""]), (vec![], vec![]));
}
