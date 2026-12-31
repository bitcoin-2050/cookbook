//! The points of a shop's customers. The oldest are used first, they end after a year, and a day closed by mistake is taken back.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_utxo_store::{
    BlockChanges, BlockTag, Coin, CoinCreation, CreationRule, EngineError, OutPoint, PageStore,
    PageStoreOptions, RecoveryReport, SpentCoins, TransactionChanges,
};

use crate::held_file;

/// The day when they are earned included.
pub const DAYS_BEFORE_THE_END: u32 = 365;
/// Before each name. In Bitcoin, a text that starts with the letter `j` can never be used, and the crate leaves it out.
const MARK: u8 = 0;
/// What the crate takes: a longer name would be left out without a word, and a day with more points would be refused once its file is written.
const LONGEST_NAME_BYTES: usize = 9_999;
const MOST_POINTS_OF_A_DAY: u64 = 2_100_000_000_000_000;
/// Of one line: 32 bits, and 64 for their sum, which never overflows.
const MOST_POINTS_OF_A_LINE: u64 = u32::MAX as u64;
/// A line of the shop that starts with this is for people: a date, a note.
const NOTE: &str = "# ";
/// Excel, and some editors under Windows, write it in front of a file, and nobody sees it.
const FILE_MARK: char = '\u{feff}';
/// In the folder of the shop: the points that each customer has, and what each day did.
const LOTS: &str = "lots";
const DAYS: &str = "days";
/// One program at a time has the folder: the next one waits that long for its turn.
const PATIENCE: Duration = Duration::from_secs(5);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(5);
const IN_USE: &str = "another program is counting the points: try again";
/// Without the file of any day, there is nothing to count again.
const NOTHING_TO_COUNT: &str =
    "Put back your last copy of the folder, or remove it if no day was ever closed in it";

pub struct Points {
    pub lots: PageStore,
    /// What each day did, in a file of its own: enough to take it back, and to count everything again.
    days_folder: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Balance {
    pub points: u64,
    pub first_end: u32,
}

impl Points {
    pub fn open(folder: &Path) -> Result<Self, Box<dyn Error>> {
        if !folder.join(LOTS).exists() && days_in(&folder.join(DAYS))?.is_empty() {
            return Err("no day was ever closed in this folder".into());
        }
        Self::open_to_the_last_day(folder)
    }

    /// To close a day. The first evening makes the folder.
    pub fn open_or_make(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let points = Self::open_to_the_last_day(folder)?;
        check_files(&points.days_folder, points.last_day())?;
        Ok(points)
    }

    fn open_to_the_last_day(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let days_folder = folder.join(DAYS);
        // Once a day was closed, points that are missing are an error, and never a new start.
        let is_new = days_in(&days_folder)?.is_empty();
        let opened = open_in_turn(|| {
            if is_new {
                make_lots(folder)
            } else {
                PageStore::open(&folder.join(LOTS), PageStoreOptions::default())
            }
        });
        let lots = opened.map_err(|error| match error {
            EngineError::DirectoryLocked { .. } => IN_USE.to_owned(),
            // A full disk, a right that is missing: the files are whole. A folder without points has lost them.
            error if !error.is_damage() && !matches!(error, EngineError::NoManifest { .. }) => {
                error.to_string()
            }
            damage => format!(
                "a file of the points is damaged or missing ({damage}). Nothing was changed. {}",
                if is_new {
                    NOTHING_TO_COUNT
                } else {
                    "Count the points again from the files of the days, with `count-again`"
                }
            ),
        })?;
        let mut points = Self { lots, days_folder };
        points.catch_up()?;
        Ok(points)
    }

