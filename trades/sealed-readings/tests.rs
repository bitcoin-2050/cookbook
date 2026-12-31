//! The board seals its days, an inspector checks them, and somebody who writes in the archive tries to change what they say.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::SecretKey;

use crate::readings::{
    check_archive, last_certificate_of, make_keys, read_public_key, read_secret_key,
    readings_of_station, seal_day,
};

const MONDAY: &[u8] = include_bytes!("monday.csv");
const TUESDAY: &[u8] = include_bytes!("tuesday.csv");
/// What the page shows for the two days of the sample.
const SEAL_OF_MONDAY: &str = "4e151f1d3273d68c2135efa7279ddb3c032a47adccb4faf14eff9401844b0efd";
const SEAL_OF_TUESDAY: &str = "2e7604a16da3f2cb30b3de11918982277daca1d9d04f61be49545401cdd64f9b";
const SMALL: &[u8] = b"station,minute,chlorine\nnorth,0,420\nnorth,15,418\nsouth,0,455\n";
const SIGNATURE_BYTES: usize = 5_777;

/// A folder of its own for each test, with the key of a board in it.
struct Board {
    folder: PathBuf,
    secret_key: SecretKey,
    public_key: Vec<u8>,
}

impl Board {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sealed-readings-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        make_keys(&folder.join("board.secret"), &folder.join("board.public")).unwrap();
        let secret_key = read_secret_key(&folder.join("board.secret")).unwrap();
        let public_key = read_public_key(&folder.join("board.public")).unwrap();
        Self { folder, secret_key, public_key }
    }

    fn archive(&self) -> PathBuf {
        self.folder.join("archive")
    }

    fn seal(&self, day: &str, table: &[u8]) -> Result<String, String> {
        seal_day(day, table, &self.archive(), &self.secret_key).map(|sealed| sealed.seal)
    }

    /// Monday and Tuesday of the sample, sealed.
    fn with_two_days() -> Self {
        let board = Self::new();
        board.seal("2026-03-02", MONDAY).unwrap();
        board.seal("2026-03-03", TUESDAY).unwrap();
        board
    }

    /// What the inspector is told of each day: nothing for a day that is as it was sealed.
    fn refusals(&self) -> Vec<Option<String>> {
        let checked = check_archive(&self.archive(), &self.public_key, None).unwrap();
        checked.days.into_iter().map(|(_, verdict)| verdict.err()).collect()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.archive().join(name)
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // a folder that stays does no harm to the next test
    }
}

fn change_in(path: &Path, from: &str, to: &str) {
    let bytes = fs::read(path).unwrap();
    let place = bytes.windows(from.len()).position(|window| window == from.as_bytes()).unwrap();
    let mut changed = bytes;
    changed[place..place + from.len()].copy_from_slice(to.as_bytes());
    fs::write(path, changed).unwrap();
}

/// The files of a folder, with their bytes.
fn content_of(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        files.push((
            path.file_name().unwrap().to_string_lossy().into_owned(),
            fs::read(&path).unwrap(),
        ));
    }
    files.sort();
    files
}

/// The seal of a table, from the text of the page: SHA-256 alone, and no crate of the book.
fn seal_by_hand(table: &[u8]) -> String {
    let rows: Vec<&[u8]> =
        table.split(|byte| *byte == b'\n').filter(|row| !row.is_empty()).collect();
    let mut entries: Vec<([u8; 32], &[u8])> = vec![([0; 32], rows[0])];
    for row in &rows[1..] {
        let cells: Vec<&[u8]> = row.split(|byte| *byte == b',').collect();
        let name = [cells[0], b",", cells[1]].concat();
        entries.push((Sha256::digest(&name), row));
    }
    entries.sort();
    let mut whole = Vec::new();
    for (name, row) in entries {
        whole.extend_from_slice(&name);
        whole.extend_from_slice(&0_u32.to_le_bytes()); // the first piece of the row, and the only one
        whole.extend_from_slice(&2_u32.to_le_bytes());
        whole.extend_from_slice(&[0; 8]);
        whole.push(u8::try_from(row.len() + 1).unwrap()); // these rows are shorter than 252 bytes
        whole.push(0);
        whole.extend_from_slice(row);
    }
    let mut twice = Sha256::digest(&Sha256::digest(&whole));
    twice.reverse();
    hex::encode(&twice)
}

