use bitcoin2050_snapshot::UtxoSetHash;

use super::rows::rows_written_here;
use super::test_folder::TestFolder;
use super::*;

const MEMBERS: &str = include_str!("members.csv");

fn rows_of(table: &[u8]) -> Result<Vec<Row>, Box<dyn Error>> {
    super::rows_of(table, &Form::default())
}

fn rows_under(table: &[u8], top_count: usize) -> Result<Vec<Row>, Box<dyn Error>> {
    super::rows_of(table, &Form { top_count: Some(top_count), ..Form::default() })
}

fn sealed(folder: &TestFolder, name: &str, table: &str) -> UtxoSetHash {
    save(&rows_of(table.as_bytes()).unwrap(), &folder.0.join(name)).unwrap()
}

/// What `open` gives, as a table again.
fn opened(folder: &TestFolder, name: &str, seal: UtxoSetHash) -> Result<String, String> {
    let rows = open(&folder.0.join(name), seal).map_err(|error| error.to_string())?;
    Ok(rows.iter().map(|row| format!("{}\n", String::from_utf8_lossy(&row.text))).collect())
}

fn refusal(table: &str) -> String {
    rows_of(table.as_bytes()).unwrap_err().to_string()
}

#[test]
fn passing_every_row_comes_back_in_order() {
    let folder = TestFolder::new("passing");
    let seal = sealed(&folder, "members", MEMBERS);
    assert_eq!(opened(&folder, "members", seal).unwrap(), MEMBERS);
}

/// Two cells name a row, and the table has semicolons: read with commas, each row was a single cell, and the seal that came out was of no table of theirs.
#[test]
fn breaking_a_table_read_with_the_wrong_separator_is_refused() {
    let table = b"station;minute;level\nhill;1;204\nhill;2;205\n";
    let two_cells = std::num::NonZeroUsize::new(2).unwrap();
    let read_with = |separator| {
        let form = Form { separator, key_count: two_cells, ..Form::default() };
        super::rows_of(table, &form).map(|rows| rows.len()).map_err(|error| error.to_string())
    };
    let words =
        "2 cells name a row, and the longest row has 1 cell: is the separator the right one?";
    assert_eq!(read_with(Some(',')), Err(words.to_owned()));
    assert_eq!((read_with(Some(';')), read_with(None)), (Ok(3), Ok(3)));
}

#[test]
fn passing_two_tables_are_compared_row_by_row() {
    let rows = |table: &str| rows_of(table.as_bytes()).unwrap();
    let (april, may) = (rows(MEMBERS), rows(include_str!("members-in-may.csv")));
    let texts = |one: &[Row], other: &[Row]| -> Vec<String> {
        let rows = only_in(one, other);
        rows.map(|row| String::from_utf8(row.text.clone()).unwrap()).collect()
    };
    assert_eq!(texts(&april, &may), ["1003,jean,80", "1004,alan,0"]);
    assert_eq!(texts(&may, &april), ["1003,jean,95", "1006,\"Smith, Ann\",10"]);
}

#[test]
fn breaking_one_changed_byte_is_refused_wherever_it_is() {
    let folder = TestFolder::new("breaking");
    let seal = sealed(&folder, "members", MEMBERS);
    let path = folder.0.join("members");
    let whole = fs::read(&path).unwrap();
    for position in 0..whole.len() {
        let mut changed = whole.clone();
        changed[position] ^= 1;
        fs::write(&path, changed).unwrap();
        let refused = opened(&folder, "members", seal).unwrap_err();
        assert!(refused.starts_with("this is not "), "byte {position}: {refused}");
    }
}

/// The seal is right for another table: it says which one this is.
#[test]
fn breaking_another_table_is_refused_with_its_own_seal() {
    let folder = TestFolder::new("another");
    let seal = sealed(&folder, "members", MEMBERS);
    let other = sealed(&folder, "other", &MEMBERS.replace("jean,80", "jean,81"));
    assert_ne!(seal, other);
    let expected =
        format!("this is not the table that was sealed: the seal of this one is {other}");
    assert_eq!(opened(&folder, "other", seal), Err(expected));
}

#[test]
fn breaking_a_table_that_cannot_be_kept_is_refused_with_its_line() {
    let twice = format!("{MEMBERS}1003,jean,90\n");
    assert_eq!(refusal(&twice), "line 7: another row starts with 1003 too");
    let quoted = format!("{MEMBERS}1009,\"two\nlines\",5\n\"1003\",jean,90\n");
    assert_eq!(refusal(&quoted), "line 9: another row starts with 1003 too");
    let nameless = format!("{MEMBERS},ann,3\n,bob,4\n");
    assert_eq!(refusal(&nameless), "line 8: another row starts with an empty cell too");
    for nothing in ["", "\u{feff}", "\r\n;;\r\n"] {
        assert_eq!(refusal(nothing), "this table is empty");
    }
    let open = format!("{MEMBERS}1009,\"never closed,5\n");
    assert_eq!(refusal(&open), "line 7: a quote opens there, and never closes");
    let long = format!("{MEMBERS}1009,{},5\n", "x".repeat(999_000));
    assert_eq!(refusal(&long), "line 7: this row is longer than 999000 bytes");
    // As Excel for Mac once ended its lines: the whole table would be one row.
    let expected = "line 1: its end is that of old Macs: save the table as \"CSV UTF-8\"";
    assert_eq!(refusal(&MEMBERS.replace('\n', "\r")), expected);
    let in_a_cell = refusal(&MEMBERS.replace("jean", "je\ran"));
    assert_eq!(in_a_cell, expected.replace("line 1", "line 4"));
    let expected = "the titles have two of `,`, `;` and tab: which one is between the cells? Say it last: `comma`, `semicolon` or `tab`";
    assert_eq!(refusal("name, first;points\nAda;5\n"), expected);
}