    /// Makes the points again from the files of the days, when the disk has lost something. What is damaged stays beside.
    pub fn count_again(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let (lots, days_folder) = (folder.join(LOTS), folder.join(DAYS));
        let days = days_in(&days_folder)?;
        let no_day = || format!("no day has a file here. {NOTHING_TO_COUNT}");
        let last = days.last().ok_or_else(no_day)?;
        // Before anything moves: points that are right must not make place for a count that cannot end.
        check_files(&days_folder, last_day_known_by(&lots)?.max(*last))?;
        for day in &days {
            read_day_in(&days_folder, *day).map_err(|error| {
                format!("{error}. Nothing was changed. Put back your last copy of the folder")
            })?;
        }
        if lots.exists() {
            let damaged = (1..).map(|number| folder.join(format!("{LOTS}.damaged-{number}")));
            let aside = damaged.into_iter().find(|path| !path.exists()).ok_or("no name is left")?;
            held_file::rename(&lots, aside)
                .map_err(|error| format!("{}: {error}", lots.display()))?;
        }
        let mut points = Self { lots: make_lots(folder)?.0, days_folder };
        points.catch_up()?;
        Ok(points)
    }

    /// Plays the days that have a file and that the points do not know: a day is closed once its file is on the disk, and the power may go
    /// off just after it.
    fn catch_up(&mut self) -> Result<(), Box<dyn Error>> {
        while let Some(day) = self.read_day(self.last_day() + 1)? {
            self.apply(&day)?;
        }
        self.lots.flush()?;
        Ok(())
    }

    pub fn last_day(&self) -> u32 {
        self.lots.last_commit().tag.height
    }

    /// Plays the lines of a day: all of them, or none if one is wrong. Gives the number of the day.
    pub fn close(&mut self, lines: &str) -> Result<u32, Box<dyn Error>> {
        let lines = lines.trim_start_matches(FILE_MARK);
        let today = self.last_day() + 1;
        let mut day = Day { source: Sha256::digest(lines.as_bytes()), ..Day::default() };
        // The same file given twice would count twice. Nothing tells a file without a word from the one before: a date does, when nobody came.
        let is_empty = lines.trim().is_empty();
        let yesterday = self.read_day(today - 1)?.filter(|_| !is_empty);
        if yesterday.is_some_and(|yesterday| yesterday.source == day.source) {
            let day = today - 1;
            return Err(format!("day {day} was closed with these same lines. If it is right, add a line `# the date`").into());
        }
        let mut purses: BTreeMap<&str, Purse> = BTreeMap::new();
        for (number, line) in (1..).zip(lines.lines()).filter(|(_, line)| !is_for_nobody(line)) {
            self.play(line, today, &mut purses)
                .map_err(|error| format!("line {number}: {error}"))?;
        }
        for (customer, purse) in purses {
            purse.add_changes(customer, &mut day);
        }
        // On the disk before the points change: a day that is closed can always be taken back.
        write_for_good(&self.file_of(today), &day.to_text())?;
        self.apply(&day)?;
        self.lots.flush()?;
        Ok(today)
    }

    fn apply(&mut self, day: &Day) -> Result<(), Box<dyn Error>> {
        let today = BlockTag { height: self.last_day() + 1, block_hash: day.source };
        self.lots.apply_block_at(&day.changes(), today)?;
        Ok(())
    }

    fn play<'lines>(
        &self,
        line: &'lines str,
        today: u32,
        purses: &mut BTreeMap<&'lines str, Purse>,
    ) -> Result<(), Box<dyn Error>> {
        let (customer, sign, points) = read_line(line).ok_or("not like `ada +120`")?;
        let points = points
            .filter(|points| *points <= MOST_POINTS_OF_A_LINE)
            .ok_or_else(|| format!("more than {MOST_POINTS_OF_A_LINE} points on a line"))?;
        if customer.len() > LONGEST_NAME_BYTES {
            return Err("this name is too long".into());
        }
        if !purses.contains_key(customer) {
            purses.insert(customer, self.purse_of(customer, today)?);
        }
        let purse = purses.entry(customer).or_default();
        match sign {
            Sign::Earned => purse.add(points, today).map_err(|most| {
                format!("{customer} would earn more than {most} points in a day")
            })?,
            Sign::Used => {
                purse.take(points).map_err(|held| {
                    let points = if held == 1 { "point" } else { "points" };
                    format!("{customer} has {held} {points}")
                })?;
            }
        }
        Ok(())
    }