#[test]
fn passing_two_days_are_sealed_and_the_archive_checks() {
    let board = Board::new();
    assert_eq!(board.seal("2026-03-02", MONDAY).unwrap(), SEAL_OF_MONDAY);
    assert_eq!(board.seal("2026-03-03", TUESDAY).unwrap(), SEAL_OF_TUESDAY);

    let checked = check_archive(&board.archive(), &board.public_key, None).unwrap();
    let expected = vec![("2026-03-02".to_owned(), Ok(384)), ("2026-03-03".to_owned(), Ok(384))];
    assert_eq!(checked.days, expected);
    assert!(checked.is_as_sealed());
}

#[test]
fn passing_the_certificate_that_the_inspector_kept_is_found_again() {
    let board = Board::with_two_days();
    let kept = last_certificate_of(&board.archive()).unwrap().unwrap();
    board.seal("2026-03-04", SMALL).unwrap();

    let checked = check_archive(&board.archive(), &board.public_key, Some(&kept)).unwrap();
    assert_eq!(checked.days.len(), 3);
    assert_ne!(checked.last_certificate, Some(kept));
}

#[test]
fn passing_the_readings_of_a_station_come_back_by_their_minute() {
    let board = Board::new();
    board
        .seal("2026-03-02", b"station,minute,level\nb,30,3\na,1000,9\nb,0,1\nb,15,2\nbb,0,7\n")
        .unwrap();
    let readings = readings_of_station(&board.archive(), "2026-03-02", "b").unwrap();
    assert_eq!(readings, ["b,0,1", "b,15,2", "b,30,3"]);
}

#[test]
fn breaking_a_changed_digit_in_a_table_names_its_day() {
    let board = Board::with_two_days();
    change_in(&board.file("2026-03-03.table"), "plant,600,470,1067", "plant,600,470,1007");
    let changed = "one reading at least was changed, removed or added in its table";
    assert_eq!(board.refusals(), [None, Some(changed.to_owned())]);
}

/// "1 of 1 day are not what was sealed", said a check whose archive had one day.
#[test]
fn derived_one_day_that_changed_is_and_two_are() {
    let board = Board::with_two_days();
    let (archive, public) = (board.archive(), board.folder.join("board.public"));
    let mut told = Vec::new();
    for day in ["2026-03-02", "2026-03-03"] {
        change_in(&board.file(&format!("{day}.table")), "plant,600,", "plant,601,");
        let refusal = crate::run(&["check", archive.to_str().unwrap(), public.to_str().unwrap()]);
        told.extend(refusal.unwrap_err().lines().last().map(str::to_owned));
    }
    assert_eq!(told, ["1 of 2 days is not what was sealed", "2 of 2 days are not what was sealed"]);
}

#[test]
fn breaking_a_removed_day_is_seen_at_the_next_one() {
    let board = Board::with_two_days();
    board.seal("2026-03-04", SMALL).unwrap();
    fs::remove_file(board.file("2026-03-03.certificate")).unwrap();
    fs::remove_file(board.file("2026-03-03.table")).unwrap();
    let removed = "a day was removed, added or changed before it";
    assert_eq!(board.refusals(), [None, Some(removed.to_owned())]);
}

#[test]
fn breaking_the_table_of_another_day_is_told() {
    let board = Board::with_two_days();
    fs::copy(board.file("2026-03-02.table"), board.file("2026-03-03.table")).unwrap();
    assert_eq!(board.refusals(), [None, Some("its table is that of another day".to_owned())]);
}