/// The notes of two exhibits, on two lines and without quotes: 118 is kept in one table and destroyed in the other, and both had one seal.
#[test]
fn breaking_two_rows_never_exchange_the_end_of_a_note() {
    let kept = "number,exhibit,note\n1,disk 118,seen\nkept\n2,disk 119,seen\ndestroyed\n";
    let destroyed = "number,exhibit,note\n1,disk 118,seen\ndestroyed\n2,disk 119,seen\nkept\n";
    let piece = |line, count, longest, most| {
        let cells = if count == 1 { "cell" } else { "cells" };
        format!(
            "line {line}: this row has {count} {cells}, and line {longest} has {most}: it may be a piece of the row above or below. Put a text \
             of several lines between quotes, and write what separates the cells even where the last ones are empty"
        )
    };
    assert_eq!(refusal(kept), piece(3, 1, 1, 3));
    assert_eq!(refusal(destroyed), piece(3, 1, 1, 3));
    // Between quotes, each has its own seal.
    let folder = TestFolder::new("notes");
    let quoted = |table: &str| {
        table
            .replace("seen\nkept", "\"seen\nkept\"")
            .replace("seen\ndestroyed", "\"seen\ndestroyed\"")
    };
    let seals = [kept, destroyed].map(quoted);
    assert_ne!(sealed(&folder, "kept", &seals[0]), sealed(&folder, "destroyed", &seals[1]));

    // Cut in its first cell, in the middle, in two places, with an empty line, in the titles; with a longer row that has more cells than the titles.
    for (table, line, count, longest, most) in [
        ("a,b,c\n1\n2,x,y\n", 2, 1, 1, 3),
        ("a,b,c\n1,x\nx,y\n", 3, 2, 1, 3),
        ("a,b,c\n1,x\nx\nx,y\n", 3, 1, 1, 3),
        ("a,b,c\n1,x,y\n\ny\n", 4, 1, 1, 3),
        ("a,b\nb,c\n1,x,y\n", 2, 2, 3, 3),
        ("a,b\n1,x\nx,y\n2,z,z\n", 2, 2, 4, 3),
        ("a,b\n1\n2,x\n", 2, 1, 1, 2),
    ] {
        assert_eq!(refusal(table), piece(line, count, longest, most), "{table:?}");
    }
    // A cell that starts with a quote, and is not what follows it.
    assert_eq!(
        refusal("k,v\n1,\"5\" pipe\"\n"),
        "line 2: a cell goes on after the quote that closes it: a quote of the text is written twice"
    );
    let space = "line 2: a quote opens a cell after a space: take the space out";
    assert_eq!(refusal("k,v,w\n1, \"a,x\nb,c\", z\n"), space);
}

/// Every way to cut one cell of a table on two lines, whatever the cells: no two tables have the same lines and are both taken.
#[test]
fn derived_a_table_with_a_cell_that_was_cut_is_never_taken() {
    let is_a_piece = |refusal: &str| refusal.contains("it may be a piece of the row");
    for cell_count in 2..6 {
        // The rows beside the one that is cut are as short as their last cells are empty.
        for (above, below) in
            (1..=cell_count).flat_map(|one| (1..=cell_count).map(move |other| (one, other)))
        {
            for own_count in 1..=cell_count {
                for cut in 0..own_count {
                    let row = |key: usize, count: usize| -> Vec<String> {
                        (0..count).map(|cell| format!("{key}{cell}")).collect()
                    };
                    let mut broken = row(2, own_count);
                    broken[cut].push_str("\nmore");
                    let rows = [row(0, cell_count), row(1, above), broken, row(3, below)];
                    let table: String = rows.iter().map(|row| row.join(",") + "\n").collect();
                    let refused = refusal(&table);
                    assert!(is_a_piece(&refused), "{table:?}: {refused}");
                }
            }
        }
    }
}

/// "Renée", as Excel writes it when it is not told otherwise. Another seal would look like a fraud.
#[test]
fn breaking_a_table_in_the_letters_of_one_country_is_refused_with_what_to_do() {
    let table = [MEMBERS.as_bytes(), b"1009,Ren\xe9e,5\n"].concat();
    let error = rows_of(&table).unwrap_err().to_string();
    let expected = "line 7: a letter is not in UTF-8: save the table as \"CSV UTF-8\"";
    assert_eq!(error, expected);
}