    /// Asks for the days that still count, and no other: this is how points end.
    fn purse_of(&self, customer: &str, today: u32) -> Result<Purse, Box<dyn Error>> {
        let days: Vec<u32> = (today.saturating_sub(DAYS_BEFORE_THE_END - 1)..today).collect();
        let keys: Vec<OutPoint> = days.iter().map(|day| key_of(customer, *day)).collect();
        let lots = days.into_iter().zip(self.lots.coins(&keys)?);
        let before: BTreeMap<u32, u64> =
            lots.filter_map(|(day, lot)| Some((day, lot?.amount_sats))).collect();
        Ok(Purse { now: before.clone(), before })
    }

    /// Gives the number of the day that is open again.
    pub fn take_back(&mut self) -> Result<u32, Box<dyn Error>> {
        let today = self.last_day();
        if today == 0 {
            return Err("no day is closed".into());
        }
        check_files(&self.days_folder, today)?;
        let file = self.file_of(today);
        let day = self.read_day(today)?.ok_or_else(|| format!("{}: missing", file.display()))?;
        let source = self.read_day(today - 1)?.map_or([0; 32], |yesterday| yesterday.source);
        let yesterday = BlockTag { height: today - 1, block_hash: source };
        let last = BlockTag { height: today, block_hash: day.source };
        self.lots.undo_block_at(&day.changes(), &day.spent(), last, yesterday)?;
        self.lots.flush()?;
        fs::remove_file(&file)
            .and_then(|()| sync_folder_of(&file))
            .map_err(|error| format!("{}: {error}", file.display()))?;
        Ok(today)
    }

    /// What each customer can use tomorrow.
    pub fn balances(&self) -> Result<BTreeMap<String, Balance>, Box<dyn Error>> {
        let mut balances: BTreeMap<String, Balance> = BTreeMap::new();
        let tomorrow = self.last_day() + 1;
        self.lots.for_each_coin_in_key_order(|_, lot| {
            let end = lot.height + DAYS_BEFORE_THE_END - 1;
            if end >= tomorrow {
                let customer = lot.script_pubkey.get(1..).unwrap_or_default();
                let customer = String::from_utf8_lossy(customer).into_owned();
                let balance =
                    balances.entry(customer).or_insert(Balance { points: 0, first_end: end });
                balance.points += lot.amount_sats;
                balance.first_end = balance.first_end.min(end);
            }
            Ok(())
        })?;
        Ok(balances)
    }

    /// Those who have the most, the first ones first. Two who have as many come in the order of their names, at each run the same.
    pub fn top(&self, count: usize) -> Result<Vec<(String, Balance)>, Box<dyn Error>> {
        let mut customers: Vec<(String, Balance)> = self.balances()?.into_iter().collect();
        customers.sort_by_key(|(_, balance)| Reverse(balance.points)); // equals stay in the order of the names
        customers.truncate(count);
        Ok(customers)
    }

    pub fn file_of(&self, day: u32) -> PathBuf {
        file_in(&self.days_folder, day)
    }

    fn read_day(&self, day: u32) -> Result<Option<Day>, String> {
        read_day_in(&self.days_folder, day)
    }
}

enum Sign {
    Earned,
    Used,
}

/// An empty line, or one for people: a date, a note.
fn is_for_nobody(line: &str) -> bool {
    line.trim().is_empty() || line.trim_start().starts_with(NOTE)
}

/// `ada lovelace +120`: the last word is the change, and the others are the name. The points are `None` when 64 bits do not hold them.
fn read_line(line: &str) -> Option<(&str, Sign, Option<u64>)> {
    let (customer, change) = line.trim().rsplit_once(char::is_whitespace)?;
    let (sign, points) = read_change(change)?;
    // `ada +5 -3` has two changes: nobody is called `ada +5`.
    let is_a_name = customer.split_whitespace().all(|word| read_change(word).is_none());
    is_a_name.then_some((customer.trim_end(), sign, points))
}

fn read_change(word: &str) -> Option<(Sign, Option<u64>)> {
    let (sign, points) = match word.strip_prefix('+') {
        Some(points) => (Sign::Earned, points),
        None => (Sign::Used, word.strip_prefix('-')?),
    };
    // `parse` takes one more sign, as in `++5`.
    let is_a_number = !points.is_empty() && points.bytes().all(|byte| byte.is_ascii_digit());
    is_a_number.then(|| (sign, points.parse().ok()))
}