#[test]
fn breaking_a_table_that_is_gone_is_told() {
    let board = Board::with_two_days();
    fs::remove_file(board.file("2026-03-02.table")).unwrap();
    let refusals = board.refusals();
    assert!(refusals[0].as_ref().unwrap().starts_with("its table: "), "{refusals:?}");
    assert_eq!(refusals[1], None);
}

#[test]
fn breaking_an_archive_signed_by_another_key_is_refused() {
    let board = Board::with_two_days();
    let stranger = Board::new();
    let checked = check_archive(&board.archive(), &stranger.public_key, None).unwrap();
    let not_ours =
        "its certificate: this signature is not that of this message, in this context, by this key";
    assert_eq!(checked.days.len(), 2);
    for (_, verdict) in checked.days {
        assert_eq!(verdict, Err(not_ours.to_owned()));
    }
}

#[test]
fn breaking_a_changed_line_of_a_certificate_is_refused() {
    let board = Board::with_two_days();
    change_in(&board.file("2026-03-02.certificate"), "readings=384", "readings=383");
    let refusals = board.refusals();
    let not_ours =
        "its certificate: this signature is not that of this message, in this context, by this key";
    assert_eq!(refusals[0], Some(not_ours.to_owned()));
    // The certificate of Monday is another file now, and that of Tuesday names the true one.
    assert_eq!(refusals[1], Some("a day was removed, added or changed before it".to_owned()));
}

#[test]
fn breaking_a_certificate_under_the_name_of_another_day_is_refused() {
    let board = Board::new();
    board.seal("2026-03-02", SMALL).unwrap();
    fs::rename(board.file("2026-03-02.certificate"), board.file("2026-03-09.certificate")).unwrap();
    assert_eq!(board.refusals(), [Some("its certificate is that of 2026-03-02".to_owned())]);
}

#[test]
fn breaking_an_archive_put_back_from_an_older_copy_lacks_the_kept_certificate() {
    let board = Board::with_two_days();
    let kept = last_certificate_of(&board.archive()).unwrap().unwrap();
    // The copy of Monday evening: every file of it is true.
    fs::remove_file(board.file("2026-03-03.certificate")).unwrap();
    fs::remove_file(board.file("2026-03-03.table")).unwrap();
    assert_eq!(board.refusals(), [None]);

    let refusal = check_archive(&board.archive(), &board.public_key, Some(&kept)).unwrap_err();
    assert!(
        refusal.ends_with("its last days were cut, or it was put back from an older copy"),
        "{refusal}"
    );
}

#[test]
fn breaking_a_day_is_sealed_once() {
    let board = Board::with_two_days();
    let refusal = board.seal("2026-03-03", SMALL).unwrap_err();
    assert_eq!(refusal, "2026-03-03 is sealed already, and a sealed day is never written again");
}

#[test]
fn breaking_a_day_before_the_last_one_is_refused() {
    let board = Board::with_two_days();
    let refusal = board.seal("2026-03-01", SMALL).unwrap_err();
    let expected =
        "2026-03-03 is sealed already: days are sealed in order, and 2026-03-01 comes before it";
    assert_eq!(refusal, expected);
}

#[test]
fn breaking_two_readings_of_one_station_and_minute_are_refused() {
    let board = Board::new();
    let refusal = board
        .seal("2026-03-02", b"station,minute,level\nnorth,0,1\nsouth,0,2\nnorth,0,3\n")
        .unwrap_err();
    assert!(refusal.starts_with("two readings for the same station and minute: "), "{refusal}");
    assert!(refusal.contains("north,0,1") && refusal.contains("north,0,3"), "{refusal}");
}

#[test]
fn breaking_a_row_with_another_number_of_cells_is_refused() {
    let board = Board::new();
    let refusal = board
        .seal("2026-03-02", b"station,minute,level,pump\nnorth,0,1,0\nnorth,15,2\n")
        .unwrap_err();
    assert_eq!(refusal, "line 3: it has 3 cells, and the titles have 4");
}

