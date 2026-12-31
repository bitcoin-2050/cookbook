//! One table of readings a day, sealed and signed, that an inspector checks years later without trusting the computer that kept it.
//!
//! A day is two files in the archive. `<day>.table` holds the readings, in the format of a snapshot: its seal is the SHA-256 of them all.
//! `<day>.certificate` is a text of a few lines, signed with SHRINCS: the day, the number of readings, the seal, and the SHA-256 of the
//! certificate of the day before. So one changed digit, a day that was removed, or two days that were exchanged are all seen.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::Path;

use bitcoin2050_primitives::{BlockHash, Hash256, Sha256, hex};
use bitcoin2050_shrincs::{
    FxmssStructure, SecretKey, Sha256Engine, TreeShape, generate_keys, sign_stateless, verify, wipe,
};
use bitcoin2050_snapshot::{
    Coin, Network, OutPoint, ReadProgress, SetHasher, SnapshotAnchor, SnapshotCoin,
    SnapshotMetadata, SnapshotReader, SnapshotWriter, UtxoSetHash, VerifyError,
    compare_in_database_order, verify_snapshot,
};

use crate::new_file::{Held, NewFile, hold, refuse_if_others_read, remove_abandoned};

/// Ties a signature to these certificates: one made here is good for nothing elsewhere. Write your own, the same where you seal and where you
/// check.
const CONTEXT: &[u8] = b"certificate of a day of readings, my-water-board v1";
/// The first line of a certificate, so that another file is told at once.
const HEADING: &str = "certificate of a day of readings, v1";
const SEED_BYTES: usize = 48;
const SECRET_KEY_BYTES: usize = 82;
const PUBLIC_KEY_BYTES: usize = 48;
/// The shape of the key. These certificates are signed without a state, and this shape is the quickest to make.
const TREE_DEPTH: u8 = 255;
/// In front of each row in the table, so that a row may start with any character: the format refuses the letter `j` there.
const MARK: u8 = 0;
/// The format takes 10,000 bytes for an entry, the mark included.
const MOST_ROW_BYTES: usize = 9_999;
/// A reading is named by its first two cells, its station and its minute, and holds one measure at least.
const NAMING_CELLS: usize = 2;
const FEWEST_CELLS: usize = NAMING_CELLS + 1;
/// The titles are an entry too, under this name, that no SHA-256 gives.
const NAME_OF_THE_TITLES: [u8; 32] = [0; 32];
/// The format wants a network and a height. They say nothing here: the certificate carries the day.
const NETWORK: Network = Network::Regtest;
const HEIGHT: u32 = 1;
/// A certificate is a few lines and a signature of 5,777 bytes in hexadecimal: a longer file is not one.
const MOST_CERTIFICATE_BYTES: u64 = 16 * 1024;
const FIRST_DAY: &str = "first";
const TABLE: &str = ".table";
const CERTIFICATE: &str = ".certificate";
const LOCK: &str = "lock";

/// What `seal_day` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedDay {
    pub day: String,
    pub readings: u64,
    /// 64 hexadecimal digits: the same table gives the same ones, whatever the order of its rows.
    pub seal: String,
}

/// What `check_archive` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// Each day in order, with its number of readings, or why it is not what was sealed.
    pub days: Vec<(String, Result<u64, String>)>,
    /// The SHA-256 of the last certificate, or nothing for an empty archive. Whoever inspects keeps it: it stands for every day so far.
    pub last_certificate: Option<String>,
}

impl Checked {
    pub fn is_as_sealed(&self) -> bool {
        self.days.iter().all(|(_, verdict)| verdict.is_ok())
    }
}

/// Makes the key of the board, once. The secret one is for its account alone, and is never written over.
pub fn make_keys(secret: &Path, public: &Path) -> Result<(), String> {
    let mut seed = [0; SEED_BYTES];
    getrandom::fill(&mut seed)
        .map_err(|error| format!("no random bytes from the system: {error}"))?;
    let secret_key = generate_keys(&seed, structure()?);
    wipe(&mut seed);
    let mut bytes = [0; SECRET_KEY_BYTES];
    secret_key.write_to(&mut bytes);
    let written = write_new(secret, NewFile::create_private, &bytes);
    wipe(&mut bytes);
    written?;
    write_new(public, NewFile::create, &secret_key.public_key().to_bytes())
}