/// The points of one customer while a day is closed, by the day when they were earned.
#[derive(Default)]
struct Purse {
    before: BTreeMap<u32, u64>,
    now: BTreeMap<u32, u64>,
}

impl Purse {
    /// When it is more than a day can have, gives how many that is.
    fn add(&mut self, points: u64, today: u32) -> Result<(), u64> {
        let earned = self.now.entry(today).or_default();
        *earned += points;
        if *earned > MOST_POINTS_OF_A_DAY { Err(MOST_POINTS_OF_A_DAY) } else { Ok(()) }
    }

    /// The oldest first. When there are not enough, gives how many there are.
    fn take(&mut self, points: u64) -> Result<(), u64> {
        let held: u64 = self.now.values().sum();
        if held < points {
            return Err(held);
        }
        let mut wanted = points;
        for lot in self.now.values_mut() {
            let taken = wanted.min(*lot);
            *lot -= taken;
            wanted -= taken;
        }
        Ok(())
    }

    fn add_changes(self, customer: &str, day: &mut Day) {
        let lot = |day, points| Lot { customer: customer.to_owned(), day, points };
        for (earned_on, points) in self.now {
            let before = self.before.get(&earned_on).copied().unwrap_or(0);
            if before == points {
                continue;
            }
            if before > 0 {
                day.before.push(lot(earned_on, before));
            }
            if points > 0 {
                day.after.push(lot(earned_on, points));
            }
        }
    }
}

/// The points that one customer earned on one day, and still has.
struct Lot {
    customer: String,
    day: u32,
    points: u64,
}

/// What a day does: the lots that were there and changed, and what they became.
#[derive(Default)]
struct Day {
    /// The SHA-256 of the lines of the shop.
    source: [u8; 32],
    before: Vec<Lot>,
    after: Vec<Lot>,
}

impl Day {
    fn changes(&self) -> BlockChanges {
        let created = self.after.iter().map(|lot| {
            let (outpoint, coin) = lot.as_coin();
            CoinCreation { outpoint, coin, rule: CreationRule::MustBeNew }
        });
        let spent = self.before.iter().map(|lot| key_of(&lot.customer, lot.day));
        let changes = TransactionChanges { spent: spent.collect(), created: created.collect() };
        BlockChanges { transactions: vec![changes] }
    }

    /// The store asks for them when a day is taken back: it does not keep them itself.
    fn spent(&self) -> SpentCoins {
        SpentCoins { spent: self.before.iter().map(Lot::as_coin).collect(), replaced: Vec::new() }
    }

    /// The hash of what follows, that of the lines of the shop, then one line a lot: `before 12 120 ada`.
    fn to_text(&self) -> String {
        let line =
            |side: &str, lot: &Lot| format!("{side} {} {} {}\n", lot.day, lot.points, lot.customer);
        let before = self.before.iter().map(|lot| line("before", lot));
        let lots: String = before.chain(self.after.iter().map(|lot| line("after", lot))).collect();
        let text = format!("{}\n{lots}", hex::encode(&self.source));
        format!("{}\n{text}", hex::encode(&Sha256::digest(text.as_bytes())))
    }

    fn from_text(text: &str) -> Option<Self> {
        let (hash, text) = text.split_once('\n')?;
        if hash != hex::encode(&Sha256::digest(text.as_bytes())) {
            return None;
        }
        let (source, lots) = text.split_once('\n')?;
        let mut read =
            Self { source: hex::decode(source).ok()?.try_into().ok()?, ..Self::default() };
        for line in lots.lines() {
            let mut words = line.splitn(4, ' ');
            let side = match words.next()? {
                "before" => &mut read.before,
                "after" => &mut read.after,
                _ => return None,
            };
            let (day, points) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
            side.push(Lot { customer: words.next()?.to_owned(), day, points });
        }
        Some(read)
    }
}