#[test]
fn breaking_a_file_that_is_there_is_not_replaced() {
    let folder = TestFolder::new("there");
    let seal = sealed(&folder, "members", MEMBERS);
    let path = folder.0.join("members");
    let error = save(&rows_of(b"other").unwrap(), &path).unwrap_err().to_string();
    assert_eq!(error, format!("{}: there is a file already", path.display()));
    assert!(opened(&folder, "members", seal).is_ok());
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}

/// Two terminals seal two tables under one name. One of them is told that the name is taken, and the seal of the other opens the file.
#[test]
fn breaking_two_tables_never_take_one_name() {
    let folder = TestFolder::new("one-name");
    let path = folder.0.join("table");
    let rows = |points: &str| {
        let lines: String = (0..2_000).map(|card| format!("{card},{points}\n")).collect();
        rows_of(format!("card,points\n{lines}").as_bytes()).unwrap()
    };
    let tables = [rows("1"), rows("2"), rows("3")];
    for _ in 0..20 {
        let told: Vec<_> = std::thread::scope(|scope| {
            let saving = tables
                .each_ref()
                .map(|table| scope.spawn(|| save(table, &path).map_err(|error| error.to_string())));
            saving.into_iter().map(|saving| saving.join().unwrap()).collect()
        });
        let seals: Vec<_> = told.iter().flatten().collect();
        assert_eq!(seals.len(), 1, "{told:?}");
        assert!(open(&path, *seals[0]).is_ok());
        for refused in told.iter().filter_map(|told| told.as_ref().err()) {
            assert!(refused.contains("already"), "{refused}");
        }
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        fs::remove_file(&path).unwrap();
    }
}

/// A spreadsheet writes as many commas in every row as the longest one has. What is between them, and what is not there, is empty all the same. A row
/// may lack them only where it cannot be a piece of the row beside it.
#[test]
fn neutral_empty_cells_at_the_end_of_a_row_change_nothing() {
    let folder = TestFolder::new("empty-cells");
    let seal = sealed(&folder, "short", "a,b,c\n1,x\n2,,y\n3,\n");
    let same = [
        "a,b,c\n1,x,\n2,,y\n3,,\n",
        "a,b,c,,\n1,x,,,\n2,,y,,\n3,,,,\n",
        "a;b;c\n1;x;\"\"\n2;;y\n3;;\n",
    ];
    for (number, table) in same.iter().enumerate() {
        assert_eq!(sealed(&folder, &number.to_string(), table), seal, "{table:?}");
    }
    assert_ne!(sealed(&folder, "moved", "a,b,c\n1,x,\n2,y,\n3,,\n"), seal);
}

/// Every row comes back with all its cells: a program that reads the third one finds it, even if it is empty.
#[test]
fn inverse_a_short_row_comes_back_as_long_as_the_others() {
    let rows = rows_of(b"a,b,c\n1,x\n2,,y\n3,,\n").unwrap();
    let mut shown = Vec::new();
    write_table(&mut shown, &rows).unwrap();
    assert_eq!(String::from_utf8(shown).unwrap(), "a,b,c\n1,x,\n2,,y\n3,,\n");
}

/// Sorted otherwise, saved on Windows, with the mark of Excel, an empty line too many, or no end to its last line.
#[test]
fn neutral_the_same_table_has_the_same_seal_wherever_it_was_saved() {
    let folder = TestFolder::new("neutral");
    let seal = sealed(&folder, "members", MEMBERS);
    let mut rows: Vec<&str> = MEMBERS.lines().collect();
    rows[1..].reverse();
    let same = [
        rows.join("\n"),
        MEMBERS.replace('\n', "\r\n"),
        format!("\u{feff}{MEMBERS}"),
        format!("{MEMBERS}\n\n"),
        format!("\n{MEMBERS}"),
        format!("\u{feff}\r\n\r\n{}", MEMBERS.replace(',', ";").replace('\n', "\r\n")),
        format!(";;\n{}", MEMBERS.replace(',', ";")),
        // From other spreadsheets: another separator, quotes around each text, empty rows below the table.
        MEMBERS.replace(',', ";"),
        MEMBERS.replace(',', "\t"),
        MEMBERS.replace("ada", "\"ada\"").replace("card,name", "\"card\",\"name\""),
        format!("{}\r\n;;\r\n;;\r\n", MEMBERS.trim_end().replace(',', ";").replace('\n', "\r\n")),
    ];
    for (number, table) in same.iter().enumerate() {
        assert_eq!(sealed(&folder, &number.to_string(), table), seal, "{table:?}");
    }
}

/// Cells on several lines, quotes in the text, two people of one family, a very long note, a first letter that the format refuses.
#[test]
fn inverse_unusual_rows_come_back_as_they_were() {
    let folder = TestFolder::new("inverse");
    let long = "note ".repeat(9_000);
    let table = format!(
        "name,note\n5\" pipe,x\n\"Smith, Ann\",\"first line\nsecond \"\"line\"\"\"\n\"Smith, Bob\",{long}\nzoe,\"she said \"\"yes\"\", then\nleft\"\nalone,\njean,1\n"
    );
    let seal = sealed(&folder, "unusual", &table);
    let mut expected = rows_of(table.as_bytes()).unwrap();
    assert_eq!(expected.len(), 7);
    let mut rows = open(&folder.0.join("unusual"), seal).unwrap();
    rows.sort_by(|one, other| one.key.cmp(&other.key));
    expected.sort_by(|one, other| one.key.cmp(&other.key));
    assert_eq!(rows, expected);
}