/// As much work as making the key: once, when your program starts.
pub fn read_secret_key(path: &Path) -> Result<SecretKey, String> {
    let mut bytes = fs::read(path).map_err(|error| named(path, &error))?;
    let secret_key = SecretKey::from_bytes(&bytes);
    wipe(&mut bytes);
    let secret_key = secret_key.map_err(|error| named(path, &error))?;
    // One changed bit could say another shape, that would take hours to check: ours is asked for.
    if !secret_key.is_consistent_with(structure()?, Sha256Engine::fastest()) {
        return Err(named(path, &"this key is damaged: take the copy that you keep in a safe"));
    }
    refuse_if_others_read(path, "key").map_err(|error| error.to_string())?;
    Ok(secret_key)
}

pub fn read_public_key(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|error| named(path, &error))?;
    if bytes.len() != PUBLIC_KEY_BYTES {
        let why =
            format!("a public key has {PUBLIC_KEY_BYTES} bytes, and this file {}", bytes.len());
        return Err(named(path, &why));
    }
    Ok(bytes)
}

/// Each evening: writes the table of the day in the archive, then its certificate. `table` is the text of a CSV file: a line of titles, then
/// a reading a line, whose first two cells are the station and the minute. A day is sealed once, and after those that are there.
pub fn seal_day(
    day: &str,
    table: &[u8],
    archive: &Path,
    secret_key: &SecretKey,
) -> Result<SealedDay, String> {
    check_the_form_of(day)?;
    let rows = rows_of(table)?;
    fs::create_dir_all(archive).map_err(|error| named(archive, &error))?;
    // Held until the end: two programs at once would give one day to two tables.
    let _alone = hold_the_archive(archive)?;
    remove_abandoned(archive).map_err(|error| error.to_string())?;
    let previous = certificate_before(archive, day)?;

    let table_file = archive.join(format!("{day}{TABLE}"));
    let seal = write_table(day, &rows, &table_file)?;
    let readings = rows.len() as u64 - 1;
    let body = body_of_certificate(day, readings, &seal.to_display_hex(), &previous);
    let signature = sign_stateless(body.as_bytes(), CONTEXT, secret_key, None)
        .map_err(|error| format!("the certificate of {day} could not be signed: {error}"))?;
    let certificate = format!("{body}signature={}\n", hex::encode(signature.as_bytes()));
    // The certificate comes last: a day without it was never sealed, and its table is written again.
    write_whole(&archive.join(format!("{day}{CERTIFICATE}")), certificate.as_bytes())?;
    Ok(SealedDay { day: day.to_owned(), readings, seal: seal.to_display_hex() })
}

/// Reads every day of the archive: its signature, its place after the day before, and its whole table. `kept` is the SHA-256 of a certificate
/// that the inspector wrote down one day: an archive that no longer holds it was cut, or put back from an older copy.
pub fn check_archive(
    archive: &Path,
    public_key: &[u8],
    kept: Option<&str>,
) -> Result<Checked, String> {
    let mut previous = FIRST_DAY.to_owned();
    let mut days = Vec::new();
    let mut has_the_kept_one = kept.is_none();
    for day in days_of(archive)? {
        let path = archive.join(format!("{day}{CERTIFICATE}"));
        let certificate = read_certificate(&path)?;
        let verdict = check_day(archive, &day, &certificate, public_key, &previous);
        previous = hex::encode(&Sha256::digest(&certificate));
        has_the_kept_one |= kept == Some(previous.as_str());
        days.push((day, verdict));
    }
    if !has_the_kept_one {
        let why = "the certificate that you kept is not in it: its last days were cut, or it was put back from an older copy";
        return Err(named(archive, &why));
    }
    let last_certificate = (!days.is_empty()).then_some(previous);
    Ok(Checked { days, last_certificate })
}

/// The SHA-256 of the last certificate of the archive, as `check_archive` gives it: nothing for an archive without a day. It checks nothing.
pub fn last_certificate_of(archive: &Path) -> Result<Option<String>, String> {
    let Some(last) = days_of(archive)?.pop() else { return Ok(None) };
    let certificate = read_certificate(&archive.join(format!("{last}{CERTIFICATE}")))?;
    Ok(Some(hex::encode(&Sha256::digest(&certificate))))
}

/// The readings of one station on one day, by their minute. Check the archive first: this reads the table, and believes it.
pub fn readings_of_station(
    archive: &Path,
    day: &str,
    station: &str,
) -> Result<Vec<String>, String> {
    check_the_form_of(day)?;
    let path = archive.join(format!("{day}{TABLE}"));
    let file = File::open(&path).map_err(|error| named(&path, &error))?;
    let mut reader = SnapshotReader::open(file).map_err(|error| named(&path, &error))?;
    let start = format!("{station},");
    let mut readings: Vec<(i64, String)> = Vec::new();
    let mut entry = SnapshotCoin::empty();
    while reader.read_coin(&mut entry).map_err(|error| named(&path, &error))?
        == ReadProgress::CoinRead
    {
        if entry.outpoint.txid == NAME_OF_THE_TITLES {
            continue;
        }
        let content: &[u8] = &entry.coin.script_pubkey;
        let row = content.strip_prefix(&[MARK]).unwrap_or(content);
        if let Some(after_the_station) = row.strip_prefix(start.as_bytes()) {
            let row_text = String::from_utf8_lossy(row).into_owned();
            readings.push((minute_of(after_the_station), row_text));
        }
    }
    readings.sort();
    Ok(readings.into_iter().map(|(_, row)| row).collect())
}