#[test]
fn breaking_a_row_without_a_measure_or_without_a_name_is_refused() {
    let board = Board::new();
    let too_short = board.seal("2026-03-02", b"station,minute\nnorth,0\n").unwrap_err();
    assert_eq!(
        too_short,
        "line 1: a row has its station, its minute, and one measure at least, with commas between them"
    );
    for table in [
        &b"station,minute,level\n,0,1\n"[..],
        b"station,minute,level\nnorth,,1\n",
        b"station,minute,level\nnorth,0,\n",
    ] {
        let refusal = board.seal("2026-03-02", table).unwrap_err();
        assert_eq!(refusal, "line 2: its station, its minute and its last cell must not be empty");
    }
}

#[test]
fn breaking_a_table_without_a_reading_is_refused() {
    let board = Board::new();
    // The historian was still writing: 3468 would be sealed as 346.
    let refusal = board.seal("2026-03-02", b"station,minute,level\nnorth,0,346").unwrap_err();
    assert_eq!(
        refusal,
        "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line"
    );
    let empty = "there is no reading in this table: an empty day is not sealed";
    assert_eq!(board.seal("2026-03-02", b"").unwrap_err(), empty);
    assert_eq!(board.seal("2026-03-02", b"station,minute,level\n\n").unwrap_err(), empty);
    assert!(!board.archive().join("2026-03-02.certificate").exists());
}

#[test]
fn breaking_an_accent_or_a_quote_is_refused() {
    let board = Board::new();
    let plain = "only plain letters, digits and signs, without quotes: write a name with an accent without it";
    for table in [
        "station,minute,level\nch\u{e2}teau,0,1\n",
        "station,minute,level\n\"north\",0,1\n",
        "station,minute,level\nnorth\t,0,1\n",
    ] {
        assert_eq!(
            board.seal("2026-03-02", table.as_bytes()).unwrap_err(),
            format!("line 2: {plain}")
        );
    }
}

#[test]
fn breaking_a_row_longer_than_the_format_takes_is_refused() {
    let board = Board::new();
    let longest =
        format!("station,minute,note\nnorth,0,{}\n", "x".repeat(9_999 - "north,0,".len()));
    board.seal("2026-03-02", longest.as_bytes()).unwrap();
    let too_long =
        format!("station,minute,note\nnorth,0,{}\n", "x".repeat(10_000 - "north,0,".len()));
    let refusal = board.seal("2026-03-03", too_long.as_bytes()).unwrap_err();
    assert_eq!(refusal, "line 2: it has 10000 bytes, and a row has 9999 at most");
}

#[test]
fn breaking_a_day_that_is_no_date_is_refused() {
    let board = Board::new();
    for day in ["", "2026-3-2", "02-03-2026", "2026/03/02", "2026-03-02 ", "../2026-03-02"] {
        let refusal = board.seal(day, SMALL).unwrap_err();
        assert!(
            refusal
                .ends_with("is not a day: write the year, the month and the day, as in 2026-03-02"),
            "{refusal}"
        );
    }
    assert!(!board.archive().exists());
}

/// A slip of the finger was signed, and stayed in the archive for ever: every true day until the next year was refused after it.
#[test]
fn breaking_a_day_that_is_in_no_calendar_is_refused() {
    let board = Board::new();
    let impossible =
        ["2027-13-45", "2027-00-10", "2027-04-31", "2027-02-29", "2100-02-29", "2027-06-00"];
    for day in impossible {
        let refusal = board.seal(day, SMALL).unwrap_err();
        assert!(refusal.starts_with(&format!("{day:?} is not a day: ")), "{refusal}");
    }
    assert!(!board.archive().exists());
    for day in ["2000-02-29", "2027-02-28", "2028-02-29", "2028-04-30", "2028-12-31"] {
        board.seal(day, SMALL).unwrap();
    }
}