impl Lot {
    fn as_coin(&self) -> (OutPoint, Coin) {
        let coin = Coin {
            height: self.day,
            is_coinbase: false,
            amount_sats: self.points,
            script_pubkey: [&[MARK], self.customer.as_bytes()].concat().into(),
        };
        (key_of(&self.customer, self.day), coin)
    }
}

fn key_of(customer: &str, day: u32) -> OutPoint {
    OutPoint { txid: Sha256::digest(customer.as_bytes()), output_index: day }
}

fn read_day_in(days_folder: &Path, day: u32) -> Result<Option<Day>, String> {
    let file = file_in(days_folder, day);
    match fs::read_to_string(&file) {
        Ok(text) => {
            Day::from_text(&text).map(Some).ok_or_else(|| format!("{}: damaged", file.display()))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

fn file_in(days_folder: &Path, day: u32) -> PathBuf {
    days_folder.join(format!("{day}.txt"))
}

/// Without the file of a day, nobody could take that day back, nor count the points again.
fn check_files(days_folder: &Path, last_day: u32) -> Result<(), String> {
    let days = days_in(days_folder)?;
    let last = days.last().copied().unwrap_or(0).max(last_day);
    let missing = (1..=last).find(|day| !days.contains(day));
    missing.map_or(Ok(()), |day| {
        let file = file_in(days_folder, day);
        Err(format!(
            "{}: missing. Nothing was changed. Put back your last copy of the folder, or start a new one with what `show` says",
            file.display()
        ))
    })
}

/// The days that have a file.
fn days_in(days_folder: &Path) -> Result<BTreeSet<u32>, String> {
    let in_folder = |error: io::Error| format!("{}: {error}", days_folder.display());
    let mut days = BTreeSet::new();
    match fs::read_dir(days_folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        entries => {
            for entry in entries.map_err(in_folder)? {
                let name = entry.map_err(in_folder)?.file_name();
                let day =
                    name.to_str().and_then(|name| name.strip_suffix(".txt")?.parse::<u32>().ok());
                days.extend(day);
            }
        }
    }
    Ok(days)
}

fn make_lots(folder: &Path) -> Result<(PageStore, RecoveryReport), EngineError> {
    let start = BlockTag { height: 0, block_hash: [0; 32] };
    PageStore::open_or_create(&folder.join(LOTS), start, PageStoreOptions::default())
}

/// Opens the points as soon as the program that has them lets them go: somebody looks at them while the day is closed.
fn open_in_turn(
    open: impl Fn() -> Result<(PageStore, RecoveryReport), EngineError>,
) -> Result<PageStore, EngineError> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match open() {
            Err(EngineError::DirectoryLocked { .. }) if Instant::now() < deadline => {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            opened => return opened.map(|(store, _)| store),
        }
    }
}

/// The last day that was counted, or 0 when the points cannot be read any more.
fn last_day_known_by(lots: &Path) -> Result<u32, String> {
    match PageStore::open(lots, PageStoreOptions::default()) {
        Ok((lots, _)) => Ok(lots.last_commit().tag.height),
        Err(EngineError::DirectoryLocked { .. }) => Err(IN_USE.to_owned()),
        Err(_damaged) => Ok(0),
    }
}

/// Under another name, then under its own: a power cut leaves no half of a file.
fn write_for_good(path: &Path, text: &str) -> Result<(), String> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let unfinished = path.with_extension("unfinished");
    fs::remove_file(&unfinished).ok(); // what a cut left, or a link that somebody put there: it is never followed
    fs::create_dir_all(folder)
        .and_then(|()| sync_folder_of(folder))
        .and_then(|()| File::create_new(&unfinished))
        .and_then(|mut file| file.write_all(text.as_bytes()).and_then(|()| file.sync_all()))
        .and_then(|()| held_file::rename(&unfinished, path))
        .and_then(|()| sync_folder_of(path))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The name of a file or of a folder is in the folder around it: without this, a cut of power right after may take it back. Windows does it
/// by itself.
fn sync_folder_of(path: &Path) -> io::Result<()> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    if cfg!(unix) { File::open(folder.unwrap_or(Path::new(".")))?.sync_all() } else { Ok(()) }
}