/// The longest row that is taken is written, and read again. One byte more is refused before anything is written.
#[test]
fn inverse_the_longest_row_comes_back() {
    let folder = TestFolder::new("longest");
    let table = format!("k,v\n1,{}\n", "x".repeat(998_998));
    let seal = sealed(&folder, "longest", &table);
    assert!(opened(&folder, "longest", seal).unwrap() == table);
    let refused = refusal(&table.replace("1,", "11,"));
    assert_eq!(refused, "line 2: this row is longer than 999000 bytes");

    // What stays on top is kept as one row.
    let heading = "x".repeat(500_000);
    let two_on_top = |titles: &str| {
        let rows = rows_under(format!("{heading}\nk,{titles}\n1,2\n").as_bytes(), 2);
        rows.map(|rows| rows.len()).map_err(|error| error.to_string())
    };
    assert_eq!(two_on_top(&"y".repeat(498_996)), Ok(3));
    assert_eq!(two_on_top(&"y".repeat(498_997)), Err(refused));
}

/// A cell that ends with the first half of a Windows end of line. Shown without quotes, it would look like another table.
#[test]
fn inverse_what_is_opened_has_the_seal_that_it_was_opened_with() {
    let folder = TestFolder::new("again");
    let table = "k,v\n1,\"abc\r\"\n2,\"\r\"\n";
    let seal = sealed(&folder, "first", table);
    let shown = opened(&folder, "first", seal).unwrap();
    assert_eq!(shown, table);
    assert_eq!(sealed(&folder, "second", &shown), seal);
    assert_ne!(sealed(&folder, "other", "k,v\n1,abc\n2,\n"), seal);
}

/// The titles say which separator the table has, and the first cell is the key.
#[test]
fn derived_a_table_with_semicolons_has_the_same_keys() {
    let keys = |table: &str| -> Vec<Vec<u8>> {
        rows_of(table.as_bytes()).unwrap().into_iter().map(|row| row.key).collect()
    };
    assert_eq!(keys(MEMBERS), keys(&MEMBERS.replace(',', ";")));
    assert_eq!(keys("name;points\n\"Smith; \"\"Ann\"\"\";5\n")[1], b"Smith; \"Ann\"");
    assert_eq!(keys("name;points\nSmith, Ann;5\n")[1], b"Smith, Ann");
    // What is between quotes says nothing of the separator, and a quote inside a title opens nothing.
    assert_eq!(keys("\"a, \"\"b\"\", c\";points\nAda;5\n")[1], b"Ada");
    assert_eq!(keys("5\"\" pipe;points\nAda;5\n")[1], b"Ada");
}

const HOW_MANY: &str = "the first line has a single cell, and a line below has more. How many lines stay on top? Say it last: 2 for a \
                        heading and the titles, 1 for the titles alone";

/// A register often starts with a heading, that the spreadsheet fills with empty cells. Each row came back as one cell between quotes, and some tables
/// could not be opened any more.
#[test]
fn inverse_a_table_under_a_heading_comes_back_as_it_was() {
    let folder = TestFolder::new("heading");
    let table = "Register of 2 March;;\nref;object;place\n1;\"box\nsealed\";A\n10;coat;C\n2;\"bag\nsealed\";A\n";
    let expected = "Register of 2 March,,\nref,object,place\n1,\"box\nsealed\",A\n2,\"bag\nsealed\",A\n10,coat,C\n";
    let rows = rows_under(table.as_bytes(), 2).unwrap();
    let seal = save(&rows, &folder.0.join("sealed")).unwrap();
    let mut shown = Vec::new();
    write_table(&mut shown, &open(&folder.0.join("sealed"), seal).unwrap()).unwrap();
    assert_eq!(String::from_utf8(shown.clone()).unwrap(), expected);
    let again = save(&rows_under(&shown, 2).unwrap(), &folder.0.join("again")).unwrap();
    assert_eq!(again, seal);
}

/// Some spreadsheets fill the line of the heading, others do not, and then nothing says what is between the cells of the others.
#[test]
fn neutral_a_table_under_a_heading_has_one_seal_wherever_it_was_saved() {
    let folder = TestFolder::new("one-heading");
    let tables = [
        "Register of 2 March\nref;object;place\n1;knife;A\n2;phone;B\n",
        "Register of 2 March\r\nref,object,place\r\n2,phone,B\r\n1,knife,A\r\n",
        "\u{feff}Register of 2 March,,\n,,\nref,object,place\n1,knife,A\n2,phone,B\n",
        "\"Register of 2 March\"\t\t\nref\tobject\tplace\n1\tknife\tA\n2\tphone\tB\n",
    ];
    let seals = tables.iter().enumerate().map(|(number, table)| {
        assert_eq!(refusal(table), HOW_MANY, "{table:?}");
        let rows = rows_under(table.as_bytes(), 2).unwrap();
        save(&rows, &folder.0.join(number.to_string())).unwrap()
    });
    let seals: Vec<UtxoSetHash> = seals.collect();
    assert!(seals.iter().all(|seal| *seal == seals[0]), "{seals:?}");
}