/// A minute that is no number comes last, and its reading is still shown.
fn minute_of(after_the_station: &[u8]) -> i64 {
    let text = String::from_utf8_lossy(after_the_station);
    let minute = text.split(',').next().and_then(|minute| minute.parse().ok());
    minute.unwrap_or(i64::MAX)
}

fn structure() -> Result<FxmssStructure, String> {
    FxmssStructure::new(TreeShape::Unbalanced, TREE_DEPTH).map_err(|error| error.to_string())
}

/// `2026-03-02`: days are then in order when their names are.
fn check_the_form_of(day: &str) -> Result<(), String> {
    let bytes = day.as_bytes();
    let has_the_form = bytes.len() == 10
        && bytes.iter().enumerate().all(|(place, byte)| match place {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if has_the_form && is_in_the_calendar(day) {
        return Ok(());
    }
    Err(format!("{day:?} is not a day: write the year, the month and the day, as in 2026-03-02"))
}

/// A slip of the finger, `2027-13-45`, would be signed for ever, and the true days that come before it in the order of the names would be refused.
fn is_in_the_calendar(day: &str) -> bool {
    let numbers: Vec<u32> = day.split('-').filter_map(|digits| digits.parse().ok()).collect();
    let [year, month, day] = numbers[..] else { return false };
    let is_leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let last_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=last_day).contains(&day)
}

/// The titles, then the readings, each as it is written in the table. Nothing is sealed that could be read in two ways.
fn rows_of(table: &[u8]) -> Result<Vec<&[u8]>, String> {
    let mut rows = Vec::new();
    let mut cells_in_the_titles = None;
    for (place, line) in table.split(|byte| *byte == b'\n').enumerate() {
        let line = line.strip_suffix(b"\r").unwrap_or(line); // the line ends of Windows
        if line.is_empty() {
            continue;
        }
        let cells = check_row(line, cells_in_the_titles)
            .map_err(|why| format!("line {}: {why}", place + 1))?;
        cells_in_the_titles = Some(cells);
        rows.push(line);
    }
    if rows.len() < 2 {
        return Err("there is no reading in this table: an empty day is not sealed".to_owned());
    }
    if !table.ends_with(b"\n") {
        // A number that has lost its last digit is a number too, and a day is sealed once.
        return Err("the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line".to_owned());
    }
    Ok(rows)
}

/// How many cells the row has, once it is one that can be sealed. `cells_in_the_titles` is nothing for the titles themselves.
fn check_row(line: &[u8], cells_in_the_titles: Option<usize>) -> Result<usize, String> {
    let is_plain = line.iter().all(|byte| (b' '..=b'~').contains(byte)) && !line.contains(&b'"');
    if !is_plain {
        return Err("only plain letters, digits and signs, without quotes: write a name with an accent without it".to_owned());
    }
    if line.len() > MOST_ROW_BYTES {
        return Err(format!("it has {} bytes, and a row has {MOST_ROW_BYTES} at most", line.len()));
    }
    let cells: Vec<&[u8]> = line.split(|byte| *byte == b',').collect();
    if cells.len() < FEWEST_CELLS {
        return Err(
            "a row has its station, its minute, and one measure at least, with commas between them"
                .to_owned(),
        );
    }
    if let Some(expected) = cells_in_the_titles.filter(|expected| *expected != cells.len()) {
        let word = if cells.len() == 1 { "cell" } else { "cells" };
        return Err(format!("it has {} {word}, and the titles have {expected}", cells.len()));
    }
    let has_an_empty_name = cells.iter().take(NAMING_CELLS).any(|cell| cell.is_empty());
    let has_an_empty_end = cells.last().is_some_and(|cell| cell.is_empty());
    if has_an_empty_name || has_an_empty_end {
        return Err("its station, its minute and its last cell must not be empty".to_owned());
    }
    Ok(cells.len())
}

/// The name of a reading in the table: the SHA-256 of its station and its minute.
fn name_of(row: &[u8]) -> [u8; 32] {
    let mut commas =
        row.iter().enumerate().filter(|(_, byte)| **byte == b',').map(|(place, _)| place);
    let end = commas.nth(NAMING_CELLS - 1).unwrap_or(row.len());
    Sha256::digest(&row[..end])
}

/// What names a day in its table: the format has a field for that.
fn mark_of(day: &str) -> BlockHash {
    BlockHash::from_hash(Hash256::from_bytes(Sha256::digest(
        format!("readings of {day}").as_bytes(),
    )))
}

/// The entries of the table, in the only order that the format takes: the titles under a name of their own, then each reading under its name.
fn entries_in_order<'table>(
    rows: &[&'table [u8]],
) -> Result<Vec<(OutPoint, &'table [u8])>, String> {
    let (titles, readings) = rows.split_first().ok_or("a table without titles")?;
    let mut entries = Vec::with_capacity(rows.len());
    entries.push((OutPoint { txid: NAME_OF_THE_TITLES, output_index: 0 }, *titles));
    for row in readings {
        entries.push((OutPoint { txid: name_of(row), output_index: 0 }, *row));
    }
    entries.sort_unstable_by(|one, other| compare_in_database_order(&one.0, &other.0));
    if let Some([one, other]) = entries.windows(2).find(|pair| pair[0].0 == pair[1].0) {
        let (one, other) = (String::from_utf8_lossy(one.1), String::from_utf8_lossy(other.1));
        return Err(format!("two readings for the same station and minute: {one:?} and {other:?}"));
    }
    Ok(entries)
}

/// Writes the table under a name of its own, gives it its name once it is whole and on the disk, and says its seal.
fn write_table(day: &str, rows: &[&[u8]], table_file: &Path) -> Result<UtxoSetHash, String> {
    let entries = entries_in_order(rows)?;
    let of_the_table = |error: &dyn std::fmt::Display| named(table_file, error);
    let metadata = SnapshotMetadata {
        network: NETWORK,
        base_block_hash: mark_of(day),
        coin_count: entries.len() as u64,
    };
    let file = NewFile::in_place_of(table_file).map_err(|error| error.to_string())?;
    let mut writer = SnapshotWriter::new(BufWriter::new(file), &metadata)
        .map_err(|error| of_the_table(&error))?;
    let mut hasher = SetHasher::new();
    for (outpoint, row) in &entries {
        let mut content = Vec::with_capacity(row.len() + 1);
        content.push(MARK);
        content.extend_from_slice(row);
        let coin = Coin {
            height: HEIGHT,
            is_coinbase: false,
            amount_sats: 0,
            script_pubkey: content.into(),
        };
        writer.write_coin(outpoint, &coin).map_err(|error| of_the_table(&error))?;
        let entry = SnapshotCoin { outpoint: *outpoint, coin };
        hasher.add(&entry).map_err(|error| of_the_table(&error))?;
    }
    let buffered = writer.finish().map_err(|error| of_the_table(&error))?;
    let file = buffered.into_inner().map_err(|error| of_the_table(&error.into_error()))?;
    let seal = hasher.finish().map_err(|error| of_the_table(&error))?;
    file.replace().map_err(|error| error.to_string())?;
    Ok(seal)
}

fn body_of_certificate(day: &str, readings: u64, seal: &str, previous: &str) -> String {
    format!("{HEADING}\nday={day}\nreadings={readings}\nseal={seal}\nprevious={previous}\n")
}

/// The SHA-256 of the certificate of the last day, or `first`. An error when `day` does not come after it.
fn certificate_before(archive: &Path, day: &str) -> Result<String, String> {
    let days = days_of(archive)?;
    let Some(last) = days.last() else { return Ok(FIRST_DAY.to_owned()) };
    if last.as_str() == day {
        return Err(format!("{day} is sealed already, and a sealed day is never written again"));
    }
    if last.as_str() > day {
        return Err(format!(
            "{last} is sealed already: days are sealed in order, and {day} comes before it"
        ));
    }
    let certificate = read_certificate(&archive.join(format!("{last}{CERTIFICATE}")))?;
    Ok(hex::encode(&Sha256::digest(&certificate)))
}

/// The days that have a certificate, in order.
fn days_of(archive: &Path) -> Result<Vec<String>, String> {
    let mut days = Vec::new();
    for entry in fs::read_dir(archive).map_err(|error| named(archive, &error))? {
        let name = entry.map_err(|error| named(archive, &error))?.file_name();
        let day = name.to_str().and_then(|name| name.strip_suffix(CERTIFICATE));
        if let Some(day) = day.filter(|day| check_the_form_of(day).is_ok()) {
            days.push(day.to_owned());
        }
    }
    days.sort();
    Ok(days)
}

fn read_certificate(path: &Path) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path).map_err(|error| named(path, &error))?.len();
    if size > MOST_CERTIFICATE_BYTES {
        return Err(named(path, &format!("{size} bytes: this is no certificate")));
    }
    fs::read(path).map_err(|error| named(path, &error))
}