/// The archive was emptied, or the path is that of another folder: "0 days, all as they were sealed" kept a script green.
#[test]
fn breaking_an_archive_without_a_day_is_not_as_it_was_sealed() {
    let board = Board::new();
    let (empty, public) = (board.folder.join("empty"), board.folder.join("board.public"));
    fs::create_dir(&empty).unwrap();
    let empty = empty.to_str().unwrap();
    let refusal = crate::run(&["check", empty, public.to_str().unwrap()]).unwrap_err();
    assert_eq!(refusal, format!("{empty}: no day is sealed here"));
}

#[test]
fn breaking_a_damaged_secret_key_is_refused() {
    let board = Board::new();
    let path = board.folder.join("board.secret");
    let mut bytes = fs::read(&path).unwrap();
    bytes[40] ^= 1;
    let damaged = board.folder.join("damaged.secret");
    fs::write(&damaged, &bytes).unwrap();
    let refusal = read_secret_key(&damaged).unwrap_err();
    assert!(
        refusal.ends_with("this key is damaged: take the copy that you keep in a safe"),
        "{refusal}"
    );

    fs::write(&damaged, &bytes[..81]).unwrap();
    assert!(read_secret_key(&damaged).is_err());
    let refusal = read_public_key(&damaged).unwrap_err();
    assert!(refusal.ends_with("a public key has 48 bytes, and this file 81"), "{refusal}");
}

#[test]
fn breaking_a_key_is_never_written_over() {
    let board = Board::new();
    let before = fs::read(board.folder.join("board.secret")).unwrap();
    let refusal = make_keys(&board.folder.join("board.secret"), &board.folder.join("other.public"))
        .unwrap_err();
    assert!(
        refusal.ends_with("there is a file of this name already: take another name"),
        "{refusal}"
    );
    assert_eq!(fs::read(board.folder.join("board.secret")).unwrap(), before);
}

#[test]
fn breaking_a_second_program_is_told_to_wait_while_one_seals() {
    let board = Board::new();
    fs::create_dir_all(board.archive()).unwrap();
    // Another program holds the archive.
    let held =
        File::options().create(true).truncate(false).write(true).open(board.file("lock")).unwrap();
    held.lock().unwrap();
    let refusal = board.seal("2026-03-02", SMALL).unwrap_err();
    assert!(
        refusal.ends_with("another program seals a day in it now: wait for it, then try again"),
        "{refusal}"
    );
    held.unlock().unwrap();
    board.seal("2026-03-02", SMALL).unwrap();
}

#[test]
fn neutral_the_order_of_the_rows_does_not_change_the_seal() {
    let board = Board::new();
    let mut rows: Vec<&[u8]> =
        MONDAY.split(|byte| *byte == b'\n').filter(|row| !row.is_empty()).collect();
    rows[1..].reverse();
    let reversed = [&rows.join(&b'\n')[..], b"\n"].concat();
    assert_eq!(board.seal("2026-03-02", &reversed).unwrap(), SEAL_OF_MONDAY);
}

#[test]
fn neutral_the_line_ends_of_windows_and_empty_lines_do_not_change_the_seal() {
    let board = Board::new();
    let text = String::from_utf8(MONDAY.to_vec()).unwrap();
    let from_windows = text.replace('\n', "\r\n") + "\r\n\r\n";
    assert_eq!(board.seal("2026-03-02", from_windows.as_bytes()).unwrap(), SEAL_OF_MONDAY);
}

#[test]
fn neutral_checking_writes_nothing_in_the_archive() {
    let board = Board::with_two_days();
    let before = content_of(&board.archive());
    check_archive(&board.archive(), &board.public_key, None).unwrap();
    readings_of_station(&board.archive(), "2026-03-02", "plant").unwrap();
    last_certificate_of(&board.archive()).unwrap();
    assert_eq!(content_of(&board.archive()), before);
}