/// A column of notes: one spreadsheet puts quotes around `Smith, Ann`, and another one, which has semicolons between the cells, does not.
#[test]
fn breaking_a_single_column_with_commas_in_its_texts_is_not_cut_in_silence() {
    let rows = |table: &str, said: &[&str]| {
        super::rows_of(table.as_bytes(), &form_in(said).unwrap()).map_err(|error| error.to_string())
    };
    let quoted = rows_of(b"name\n\"Smith, Ann\"\n").unwrap();
    assert_eq!(quoted[1].key, b"Smith, Ann");
    assert_eq!(refusal("name\nSmith, Ann\n"), HOW_MANY);
    assert_eq!(rows("name\nSmith, Ann\n", &["1", "nothing"]), Ok(quoted));
    // `1` alone read a name above two columns as a single one, and its seal was that of no other copy.
    let refused = rows("Members\n1,ada\n2,bob\n", &["1"]).unwrap_err();
    assert!(refused.starts_with("the lines on top do not tell what is between the cells"));
    let filled = rows("Members,\n1,ada\n2,bob\n", &["1"]).unwrap();
    assert_eq!(rows("Members;\n2;bob\n1;ada\n", &["1"]).unwrap().len(), filled.len());
    assert_eq!(filled[1].key, b"1");
}

/// A table that went through two programs, and each put its mark in front, or was made for Windows twice.
#[test]
fn neutral_what_a_program_adds_twice_changes_nothing() {
    let rows = |table: &str| rows_of(table.as_bytes()).unwrap();
    let expected = rows("card,note\n1,\"two\nlines\"\n");
    assert_eq!(rows("\u{feff}\u{feff}\"card\",note\n1,\"two\nlines\"\n"), expected);
    assert_eq!(rows("\u{feff}\"\u{feff}card\",note\r\n1,\"two\r\r\nlines\"\r\n"), expected);
}

/// `cat one.csv two.csv`, when a spreadsheet wrote both: the mark of the second one is in the middle. What was opened had lost it, and so was another
/// table than the one that was sealed.
#[test]
fn inverse_two_tables_put_end_to_end_come_back_with_their_seal() {
    let folder = TestFolder::new("end-to-end");
    let table = "sample,depth\nS1,30\nS2,31\n";
    let seal = sealed(&folder, "one", table);
    let marked = [
        "\u{feff}sample,depth\n\u{feff}S1,30\nS2,31\n",
        "sample,depth\nS2,31\n\u{feff}\"\u{feff}S1\",30\n\u{feff}\n",
        "\n\u{feff}\"sample\",depth\nS2,31\n\u{feff}\"S1\",\"30\"\n",
    ];
    for (number, marked) in marked.iter().enumerate() {
        let name = number.to_string();
        assert_eq!(sealed(&folder, &name, marked), seal, "{marked:?}");
        assert_eq!(opened(&folder, &name, seal).unwrap(), table);
    }
    // On the screen, these two rows start alike.
    assert_eq!(refusal("s,d\nS1,30\n\u{feff}S1,31\n"), "line 3: another row starts with S1 too");
    // Inside a text it is a letter that somebody put there.
    let inside = "sample,depth\nS\u{feff}1,\u{feff}30\n";
    let seal = sealed(&folder, "inside", inside);
    assert_eq!(opened(&folder, "inside", seal).unwrap(), inside);
}

fn variants(said: &[&str]) -> Result<Vec<Row>, String> {
    let table = "chrom\tpos\tref\talt\tdepth\nchr22\t1000\tA\tT\t31\nchr22\t200\tA\tG\t30\nchr22\t200\tA\tC\t29\nchr3\t7\tG\tG,C\t9\n";
    super::rows_of(table.as_bytes(), &form_in(said)?).map_err(|error| error.to_string())
}

/// No cell alone names a variant of a genome: its chromosome, its place and its letters do, together.
#[test]
fn passing_several_cells_name_a_row_together() {
    let folder = TestFolder::new("variants");
    let path = folder.0.join("variants");
    let seal = save(&variants(&["1", "4"]).unwrap(), &path).unwrap();
    let shown = opened(&folder, "variants", seal).unwrap();
    let expected = "chrom,pos,ref,alt,depth\nchr22,200,A,C,29\nchr22,200,A,G,30\nchr22,1000,A,T,31\nchr3,7,G,\"G,C\",9\n";
    assert_eq!(shown, expected);
    let form = form_in(&["1", "4"]).unwrap();
    let again = super::rows_of(shown.as_bytes(), &form).unwrap();
    assert_eq!(save(&again, &folder.0.join("again")).unwrap(), seal);
    // How many cells name a row is a part of the seal.
    assert_ne!(save(&variants(&["1", "5"]).unwrap(), &folder.0.join("five")).unwrap(), seal);
}