/// The number of readings of a day, once everything about it is what the board signed.
fn check_day(
    archive: &Path,
    day: &str,
    certificate: &[u8],
    public_key: &[u8],
    previous: &str,
) -> Result<u64, String> {
    let body = signed_body_of(certificate, public_key)?;
    if body.lines().next() != Some(HEADING) {
        return Err("its certificate is of another kind, or of another version".to_owned());
    }
    if field_of(body, "day")? != day {
        return Err(format!("its certificate is that of {}", field_of(body, "day")?));
    }
    if field_of(body, "previous")? != previous {
        return Err("a day was removed, added or changed before it".to_owned());
    }
    let readings: u64 = field_of(body, "readings")?
        .parse()
        .map_err(|_| "its number of readings is no number".to_owned())?;
    let seal = UtxoSetHash::from_display_hex(field_of(body, "seal")?)
        .map_err(|error| format!("its seal: {error}"))?;
    check_table(&archive.join(format!("{day}{TABLE}")), day, seal, readings)?;
    Ok(readings)
}

/// The lines that the board signed. Nothing of the certificate is believed before this gives them.
fn signed_body_of<'certificate>(
    certificate: &'certificate [u8],
    public_key: &[u8],
) -> Result<&'certificate str, String> {
    let text =
        std::str::from_utf8(certificate).map_err(|_| "its certificate is not a text".to_owned())?;
    let (body, signature) =
        text.rsplit_once("signature=").ok_or("its certificate has no signature")?;
    let signature = hex::decode(signature.trim_end())
        .map_err(|_| "its signature is not in hexadecimal".to_owned())?;
    verify(body.as_bytes(), &signature, CONTEXT, public_key)
        .map_err(|error| format!("its certificate: {}", error.explanation()))?;
    Ok(body)
}

