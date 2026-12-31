use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use bitcoin2050_primitives::Sha256;
use bitcoin2050_swiftsync::SharedSecret;

use super::*;
use crate::lists::Sum;
use crate::tables::all_together;

const PARIS: &str = include_str!("paris.csv");
const LONDON: &str = include_str!("london.csv");

/// A file that goes at the end of the test.
struct TestFile(PathBuf);

impl TestFile {
    fn new(content: &[u8]) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("compare-tables-{}-{number}", std::process::id());
        let file = Self(std::env::temp_dir().join(name));
        fs::write(&file.0, content).unwrap();
        file
    }

    fn table(&self) -> Table {
        Table::open(self.0.to_str().unwrap(), Form::Csv).unwrap()
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// What the program prints for two tables; nothing when they have the same rows.
fn printed(one: &str, other: &str) -> String {
    let (one, other) = (TestFile::new(one.as_bytes()), TestFile::new(other.as_bytes()));
    let mut output = Vec::new();
    print(&compare(&one.table(), &other.table()).unwrap(), &mut output).unwrap();
    String::from_utf8(output).unwrap()
}

/// `count` rows, and the same ones in another order.
fn shuffled(count: usize) -> (Vec<String>, Vec<String>) {
    let rows: Vec<String> = (0..count).map(|number| format!("{number},{}", number * 7)).collect();
    // 7,919 is prime, and does not divide the counts used here.
    let other = (0..count).map(|place| rows[place * 7_919 % count].clone()).collect();
    (rows, other)
}

#[test]
fn passing_the_rows_that_differ_are_shown() {
    assert_eq!(printed(PARIS, LONDON), "< 1043,Lille,1250\n> 1043,Lille,1520\n> 1045,Paris,300\n");
}

#[test]
fn breaking_a_table_that_is_not_there_is_no_difference() {
    let error = Table::open("no-such-table.csv", Form::Csv).err().unwrap();
    assert!(error.starts_with("no-such-table.csv: "), "{error}");
}

/// Two exports that failed the same night gave two empty pipes, and the answer was `the same rows`.
#[test]
fn breaking_two_empty_tables_were_not_compared() {
    let shown = |one: &str, other: &str| {
        let (one, other) = (TestFile::new(one.as_bytes()), TestFile::new(other.as_bytes()));
        let [one, other] = [&one, &other].map(|file| file.0.display().to_string());
        show_the_differences(Form::Csv, &one, &other).map_err(|error| error.to_string())
    };
    assert_eq!(shown("", ""), Err("both tables are empty: nothing was compared".to_owned()));
    assert_eq!(shown("a,b\n", "a,b\n"), Ok(ExitCode::SUCCESS), "titles alone are a table");
    assert_eq!(shown("a,b\n", ""), Ok(ExitCode::FAILURE));
}

/// One row too many, of a table where every row is there.
#[test]
fn breaking_a_row_that_is_there_once_more_is_shown() {
    let twice = format!("{PARIS}1044,Nice,800\n");
    assert_eq!(printed(PARIS, &twice), "> 1044,Nice,800\n");
    let three_times = format!("{twice}1044,Nice,800\n");
    assert_eq!(printed(&three_times, PARIS), "< 1044,Nice,800\n< 1044,Nice,800\n");
}

/// Two exports that are decompressed on their way, `<(zstd -dc paris.csv.zst)`: a pipe gives its bytes once.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_is_read_as_a_file() {
    let folder = std::env::temp_dir().join(format!("compare-tables-pipe-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let pipe = folder.join("london.pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let writer = {
        let pipe = pipe.clone();
        std::thread::spawn(move || fs::write(pipe, LONDON).unwrap())
    };
    let london = Table::open(pipe.to_str().unwrap(), Form::Csv).unwrap();
    writer.join().unwrap();
    // The copy has no name already: whoever kills the program now leaves nothing of the table on the disk.
    let start = format!("compared-{}-", std::process::id());
    let names = fs::read_dir(std::env::temp_dir()).unwrap().map(|entry| entry.unwrap().file_name());
    let left: Vec<_> = names.filter(|name| name.to_string_lossy().starts_with(&start)).collect();
    assert_eq!(left, [""; 0]);
    let paris = TestFile::new(PARIS.as_bytes());
    assert_eq!(compare(&paris.table(), &london).unwrap().len(), 3);
    drop(london);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn neutral_the_order_does_not_count() {
    let (rows, other) = shuffled(20_000);
    assert_ne!(rows, other);
    assert_eq!(printed(&rows.join("\n"), &other.join("\n")), "");
}

/// The same export, made on Windows, with an empty line at its end.
#[test]
fn neutral_the_ends_of_the_lines_do_not_count() {
    let windows = format!("{}\r\n\r\n", PARIS.replace('\n', "\r\n"));
    assert_eq!(printed(PARIS, &windows), "");
    assert_eq!(printed(PARIS, PARIS.trim_end()), "");
    // A copy that lacks its last byte: `1045,Paris,300` against itself, on the screen, helps nobody.
    let one_byte_less = windows.trim_end().to_owned() + "\r";
    assert_eq!(printed(PARIS, &one_byte_less), "");
    // A space is part of a row.
    assert_eq!(printed("1,Paris\n", "1,Paris \n"), "< 1,Paris\n> 1,Paris \n");
}

/// The end of a line of Windows is one `\r`. A second one stands in the last cell, and is a difference.
#[test]
fn breaking_a_byte_before_the_end_of_a_line_is_a_difference() {
    assert_eq!(printed("1,Paris\r\n", "1,Paris\r\r\n"), "< 1,Paris\n> 1,Paris\r\n");
    // The last line has half of its end here.
    assert_eq!(printed("1,Paris\r\r", "1,Paris\r"), "> 1,Paris\n< 1,Paris\r\n");
}

#[test]
fn inverse_the_other_way_round_the_signs_change() {
    let turned = "> 1043,Lille,1250\n< 1043,Lille,1520\n< 1045,Paris,300\n";
    assert_eq!(printed(LONDON, PARIS), turned);
}

/// Forty rows changed among twenty thousand: those forty, and no other of their drawers.
#[test]
fn derived_only_what_changed_is_shown() {
    let (rows, mut other) = shuffled(20_000);
    let mut expected = Vec::new();
    for row in other.iter_mut().step_by(500) {
        expected.push(format!("< {row}"));
        row.push('0');
        expected.push(format!("> {row}"));
    }
    let shown = printed(&rows.join("\n"), &other.join("\n"));
    let mut shown: Vec<&str> = shown.lines().collect();
    shown.sort_unstable();
    expected.sort_unstable();
    assert_eq!(shown, expected);
}

/// Each thread reads four megabytes, cut anywhere in a row: here at each of its bytes, one after the other.
#[test]
fn neutral_no_row_is_lost_where_two_threads_meet() {
    let rows: String = (0..450_000).map(|number| format!("{number:09}\n")).collect();
    for length in 0..12 {
        let shifted = format!("{}\n{rows}", "x".repeat(length));
        let last_before = shifted[..4 << 20].rfind('\n').unwrap() + 1;
        // The row that is cut is changed in the other table: it alone comes out.
        let mut other = shifted.clone().into_bytes();
        other[last_before] = b'9';
        let (one, other) = (TestFile::new(shifted.as_bytes()), TestFile::new(&other));
        let row = &shifted[last_before..last_before + 9];
        let expected = Differences::from([
            (row.as_bytes().to_vec(), 1),
            (format!("9{}", &row[1..]).into_bytes(), -1),
        ]);
        assert_eq!(compare(&one.table(), &other.table()).unwrap(), expected, "{length}");
    }
    // One row larger than the part of a thread, between two others.
    let long = format!("first\n{}\nlast\n", "y".repeat(9 << 20));
    assert_eq!(printed(&long, "last\nfirst\n").len(), (9 << 20) + 3);
}

/// An export in Latin-1: the two rows differ by one byte, and it is this byte that comes out.
#[test]
fn breaking_rows_that_are_not_in_utf8_come_out_as_they_are() {
    let (one, other) = (TestFile::new(b"Caf\xe9,1\n"), TestFile::new(b"Caf\xe8,1\n"));
    let mut output = Vec::new();
    print(&compare(&one.table(), &other.table()).unwrap(), &mut output).unwrap();
    assert_eq!(output, b"> Caf\xe8,1\n< Caf\xe9,1\n");
}

/// Two machines: each has its table and the secret, and only the sum travels.
#[test]
fn passing_two_machines_with_one_secret_have_the_same_sum() {
    let (rows, other) = shuffled(20_000);
    let folder = std::env::temp_dir().join(format!("compare-tables-secret-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let secret = folder.join("secret").to_str().unwrap().to_owned();
    new_secret(&secret).unwrap();
    let sum = |rows: &str, secret: &str| {
        let printer = Printer::with_secret(&read_secret(secret).unwrap());
        let (sum, count) = sum_of(&TestFile::new(rows.as_bytes()).table(), &printer).unwrap();
        (sum.in_words(), count)
    };
    let (here, there) = (sum(&rows.join("\n"), &secret), sum(&other.join("\r\n"), &secret));
    assert_eq!((&here, here.0.len(), here.1), (&there, 64, 20_000));
    let mut changed = other;
    changed[7].push('0');
    assert_ne!(sum(&changed.join("\n"), &secret).0, here.0);

    // Another secret makes another sum, and a file that is no secret is refused.
    let refusal = new_secret(&secret).unwrap_err();
    assert_eq!(refusal, format!("{secret}: it is there already, and is not replaced"));
    let another = folder.join("another").to_str().unwrap().to_owned();
    new_secret(&another).unwrap();
    assert_ne!(sum(&rows.join("\n"), &another).0, here.0);
    fs::write(&another, b"short").unwrap();
    let refusal = read_secret(&another).err().unwrap();
    assert_eq!(refusal, format!("{another}: a secret of 64 bytes is expected, and not 5"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&secret).unwrap().permissions().mode() & 0o777, 0o600);
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o644)).unwrap();
        let refusal = read_secret(&secret).err().unwrap();
        assert_eq!(refusal, format!("{secret}: others can read this secret: chmod 600 {secret}"));
    }
    fs::remove_dir_all(&folder).unwrap();
}

/// The sum as the page describes it for another language, with nothing of the crate: whole numbers of 32 bytes, the smallest one first.
#[test]
fn derived_the_sum_can_be_made_without_this_program() {
    let secret = [9; 64];
    let mut total = [0_u8; 32];
    for row in ["1042,Paris,4990", "1043,Lille,1250", "1044,Nice,800"] {
        let print = Sha256::digest(&[&secret[..], row.as_bytes()].concat());
        let mut carry = 0;
        for (digit, more) in total.iter_mut().zip(print) {
            carry += u16::from(*digit) + u16::from(more);
            *digit = carry as u8;
            carry >>= 8;
        }
    }
    let printer = Printer::with_secret(&SharedSecret::from_bytes(secret));
    let table = TestFile::new(b"1044,Nice,800\r\n1043,Lille,1250\r\n1042,Paris,4990");
    let (sum, count) = sum_of(&table.table(), &printer).unwrap();
    let expected: String = total.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!((sum.in_words(), count), (expected, 3));
    let print = printer.print_of(b"1044,Nice,800");
    let first = Sha256::digest(&[&secret[..], b"1044,Nice,800"].concat())[0];
    assert_eq!(Sum::drawer_of(&print), first);
}

/// Two servers, twenty thousand rows, and one that differs: the sums say in which drawers, and only their rows travel.
#[test]
fn passing_two_machines_find_the_row_that_differs_in_a_few_drawers() {
    let (rows, mut other) = shuffled(20_000);
    let changed = other[7].clone();
    other[7].push('0');
    let printer = Printer::new().unwrap();
    let (here, there) =
        (TestFile::new(rows.join("\n").as_bytes()), TestFile::new(other.join("\n").as_bytes()));
    let sums_of = |file: &TestFile| sums_by_drawer(&file.table(), &printer).unwrap();
    let (sums, others) = (sums_of(&here), sums_of(&there));
    assert_eq!(sums.iter().map(|(_, count)| count).sum::<u64>(), 20_000);
    let differ = (0..=u8::MAX).filter(|drawer| {
        let place = usize::from(*drawer);
        sums[place] != others[place]
    });
    let differ: Vec<u8> = differ.collect();
    assert!((1..=2).contains(&differ.len()), "{differ:?}");
    let rows_of = |file: &TestFile| {
        let mut rows = Vec::new();
        let see = |row: &[u8]| {
            rows.push(String::from_utf8(row.to_owned()).unwrap());
            Ok(())
        };
        rows_of_drawers(&file.table(), &printer, &differ, see).unwrap();
        rows
    };
    let (sent, own) = (rows_of(&there), rows_of(&here));
    assert!(sent.len() < 400, "{}", sent.len());
    let shown = printed(&own.join("\n"), &sent.join("\n"));
    assert_eq!(shown, format!("< {changed}\n> {changed}0\n"));
}

/// The other rows of the drawers that differ are read again, and are not given as differences.
#[test]
fn derived_nothing_is_given_for_the_rows_that_are_in_both() {
    let (rows, mut other) = shuffled(300_000);
    other[0].push('0');
    let (one, other) = (rows.join("\n"), other.join("\n"));
    let (one, other) = (TestFile::new(one.as_bytes()), TestFile::new(other.as_bytes()));
    let differences = compare(&one.table(), &other.table()).unwrap();
    assert_eq!(differences.into_values().collect::<Vec<_>>().len(), 2);
}

#[test]
fn derived_a_row_of_several_lines_counts_once() {
    let note = b"7,\"to be\ncalled\nback\"".to_vec();
    let differences = Differences::from([(note, 1), (b"8,paid".to_vec(), -2)]);
    let mut shown = Vec::new();
    print(&differences, &mut shown).unwrap();
    assert_eq!(shown, b"< 7,\"to be\n< called\n< back\"\n> 8,paid\n> 8,paid\n");
    assert_eq!(count_of(&differences), 3);
}

#[test]
fn breaking_the_word_lines_at_the_wrong_place_is_told() {
    let refusal = answer(&["sum", "lines", "monday.log", "secret"]).unwrap_err().to_string();
    let words = "`lines` comes first: compare-tables lines sum <list> <file of the secret>";
    assert_eq!(refusal, words);
}

/// Without its secret, `sum paris.csv` was taken for two tables, and the first one is not there.
#[test]
fn breaking_a_command_that_is_not_whole_is_answered_with_the_ways_to_call_it() {
    for words in [
        &["sum", "paris.csv"][..],
        &["sums", "paris.csv"],
        &["rows", "paris.csv", "secret"],
        &["paris.csv"],
        &["lines", "paris.csv"],
        &["lines", "sum", "paris.csv"],
    ] {
        let refusal = answer(words).unwrap_err().to_string();
        assert!(refusal.starts_with("usage: compare-tables <one.csv> <other.csv> | "), "{refusal}");
    }
}

/// The readings of a day come in as they like, some are corrected, and the sum is that of the day as it is now.
#[test]
fn inverse_a_thing_taken_back_leaves_the_sum_as_it_was() {
    let printer = Printer::new().unwrap();
    let print = |reading: &str| printer.print_of(reading.as_bytes());
    let mut kept = Sum::default();
    for reading in ["meter 7, 1204", "meter 8, 9311", "meter 9, 40"] {
        kept.add(&print(reading));
    }
    kept.take_back(&print("meter 8, 9311"));
    kept.add(&print("meter 8, 9317"));
    let mut sent = Sum::default();
    for reading in ["meter 9, 40", "meter 8, 9317", "meter 7, 1204"] {
        sent.add(&print(reading));
    }
    assert_eq!(kept, sent);
    for reading in ["meter 7, 1204", "meter 8, 9317", "meter 9, 40"] {
        kept.take_back(&print(reading));
    }
    assert_eq!(kept, Sum::default());
}

/// What anybody may take for lists of their own: two sums, without a file and without a drawer.
#[test]
fn derived_two_sums_are_enough_for_yes_or_no() {
    let printer = lists::Printer::new().unwrap();
    let sums_of = |here: &[&str], there: &[&str]| {
        let (mut one, mut other) = (lists::Sums::default(), lists::Sums::default());
        for thing in here {
            one.add_here(&printer.print_of(thing.as_bytes()));
        }
        for thing in there {
            other.add_there(&printer.print_of(thing.as_bytes()));
        }
        one.add(other);
        one.are_equal()
    };
    assert!(sums_of(&["pear", "plum", "pear"], &["pear", "pear", "plum"]));
    assert!(sums_of(&[], &[]));
    for there in [&["pear", "plum"][..], &["pear", "plum", "plum"], &["pear", "plum", "peas"]] {
        assert!(!sums_of(&["pear", "plum", "pear"], there), "{there:?}");
    }
}

/// The seals of two evidence rooms: 118 is kept in one and destroyed in the other. Line by line, both files say the same.
const PARIS_ROOM: &str = "number,exhibit,note\n1,disk 118,\"seen by the expert\nkept\"\n2,disk 119,\"seen by the expert\ndestroyed\"\n";
const LYON_ROOM: &str = "number,exhibit,note\n1,disk 118,\"seen by the expert\ndestroyed\"\n2,disk 119,\"seen by the expert\nkept\"\n";

/// Why this table is not read, without the name of its file.
fn refusal_of(content: &[u8]) -> String {
    let file = TestFile::new(content);
    let name = file.0.to_str().unwrap();
    let refusal = Table::open(name, Form::Csv).err().unwrap();
    refusal.strip_prefix(&format!("{name}: ")).unwrap().to_owned()
}

#[test]
fn breaking_two_rows_that_exchange_the_end_of_a_cell_are_not_the_same() {
    let expected = [
        "< 1,disk 118,\"seen by the expert",
        "< kept\"",
        "> 1,disk 118,\"seen by the expert",
        "> destroyed\"",
        "> 2,disk 119,\"seen by the expert",
        "> kept\"",
        "< 2,disk 119,\"seen by the expert",
        "< destroyed\"",
    ];
    let shown = printed(PARIS_ROOM, LYON_ROOM);
    let mut shown: Vec<&str> = shown.lines().collect();
    assert_eq!(shown.len(), expected.len(), "{shown:?}");
    shown.sort_unstable();
    let mut expected = expected;
    expected.sort_unstable();
    assert_eq!(shown, expected);

    let printer = Printer::new().unwrap();
    let sum = |rows: &str| sum_of(&TestFile::new(rows.as_bytes()).table(), &printer).unwrap();
    let (paris, lyon) = (sum(PARIS_ROOM), sum(LYON_ROOM));
    assert_eq!((paris.1, lyon.1), (3, 3));
    assert_ne!(paris.0, lyon.0);
}

/// The same rows in another order, each with a cell of several lines: they are the same, and one of them alone is shown whole.
#[test]
fn passing_a_cell_of_several_lines_goes_with_its_row() {
    let rows =
        ["1,\"one\n\n2,two\"", "2,\"he said \"\"no\"\"\n\"", "3,\"\",\"a\r\nb\"", "4,plain,x"];
    let table = |order: [usize; 4]| {
        let rows = order.map(|place| rows[place]);
        format!("number,note,more\n{}\n", rows.join("\n"))
            .replace("1,\"one", "1,,\"one")
            .replace("2,\"he", "2,,\"he")
    };
    assert_eq!(printed(&table([0, 1, 2, 3]), &table([3, 1, 0, 2])), "");
    // The empty line of a cell is part of it.
    let shorter = table([0, 1, 2, 3]).replace("one\n\n2", "one\n2");
    let shown = printed(&table([3, 2, 1, 0]), &shorter);
    assert_eq!(shown, "< 1,,\"one\n< \n< 2,two\"\n> 1,,\"one\n> 2,two\"\n");
}

/// Nobody can say where the rows of these end, and two of them could have the same lines and not the same rows.
#[test]
fn breaking_a_table_that_may_be_read_in_two_ways_is_refused() {
    let titles = "number,exhibit,note";
    let one_cell = "line 3: this row has 1 cell, and the first one has 3";
    let goes_on =
        "a cell goes on after the quote that closes it: a quote of the text is written twice";
    let backslash =
        "it ends with `\\`, as a cell does in some databases when it goes on, on the next line";
    let lone = "a quote opens in the middle of a cell, and does not close on this line";
    for (content, refusal) in [
        // Without quotes, or between others than those of CSV.
        (format!("{titles}\n1,disk 118,seen\nkept\n"), one_cell.to_owned()),
        (format!("{titles}\n1,disk 118,'seen\nkept'\n"), one_cell.to_owned()),
        // The quotes of some databases.
        (format!("{titles}\n1,disk 118,\"a \\\"b\\\"\nkept\"\n"), format!("line 2: {goes_on}")),
        (format!("{titles}\n1,disk 118,seen\\\nkept\n"), format!("line 2: {backslash}")),
        ("note\nseen\\\nkept\n".to_owned(), format!("line 2: {backslash}")),
        // A separator that is not known here.
        ("number~note\n1~\"seen\nkept\"\n".to_owned(), format!("line 2: {lone}")),
        // Each half agrees with the titles by another separator.
        (
            "a,b;c\n1,2\n1;2\n".to_owned(),
            "line 3: this row has 1 cell, and the first one has 2".to_owned(),
        ),
        (
            "Export of May\nnumber,exhibit\n".to_owned(),
            "line 2: this row has 2 cells, and the first one has 1".to_owned(),
        ),
        (
            format!("{titles}\n\n1,disk 118,\"seen\nkept\n"),
            "line 3: a quote opens a cell, and never closes".to_owned(),
        ),
    ] {
        let refusal =
            format!("{refusal}. If each line is a row, whatever is in it, say it first: `lines`");
        assert_eq!(refusal_of(content.as_bytes()), refusal, "{content:?}");
    }
    let utf_16 = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let advice = "this table is in UTF-16: save it in UTF-8, or compare what `iconv -f UTF-16 -t UTF-8` makes of it";
    assert_eq!(refusal_of(&utf_16("\u{feff}number,note\n")), advice);
    assert_eq!(refusal_of(&utf_16("number,note\n")), advice);
}

/// Quotes, commas and backslashes that belong to a text.
#[test]
fn neutral_what_stands_in_a_text_ends_no_row() {
    for rows in [
        ["name\tsize", "disk, black\t5\" and more", "disk; white\t3,5", "C:\\\\\tx\\\\"],
        ["name;size", "one, two;5\"", "\"a;b\";1", ";"],
        ["name|size", "one, two|1", "\"a|\"\"b\"|2", "\"C:\\\"|\"D:\\\""],
        ["word", "pear", "\"plum, red\"", "5\" and 6\""],
    ] {
        let turned = [rows[0], rows[3], rows[1], rows[2]];
        assert_eq!(printed(&rows.join("\n"), &turned.join("\r\n")), "", "{rows:?}");
    }
}

/// `lines`: whoever has a list, or knows that no cell goes on several lines, says so.
#[test]
fn inverse_by_lines_whatever_is_in_a_line_is_a_row() {
    let by_lines = |one: &str, other: &str| {
        let (one, other) = (TestFile::new(one.as_bytes()), TestFile::new(other.as_bytes()));
        let table = |file: &TestFile| Table::open(file.0.to_str().unwrap(), Form::Lines).unwrap();
        compare(&table(&one), &table(&other)).unwrap()
    };
    assert_eq!(by_lines(PARIS_ROOM, LYON_ROOM), Differences::new());
    let list = "he said \"no\nC:\\exports\\\none, two; three\n\"";
    assert_eq!(by_lines(list, list), Differences::new());
    let expected = Differences::from([(b"\"".to_vec(), 1), (Vec::new(), -1)]);
    assert_eq!(by_lines(list, "one, two; three\nC:\\exports\\\n\nhe said \"no\n"), expected);
}

/// In a table of one column, a cell with nothing in it is an empty line. In any other, an empty line is no row.
#[test]
fn derived_an_empty_line_counts_where_it_is_a_row() {
    assert_eq!(printed("note\n\nseen\n\n", "note\nseen\n\n"), "< \n");
    assert_eq!(printed("note,by\n\nseen,Ana\n\n", "note,by\nseen,Ana\n"), "");
    let count = |rows: &str| {
        sum_of(&TestFile::new(rows.as_bytes()).table(), &Printer::new().unwrap()).unwrap().1
    };
    assert_eq!((count("note\n\nseen\n"), count("note,by\n\nseen,Ana\n")), (3, 2));
}

/// Cells of several lines, whose lines look like rows, wherever four megabytes are cut: in a cell, in a quote written twice, at the end of a row.
#[test]
fn neutral_no_cell_is_cut_where_two_threads_meet() {
    let row = |number: usize| format!("{number:07},\"a\n7,8\n\"\"b\"\"\",c\n");
    let length = row(0).len();
    let rows: Vec<String> = (0..(5 << 20) / length).map(row).collect();
    let turned: String = rows.iter().rev().map(String::as_str).collect();
    let turned = TestFile::new(format!("{turned}x,y,z\n").as_bytes());
    for shift in 0..length {
        let one = format!("x,y,z\n{}{}", "\n".repeat(shift), rows.concat());
        let one = TestFile::new(one.as_bytes());
        assert_eq!(compare(&one.table(), &turned.table()).unwrap(), Differences::new(), "{shift}");
    }
    // One cell larger than the part of two threads, with lines that look like rows.
    let long = format!("x,y\n1,\"{}\"\n2,b\n", "3,\"\"\n".repeat(2 << 20));
    let (one, other) = (TestFile::new(long.as_bytes()), TestFile::new(b"2,b\nx,y\n"));
    let differences = compare(&one.table(), &other.table()).unwrap();
    assert_eq!(differences.into_values().collect::<Vec<_>>(), [1]);
}

/// What travels between two servers when a row of several lines differs: its drawers hold it whole.
#[test]
fn inverse_the_rows_of_a_drawer_are_read_again_as_they_were() {
    let printer = Printer::new().unwrap();
    let every_drawer: Vec<u8> = (0..=u8::MAX).collect();
    let rows_of = |rows: &str| {
        let mut sent = Vec::new();
        let see = |row: &[u8]| {
            sent.extend([row, b"\n"].concat());
            Ok(())
        };
        rows_of_drawers(&TestFile::new(rows.as_bytes()).table(), &printer, &every_drawer, see)
            .unwrap();
        String::from_utf8(sent).unwrap()
    };
    assert_eq!(rows_of(PARIS_ROOM), PARIS_ROOM);
    assert_eq!(printed(&rows_of(PARIS_ROOM), &rows_of(LYON_ROOM)), printed(PARIS_ROOM, LYON_ROOM));
}

/// The sums differed, and the rows do not any more: somebody wrote in a table between the two readings.
#[test]
fn breaking_a_table_that_changes_under_the_program_is_not_the_same() {
    let found = |count| Differences::from([(b"1043,Lille,1250".to_vec(), count)]);
    let refusal = all_together(vec![found(1), found(-1)]).unwrap_err().to_string();
    assert_eq!(refusal, "a table changed while it was read: compare them again");
    assert_eq!(all_together(vec![found(1), found(1)]).unwrap(), found(2));
}

/// The first million bytes have the commas of the titles, the next ones their semicolon: each thread finds its part right, and the whole is no table.
#[test]
fn breaking_two_parts_that_agree_with_the_titles_by_another_separator_are_refused() {
    let titles = "a,b;cde\n";
    let commas = "1,2\n".repeat(((1 << 20) - titles.len()) / 4);
    let content = format!("{titles}{commas}{}", "1;2\n".repeat(1 << 18));
    let expected =
        format!("line {}: this row has 1 cell, and the first one has 2. ", 2 + commas.len() / 4);
    let refusal = refusal_of(content.as_bytes());
    assert!(refusal.starts_with(&expected), "{refusal}");
}