#[test]
fn breaking_rows_that_have_one_name_are_refused_with_it() {
    let refused = |count| variants(&["1", count]).unwrap_err();
    assert_eq!(refused("1"), "line 3: another row starts with chr22 too");
    assert_eq!(refused("3"), "line 4: another row starts with chr22,200,A too");
    let two = form_in(&["0", "2"]).unwrap();
    let refused = |table: &str| super::rows_of(table.as_bytes(), &two).unwrap_err().to_string();
    // An empty cell is one that is not there.
    assert_eq!(refused("a,,\na,,x\n"), "line 2: another row starts with a too");
    assert_eq!(refused(",,x\n,,y\n"), "line 2: another row starts with an empty cell too");
    // Not `a,b` and `c`.
    let apart = super::rows_of(b"a,\"b,c\",1\n\"a,b\",c,2\n", &two).unwrap();
    assert_eq!(
        (apart[0].key.as_slice(), apart[1].key.as_slice()),
        (&b"a,\"b,c\""[..], &b"\"a,b\",c"[..])
    );
}

/// A file of variants has commas in the lines above its titles, and tabs between its cells. Nobody writes those lines anew.
#[test]
fn passing_what_is_between_the_cells_may_be_said() {
    let table = "##INFO=<ID=DP,Description=\"Depth\">\n#CHROM\tPOS\nchr1\t5\n";
    let expected = "the titles have two of `,`, `;` and tab: which one is between the cells? Say it last: `comma`, `semicolon` or `tab`";
    assert_eq!(rows_under(table.as_bytes(), 2).unwrap_err().to_string(), expected);
    let rows = super::rows_of(table.as_bytes(), &form_in(&["2", "2", "tab"]).unwrap()).unwrap();
    let keys: Vec<&[u8]> = rows.iter().map(|row| row.key.as_slice()).collect();
    let heading = b"\"##INFO=<ID=DP,Description=\"\"Depth\"\">\"";
    assert_eq!(keys, [&heading[..], b"#CHROM,POS", b"chr1,5"]);
    // It changes no seal when the titles say the same.
    let said = form_in(&["comma"]).unwrap();
    assert_eq!(
        super::rows_of(MEMBERS.as_bytes(), &said).unwrap(),
        rows_of(MEMBERS.as_bytes()).unwrap()
    );
}

#[test]
fn breaking_words_that_say_no_form_are_refused_one_by_one() {
    let refused = |said: &[&str]| form_in(said).unwrap_err();
    assert_eq!(refused(&["two"]), "two: give a number of lines");
    assert_eq!(refused(&["-1"]), "-1: give a number of lines");
    assert_eq!(refused(&["1", "0"]), "0: give a number of cells, from 1");
    assert_eq!(refused(&["tab", "1"]), "tab: give a number of lines");
    assert_eq!(
        refused(&["1", "4", "space"]),
        "space: say `comma`, `semicolon`, `tab` or `nothing`"
    );
    assert_eq!(form_in(&[]), Ok(Form::default()));
}

/// `été` in three letters or in five, as some disks and some PDF give it: two people who read the same table on their screens accused each other.
#[test]
fn neutral_an_accent_that_is_a_letter_of_its_own_changes_no_seal() {
    let folder = TestFolder::new("accents");
    let table = "clé,saison\n1,été\n2,\"Zoë; Ångström\"\n3,각\n";
    let apart = "cle\u{301},saison\n1,e\u{301}te\u{301}\n2,\"Zoe\u{308}; A\u{30a}ngstro\u{308}m\"\n3,\u{1100}\u{1161}\u{11a8}\n";
    let seal = sealed(&folder, "in-one", table);
    assert_eq!(sealed(&folder, "apart", apart), seal);
    assert_eq!(opened(&folder, "apart", seal).unwrap(), table);
    let twice = "n,x\nété,1\ne\u{301}te\u{301},2\n";
    assert_eq!(refusal(twice), "line 3: another row starts with été too");
}

/// A family writes its name with an old form of a letter. Unicode calls the two the same, and people do not.
#[test]
fn neutral_an_old_form_of_an_ideograph_stays_as_it_is() {
    let folder = TestFolder::new("ideographs");
    let (old, usual) = ("n,name\n1,\u{fa19}谷 e\u{301}\u{fa19}\n", "n,name\n1,神谷 é神\n");
    let seal = sealed(&folder, "old", old);
    assert_eq!(opened(&folder, "old", seal).unwrap(), old.replace("e\u{301}", "é"));
    assert_ne!(sealed(&folder, "usual", usual), seal);
}

/// The Greek question mark becomes a semicolon: it goes between quotes then, and cuts no cell.
#[test]
fn inverse_a_letter_that_becomes_a_separator_is_between_quotes() {
    let rows = rows_of("n,x\n1,why\u{37e}\n".as_bytes()).unwrap();
    assert_eq!(rows[1].text, b"1,\"why;\"");
    let shown = [&rows[0].text[..], &rows[1].text[..]].join(&b'\n');
    assert_eq!(rows_of(&shown).unwrap(), rows);
}

#[test]
fn neutral_a_seal_typed_in_capitals_is_the_same() {
    let folder = TestFolder::new("capitals");
    let seal = sealed(&folder, "members", MEMBERS).to_string();
    let path = folder.0.join("members");
    let path = path.to_str().unwrap();
    for typed in [seal.to_uppercase(), format!(" {seal}\n")] {
        assert_eq!(open_named(path, &typed).unwrap().len(), 6, "{typed}");
    }
    let refused = open_named(path, "april").unwrap_err();
    assert_eq!(refused, "april: a hash is 64 hexadecimal digits, not 5");
}