fn field_of<'body>(body: &'body str, name: &str) -> Result<&'body str, String> {
    let value = body.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
    value.ok_or_else(|| format!("its certificate has no line {name}"))
}

/// What a refusal of the table means for whoever inspects readings: the crate speaks of coins and of blocks.
fn in_words(refusal: &VerifyError) -> String {
    match refusal {
        VerifyError::HashMismatch { .. } => {
            "one reading at least was changed, removed or added in its table".to_owned()
        }
        VerifyError::BaseBlockMismatch { .. } => "its table is that of another day".to_owned(),
        other => format!("its table is damaged ({other})"),
    }
}

/// Reads the whole table: it must be that of this day, with this seal and this number of readings.
fn check_table(
    table_file: &Path,
    day: &str,
    seal: UtxoSetHash,
    readings: u64,
) -> Result<(), String> {
    let anchor = SnapshotAnchor::from_trusted_values(NETWORK, HEIGHT, mark_of(day), seal);
    let file = File::open(table_file).map_err(|error| format!("its table: {error}"))?;
    let verified = verify_snapshot(file, &anchor).map_err(|refusal| in_words(&refusal))?;
    // The titles are an entry of the table, and no reading.
    if verified.metadata().coin_count != readings.saturating_add(1) {
        return Err("its table has another number of readings than its certificate".to_owned());
    }
    Ok(())
}

/// The archive is ours until this is dropped.
fn hold_the_archive(archive: &Path) -> Result<Held, String> {
    hold(&archive.join(LOCK)).map_err(|error| match error.kind() {
        ErrorKind::WouldBlock => {
            named(archive, &"another program seals a day in it now: wait for it, then try again")
        }
        _ => error.to_string(),
    })
}

/// A new file, never over another one: a key least of all. `create` says who may read it.
fn write_new(
    path: &Path,
    create: impl FnOnce(&Path) -> io::Result<NewFile>,
    bytes: &[u8],
) -> Result<(), String> {
    let written = create(path).and_then(|mut file| {
        file.write_all(bytes)?;
        file.keep()
    });
    written.map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => {
            named(path, &"there is a file of this name already: take another name")
        }
        _ => error.to_string(),
    })
}

/// A program that is stopped leaves no half of a certificate under its true name.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let written = NewFile::in_place_of(path).and_then(|mut file| {
        file.write_all(bytes)?;
        file.replace()
    });
    written.map_err(|error| error.to_string())
}

fn named(path: &Path, error: &dyn std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}