#[test]
fn neutral_what_a_stopped_run_left_does_not_count() {
    let board = Board::new();
    board.seal("2026-03-02", MONDAY).unwrap();
    // Stopped after the table of Tuesday, before its certificate: the day was never sealed.
    fs::write(board.file("2026-03-03.table"), b"half of a table").unwrap();
    fs::write(board.file("2026-03-03.table.unfinished"), b"half").unwrap();
    fs::write(board.file("2026-03-03.certificate.unfinished"), b"half").unwrap();
    assert_eq!(board.refusals(), [None]);

    assert_eq!(board.seal("2026-03-03", TUESDAY).unwrap(), SEAL_OF_TUESDAY);
    assert_eq!(board.refusals(), [None, None]);
}

#[test]
fn inverse_what_was_sealed_is_read_back_row_for_row() {
    let board = Board::with_two_days();
    let text = String::from_utf8(TUESDAY.to_vec()).unwrap();
    for station in ["north-tower", "south-tower", "plant", "booster-7"] {
        let start = format!("{station},");
        let written: Vec<&str> = text.lines().filter(|row| row.starts_with(&start)).collect();
        let read = readings_of_station(&board.archive(), "2026-03-03", station).unwrap();
        assert_eq!(read, written);
        assert_eq!(read.len(), 96);
    }
    assert!(readings_of_station(&board.archive(), "2026-03-03", "station").unwrap().is_empty());
}

#[test]
fn derived_the_seal_is_made_again_with_sha256_alone() {
    assert_eq!(seal_by_hand(MONDAY), SEAL_OF_MONDAY);
    assert_eq!(seal_by_hand(TUESDAY), SEAL_OF_TUESDAY);
    let board = Board::new();
    assert_eq!(board.seal("2026-03-02", SMALL).unwrap(), seal_by_hand(SMALL));
}

#[test]
fn derived_the_same_key_and_the_same_days_give_the_same_certificates() {
    let board = Board::with_two_days();
    let first = content_of(&board.archive());
    fs::remove_dir_all(board.archive()).unwrap();
    board.seal("2026-03-02", MONDAY).unwrap();
    board.seal("2026-03-03", TUESDAY).unwrap();
    assert_eq!(content_of(&board.archive()), first);
}

#[test]
fn derived_a_certificate_is_five_lines_and_a_signature() {
    let board = Board::with_two_days();
    let monday = fs::read(board.file("2026-03-02.certificate")).unwrap();
    let tuesday = fs::read_to_string(board.file("2026-03-03.certificate")).unwrap();
    let lines: Vec<&str> = tuesday.lines().collect();
    assert_eq!(lines[0], "certificate of a day of readings, v1");
    assert_eq!(lines[1], "day=2026-03-03");
    assert_eq!(lines[2], "readings=384");
    assert_eq!(lines[3], format!("seal={SEAL_OF_TUESDAY}"));
    assert_eq!(lines[4], format!("previous={}", hex::encode(&Sha256::digest(&monday))));
    assert_eq!(lines[5].len(), "signature=".len() + 2 * SIGNATURE_BYTES);
    assert_eq!(lines.len(), 6);
    assert!(String::from_utf8(monday).unwrap().contains("\nprevious=first\n"));
}

#[test]
fn derived_the_last_certificate_is_the_sha256_of_its_file() {
    let board = Board::with_two_days();
    let tuesday = fs::read(board.file("2026-03-03.certificate")).unwrap();
    let digest = hex::encode(&Sha256::digest(&tuesday));
    assert_eq!(last_certificate_of(&board.archive()).unwrap(), Some(digest.clone()));
    let checked = check_archive(&board.archive(), &board.public_key, None).unwrap();
    assert_eq!(checked.last_certificate, Some(digest));
    let empty = Board::new();
    fs::create_dir_all(empty.archive()).unwrap();
    assert_eq!(last_certificate_of(&empty.archive()).unwrap(), None);
}

#[test]
fn inverse_help_is_an_answer_and_a_wrong_line_an_error() {
    assert_eq!(crate::run(&["--help"]), Ok(crate::USAGE.to_owned()));
    assert_eq!(crate::run(&["seall"]), Err(crate::USAGE.to_owned()));
}