/// A snapshot of coins has the same form.
#[test]
fn breaking_a_file_that_is_no_sealed_table_is_told_so() {
    let coins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/utxo.dat");
    let refused = open(&coins, "00".repeat(32).parse().unwrap()).unwrap_err().to_string();
    assert_eq!(refused, "this is not a sealed table");
}

/// The day when nobody has this program any more, the page and the table are enough to make the seal again.
#[test]
fn inverse_a_program_in_python_makes_the_same_seals() {
    let Some(python) = python::python() else { return };
    let folder = TestFolder::new("python");
    let program = concat!(env!("CARGO_MANIFEST_DIR"), "/sealed-table/make_seal.py");
    let long = |letters| format!("k,v\n1,{}\n2,b\n", "é".repeat(letters));
    let tables = [
        (MEMBERS.to_owned(), 1),
        (format!("\u{feff}{}", MEMBERS.replace(',', ";").replace('\n', "\r\n")), 1),
        (MEMBERS.to_owned(), 0),
        ("Register of 2 March;;\nref;object;place\n2;\"a \"\"b\"\",\r\nc\";;\n1;x\n".to_owned(), 2),
        ("n,name\n1,\u{fa19}谷 e\u{301}\n,\"5\"\" pipe\"\n".to_owned(), 1),
        // A length in one byte or in three, then rows of two and three pieces.
        (long(124), 1),
        (long(125), 1),
        (long(5_000), 1),
        (long(12_345), 1),
    ];
    let tables = tables.map(|(table, top_count)| (table, vec![top_count.to_string()]));
    let words = |said: &str| said.split(' ').map(str::to_owned).collect::<Vec<_>>();
    let others = [
        ("\u{feff}\u{feff}a,b\n1,2\n\u{feff}3,\"\r\r\n\"\n".to_owned(), words("1")),
        ("\n\r\n\"a, b, c\";d\n1;2\n".to_owned(), words("1")),
        ("##x=<a,b>\nc\tp\tr\n1\t2\t3\n1\t2\t\"4;\"\n1\t\t\n\t\t\n".to_owned(), words("2 3 tab")),
        ("c,p,r\n1,\"2,\",3\n1,,3\n,1\n".to_owned(), words("1 2")),
        ("9;\n1;a\n2;\"b,c\"\n".to_owned(), words("0")),
        ("\n\u{feff}\"a;b\",c\n1,2\n".to_owned(), words("1")),
        ("a,b\n1,\"x\n\u{feff}y\"\n\u{feff}\"2,3\",z\n".to_owned(), words("1")),
    ];
    for (number, (table, said)) in tables.into_iter().chain(others).enumerate() {
        let path = folder.0.join(format!("{number}.csv"));
        fs::write(&path, &table).unwrap();
        let form = form_in(&said.iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
        let rows = super::rows_of(table.as_bytes(), &form).unwrap();
        let ours = save(&rows, &folder.0.join(number.to_string())).unwrap();
        let mut theirs = std::process::Command::new(python);
        let theirs = theirs.arg(program).arg(&path).args(&said).output().unwrap();
        let said = String::from_utf8_lossy(&theirs.stdout);
        assert_eq!(said.trim_end(), ours.to_string(), "table {number}: {theirs:?}");
    }
    // It refuses the same tables, or its seal would be that of two of them.
    let path = folder.0.join("cut.csv");
    fs::write(&path, "number,note\n1,seen\nkept\n").unwrap();
    let theirs = std::process::Command::new(python).arg(program).arg(&path).output().unwrap();
    let said = String::from_utf8_lossy(&theirs.stderr);
    let expected =
        "row 3 may be a piece of the one above: put a text of several lines between quotes";
    assert_eq!((said.trim_end(), theirs.stdout.len()), (expected, 0));
}

/// No title says what is between the cells: every row does. The first one alone made a table of one column of the others.
#[test]
fn neutral_a_table_without_titles_may_start_with_any_row() {
    let rows = |table: &str| {
        let mut rows = rows_under(table.as_bytes(), 0).unwrap();
        rows.sort_by(|one, other| one.key.cmp(&other.key));
        rows
    };
    assert_eq!(rows("9;\n1;ada\n"), rows("1;ada\n9;\n"));
    let refused = rows_under(b"9\n1;ada\n", 0).unwrap_err().to_string();
    assert!(refused.starts_with("line 1: this row has 1 cell, and line 2 has 2: "), "{refused}");
    let refused = rows_under(b"9;ada\n1;Smith, Ann\n", 0).unwrap_err().to_string();
    let expected = "the rows have two of `,`, `;` and tab: which one is between the cells? Say it last: `comma`, `semicolon` or `tab`";
    assert_eq!(refused, expected);
}

/// Without titles, the first row is a row as the others.
#[test]
fn neutral_a_table_without_titles_has_one_seal_in_any_order() {
    let folder = TestFolder::new("no-titles");
    let seal = |name: &str, table: &str, count| {
        save(&rows_under(table.as_bytes(), count).unwrap(), &folder.0.join(name)).unwrap()
    };
    let sorted = seal("sorted", "1,ada\n2,jean\n10,grace\n", 0);
    assert_eq!(seal("otherwise", "10,grace\n1,ada\n2,jean\n", 0), sorted);
    let shown = opened(&folder, "sorted", sorted).unwrap();
    assert_eq!(shown, "1,ada\n2,jean\n10,grace\n");
    // The titles are one line, unless somebody says otherwise.
    let usual = sealed(&folder, "usual", MEMBERS);
    assert_eq!(seal("said", MEMBERS, 1), usual);
    assert_ne!(seal("none", MEMBERS, 0), usual);
}

/// Notes of several lines, some of which look like the start of a row, and one longer than two parts: a part that starts in the middle of a cell is read
/// again from the right place, and the line of each row stays the true one.
#[test]
fn derived_a_large_table_read_in_parts_gives_the_same_rows() {
    let note = |number: usize| match (number, number % 3) {
        (3_000, _) => format!("\"{}\"", "3001,a line of a note\n".repeat(30_000)),
        (_, 0) => format!("\"{}\"", "\"\"\n7,\"\"seven\"\",\n".repeat(number % 70 + 1)),
        (_, 1) => "\"two\nlines, and no more\"".to_owned(),
        _ => "a word".to_owned(),
    };
    let mut lines = vec!["card,note".to_owned()];
    lines.extend((0..9_000).map(|number| format!("{number},{}", note(number))));
    let table = lines.join("\n");
    assert!(table.len() > 2_000_000);
    let rows = rows_of(table.as_bytes()).unwrap();
    let texts: Vec<&str> = rows.iter().map(|row| str::from_utf8(&row.text).unwrap()).collect();
    assert!(texts == lines, "{} rows, and not {}", texts.len(), lines.len());

    let last = table.split('\n').count() + 1;
    let again = format!("{table}\n8000,again");
    assert_eq!(refusal(&again), format!("line {last}: another row starts with 8000 too"));
    let open = format!("{table}\n9000,\"never closed\n");
    assert_eq!(refusal(&open), format!("line {last}: a quote opens there, and never closes"));
}

/// The file is on the disk of the other side, who puts another table in its place between the check and the reading.
#[test]
fn breaking_a_table_that_changes_while_it_is_read_deceives_nobody() {
    let folder = TestFolder::new("swapped");
    let seal = sealed(&folder, "true", MEMBERS);
    sealed(&folder, "false", &MEMBERS.replace("jean,80", "jean,480"));
    let path = |name: &str| folder.0.join(name);
    fs::copy(path("true"), path("shown")).unwrap();
    let is_over = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for name in ["false", "true"].into_iter().cycle() {
                fs::copy(path(name), path("next")).unwrap();
                fs::rename(path("next"), path("shown")).ok(); // Windows says no while it is read
                if is_over.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
            }
        });
        let told: Vec<_> = (0..1_000).map(|_| opened(&folder, "shown", seal)).collect();
        is_over.store(true, std::sync::atomic::Ordering::Relaxed);
        let deceived = told.iter().flatten().find(|table| *table != MEMBERS);
        assert_eq!(deceived, None);
        assert!(told.iter().any(Result::is_ok));
    });
}

/// A pipe has no end that the program knows, and whoever opens it waits.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_in_the_place_of_a_sealed_table_is_told() {
    let folder = TestFolder::new("pipe");
    let pipe = folder.0.join("pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let refused = open(&pipe, sealed(&folder, "members", MEMBERS)).unwrap_err().to_string();
    assert_eq!(refused, "this is no file: a pipe, a socket or a device");
}

/// Texts of any kind, drawn at random: what is shown has the rows that were taken, and so the same seal.
#[test]
fn derived_whatever_is_taken_is_read_again_as_it_was() {
    const LETTERS: [char; 12] =
        ['a', 'b', '1', ',', ',', ';', '\t', '"', '"', '\n', '\r', '\u{feff}'];
    let mut state = 2_050_u64;
    let mut draw = |count: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % count as u64).unwrap()
    };
    let mut taken = 0;
    for _ in 0..500_000 {
        let table: String = (0..draw(16)).map(|_| LETTERS[draw(LETTERS.len())]).collect();
        let top_count = draw(3);
        let Ok(rows) = rows_under(table.as_bytes(), top_count) else { continue };
        taken += 1;
        let mut shown = Vec::new();
        write_table(&mut shown, &rows).unwrap();
        assert_eq!(rows_under(&shown, top_count).unwrap(), rows, "{table:?}");
        let texts: Vec<&[u8]> = rows.iter().map(|row| row.text.as_slice()).collect();
        let read = rows_written_here(&texts.join(&b'\n'), top_count).unwrap();
        assert_eq!(read, rows, "{table:?}");
        // Any row may come first once the table is sorted, and each stays as it is.
        let (on_top, below) = rows.split_at(top_count.min(rows.len()));
        let turned: Vec<Row> = on_top.iter().chain(below.iter().rev()).cloned().collect();
        let mut shown = Vec::new();
        write_table(&mut shown, &turned).unwrap();
        assert_eq!(rows_under(&shown, top_count).unwrap(), turned, "{table:?}");
    }
    assert!(taken > 40_000, "{taken}");
}
