//! A folder of things that exist once: a card, a ticket, a seat. They are put in and taken out by steps, each done whole or not at
//! all, and a power cut takes nothing back.
//!
//! The crate behind it was made for the coins of Bitcoin, and keeps their words. This file is the door between them and yours.

#![allow(dead_code, reason = "each recipe takes what it needs")]

use std::fmt::{self, Display};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::Sha256;
use bitcoin2050_utxo_store::{
    ApplyError, BlockChanges, BlockTag, Coin, CoinCreation, CoinWalkSnapshot, CreationRule,
    DamagedJournal, EngineError, OutPoint, PageStore, PageStoreOptions, RecoveryReport,
    TransactionChanges, YoungZonePolicy,
};

/// One program at a time has the folder: the next one waits that long for its turn.
const PATIENCE: Duration = Duration::from_secs(5);
/// About 500 bytes each. Past that, they go to the disk.
const MOST_THINGS_IN_MEMORY: usize = 200_000;
/// Before each text. In Bitcoin, one that starts with the letter `j` can never be used, and the crate leaves it out.
const MARK: u8 = 0;
/// What the crate takes, less the mark.
const LONGEST_TEXT_BYTES: usize = 9_999;
/// The crate has room for the hash of a block in each step. Here it is the name of what the folder keeps.
const NAME_BYTES: usize = 32;

/// What tells a thing from all others: 32 bytes and a number.
pub type Key = OutPoint;

/// The key of a name, whatever its length. The folder holds this, and not the name.
pub fn key_of(name: &[u8]) -> Key {
    Key { txid: Sha256::digest(name), output_index: 0 }
}

/// What you write on a thing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Thing {
    /// Cents, a time, a count: up to 2,100,000,000,000,000.
    pub number: u64,
    /// Up to 9,999 bytes.
    pub text: Vec<u8>,
}

pub struct Things {
    store: PageStore,
    folder: PathBuf,
    kept: &'static str,
    /// The small file that says which step is the last one was lost, and is written again: nobody can see whether steps after
    /// [`Self::last_step`] were cut off. It was said on the error output.
    pub is_end_unsure: bool,
}

/// Why a folder was not opened.
#[derive(Debug, PartialEq, Eq)]
pub enum NotOpened {
    InUse,
    NothingHere,
    /// Steps that were on the disk for good cannot be read: no power cut does that, but a disk that fails, or a copy where a file
    /// is missing. Nothing was changed.
    Damaged {
        last_step: u64,
        lost_steps: u64,
    },
    /// Another file is damaged or missing, and the steps before cannot be read either: only a copy of the folder helps. With the words of
    /// the crate, which name the file. Nothing was changed.
    NoWayBack(String),
    /// Files of somebody else are there, and this is no folder of things.
    OtherFiles,
    /// The folder of another program: the cents of a card would be read as the end of an invitation. `found` is empty when it does not say
    /// what it keeps.
    OtherThings {
        found: String,
        wanted: &'static str,
    },
    /// The system refused: no right to read, no room left. The folder may be whole.
    Failed(String),
}

/// Why a step was not done. The folder is as it was, but after `Failed`: open it again then, as [`KeptOpen`] does.
#[derive(Debug, PartialEq, Eq)]
pub enum NotDone {
    NotThere(Key),
    AlreadyThere(Key),
    TooLarge(Key),
    Failed(String),
}

impl Things {
    /// `kept` says what the folder keeps, "gift cards" for example, in 32 bytes at most. It is written there the first time, and the folder
    /// of another program is refused.
    pub fn open(folder: &Path, kept: &'static str) -> Result<Self, NotOpened> {
        Self::open_in_turn(folder, kept, || PageStore::open(folder, options()))
    }

    /// Makes the folder the first time.
    pub fn open_or_make(folder: &Path, kept: &'static str) -> Result<Self, NotOpened> {
        let nothing_yet = BlockTag { height: 0, block_hash: name_in_32_bytes(kept) };
        Self::open_in_turn(folder, kept, || {
            match PageStore::open_or_create(folder, nothing_yet, options()) {
                Err(EngineError::DirectoryNotEmpty { path }) => {
                    match PageStore::open(folder, options()) {
                        Err(EngineError::NoManifest { .. }) => {
                            Err(EngineError::DirectoryNotEmpty { path })
                        }
                        // Another program made it at the same instant, or it lost a file.
                        opened => opened,
                    }
                }
                opened => opened,
            }
        })
    }

    /// Opens a damaged folder as it was at its last step that can be read. The steps after it are gone: do them again.
    pub fn open_before_the_damage(folder: &Path, kept: &'static str) -> Result<Self, NotOpened> {
        let options = || PageStoreOptions { damaged_journal: DamagedJournal::GoBack, ..options() };
        match Self::open(folder, kept) {
            // Only now is it sure that these steps are ours: they go away for good.
            Err(NotOpened::Damaged { .. }) => {
                Self::open_in_turn(folder, kept, || PageStore::open(folder, options()))
            }
            opened => opened,
        }
    }

    fn open_in_turn(
        folder: &Path,
        kept: &'static str,
        open: impl Fn() -> Result<(PageStore, RecoveryReport), EngineError>,
    ) -> Result<Self, NotOpened> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            match open() {
                Ok((store, report)) => {
                    refuse_other_things(&store.last_commit().tag, kept)?;
                    let is_end_unsure = report.is_synced_mark_lost;
                    let things = Self { store, folder: folder.to_path_buf(), kept, is_end_unsure };
                    if things.is_end_unsure {
                        writeln!(
                            io::stderr(),
                            "{}: the file SYNCED, that says which step is the last one, was missing or damaged. The last one here is step \
                             {}: if you know of a later one, put your last copy back",
                            folder.display(),
                            things.last_step()
                        )
                        .ok(); // nobody may be there to read it
                    }
                    return Ok(things);
                }
                Err(EngineError::DirectoryLocked { .. }) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => {
                    if let EngineError::JournalDamaged { last_readable, .. } = &error {
                        refuse_other_things(&last_readable.tag, kept)?;
                    }
                    return Err(error.into());
                }
            }
        }
    }

    /// Takes some things out and puts others in, all of it or nothing. When it comes back, the step is on the disk for good. Gives its
    /// number.
    pub fn change(&mut self, taken: &[Key], put: Vec<(Key, Thing)>) -> Result<u64, NotDone> {
        let step = self.change_without_waiting(taken, put)?;
        self.wait_for_the_disk()?;
        Ok(step)
    }

    /// The same, but a power cut may still take it back: tell nobody that it is done before [`Self::wait_for_the_disk`].
    pub fn change_without_waiting(
        &mut self,
        taken: &[Key],
        put: Vec<(Key, Thing)>,
    ) -> Result<u64, NotDone> {
        let step = self.last_step() + 1;
        let height = u32::try_from(step).unwrap_or(u32::MAX);
        let created: Result<_, _> =
            put.into_iter().map(|(key, thing)| creation_of(key, &thing, height)).collect();
        let changes = TransactionChanges { spent: taken.to_vec(), created: created? };
        let changes = BlockChanges { transactions: vec![changes] };
        let tag = BlockTag { height, block_hash: name_in_32_bytes(self.kept) };
        self.store.apply_block_at(&changes, tag)?;
        if self.store.layer_counts().young_coins >= MOST_THINGS_IN_MEMORY {
            self.store.flush_young_zone()?;
        }
        Ok(step)
    }

    pub fn wait_for_the_disk(&mut self) -> Result<(), NotDone> {
        Ok(self.store.flush()?)
    }

    pub fn get(&self, key: &Key) -> Result<Option<Thing>, NotDone> {
        Ok(self.store.coin(key)?.map(|coin| thing_of(&coin)))
    }

    /// Many at once, in the order of the keys given: faster than one after the other.
    pub fn get_all(&self, keys: &[Key]) -> Result<Vec<Option<Thing>>, NotDone> {
        let coins = self.store.coins_read_together(keys)?;
        Ok(coins.iter().map(|coin| coin.as_ref().map(thing_of)).collect())
    }

    pub fn count(&self) -> usize {
        self.store.coin_count()
    }

    pub fn last_step(&self) -> u64 {
        self.store.last_commit().sequence
    }

    /// All the things as they are now. Go through them on another thread if you like: the steps after it do not show.
    pub fn now(&self) -> Result<Moment, NotDone> {
        Ok(Moment(self.store.coin_walk_snapshot()?))
    }
}

/// For a server, that keeps its folder open for months. Once the disk has failed, be it full for an instant only, [`Things`] does nothing
/// more, so that nothing is written over what may be half there. Here the folder is opened again for the next one who asks. The error output
/// has a line when the disk fails, and one when it works again.
pub struct KeptOpen {
    folder: PathBuf,
    kept: &'static str,
    /// Nothing after a failure, until the folder is open again.
    things: Option<Things>,
    is_failing: bool,
}

impl KeptOpen {
    pub fn new(things: Things) -> Self {
        let (folder, kept) = (things.folder.clone(), things.kept);
        Self { folder, kept, things: Some(things), is_failing: false }
    }

    /// Does one piece of work, whole: everything that one wait for the disk covers. After `Failed`, none of its steps is sure: tell nobody
    /// that they are done.
    pub fn with<Done>(
        &mut self,
        work: impl FnOnce(&mut Things) -> Result<Done, NotDone>,
    ) -> Result<Done, NotDone> {
        let outcome = self.opened().and_then(|mut things| {
            let outcome = work(&mut things);
            if !matches!(outcome, Err(NotDone::Failed(_))) {
                self.things = Some(things);
            }
            outcome
        });
        self.say_what_changed(&outcome);
        outcome
    }

    /// Never made again when it is not there: with the disk gone, an empty folder would have forgotten everything.
    fn opened(&mut self) -> Result<Things, NotDone> {
        let still_open = self.things.take().map(Ok);
        let opened = still_open.unwrap_or_else(|| Things::open(&self.folder, self.kept));
        opened.map_err(|error| NotDone::Failed(error.to_string()))
    }

    /// Once each, whatever the number of those who ask meanwhile.
    fn say_what_changed<Done>(&mut self, outcome: &Result<Done, NotDone>) {
        let folder = self.folder.display();
        let news = match outcome {
            Err(NotDone::Failed(reason)) if !self.is_failing => {
                format!("{folder}: {reason}. It is opened again for each one who asks\n")
            }
            Ok(_) if self.is_failing => format!("{folder}: it works again\n"),
            _ => return,
        };
        self.is_failing = outcome.is_err();
        // Where nobody reads the error output any more, the server goes on.
        io::stderr().write_all(news.as_bytes()).ok();
    }
}

/// What the folder held at one moment.
pub struct Moment(CoinWalkSnapshot);

impl Moment {
    pub fn each(&self, mut see: impl FnMut(&Key, Thing)) -> Result<(), NotDone> {
        self.0.for_each_coin_in_key_order(|key, coin| {
            see(key, thing_of(coin));
            Ok(())
        })?;
        Ok(())
    }
}

fn options() -> PageStoreOptions {
    PageStoreOptions { young_zone_policy: YoungZonePolicy::SortedRuns, ..Default::default() }
}

fn creation_of(key: Key, thing: &Thing, height: u32) -> Result<CoinCreation, NotDone> {
    // The crate would leave it out without a word.
    if thing.text.len() > LONGEST_TEXT_BYTES {
        return Err(NotDone::TooLarge(key));
    }
    let script_pubkey = [&[MARK], thing.text.as_slice()].concat().into();
    let coin = Coin { height, is_coinbase: false, amount_sats: thing.number, script_pubkey };
    Ok(CoinCreation { outpoint: key, coin, rule: CreationRule::MustBeNew })
}

fn thing_of(coin: &Coin) -> Thing {
    let text = coin.script_pubkey.get(1..).unwrap_or_default().to_vec();
    Thing { number: coin.amount_sats, text }
}

/// The first bytes of the name, then zeros.
pub fn name_in_32_bytes(kept: &str) -> [u8; NAME_BYTES] {
    let mut name = [0; NAME_BYTES];
    for (place, byte) in name.iter_mut().zip(kept.bytes()) {
        *place = byte;
    }
    name
}

fn refuse_other_things(tag: &BlockTag, kept: &'static str) -> Result<(), NotOpened> {
    if tag.block_hash == name_in_32_bytes(kept) {
        return Ok(());
    }
    let name: Vec<u8> = tag.block_hash.into_iter().take_while(|byte| *byte != 0).collect();
    let found = String::from_utf8(name).unwrap_or_default();
    Err(NotOpened::OtherThings { found, wanted: kept })
}

impl From<EngineError> for NotOpened {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::DirectoryLocked { .. } => Self::InUse,
            EngineError::NoManifest { .. } => Self::NothingHere,
            EngineError::DirectoryNotEmpty { .. } => Self::OtherFiles,
            EngineError::JournalDamaged { last_readable, synced_sequence, .. } => Self::Damaged {
                last_step: last_readable.sequence,
                lost_steps: synced_sequence.saturating_sub(last_readable.sequence),
            },
            // A full disk, a right that is missing: the files are whole.
            error if !error.is_damage() => Self::Failed(error.to_string()),
            // `ManifestMissing`, `NoWayBack`, a segment that is cut: it names the file.
            damage => Self::NoWayBack(damage.to_string()),
        }
    }
}

impl From<ApplyError> for NotDone {
    fn from(error: ApplyError) -> Self {
        match error {
            ApplyError::MissingCoin { outpoint, .. } => Self::NotThere(outpoint),
            ApplyError::DuplicateCoin { outpoint, .. } => Self::AlreadyThere(outpoint),
            ApplyError::AmountAboveMaxMoney { outpoint, .. } => Self::TooLarge(outpoint),
            other => Self::Failed(other.to_string()),
        }
    }
}

impl From<EngineError> for NotDone {
    fn from(error: EngineError) -> Self {
        Self::Failed(error.to_string())
    }
}

impl Display for NotOpened {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InUse => formatter.write_str("another program is using this folder"),
            Self::NothingHere => {
                formatter.write_str("nothing is kept here: is this the right folder?")
            }
            Self::Damaged { last_step, lost_steps } => {
                let steps = if *lost_steps == 1 { "step" } else { "steps" };
                write!(
                    formatter,
                    "a file of this folder is damaged or missing: {lost_steps} {steps} after step {last_step} cannot be read"
                )
            }
            Self::NoWayBack(reason) => write!(
                formatter,
                "a file of this folder is damaged or missing, and nothing can be read any more. Nothing was changed. Put your last copy \
                 back ({reason})"
            ),
            Self::OtherFiles => formatter
                .write_str("there are other files in this folder: give a new one, or an empty one"),
            Self::OtherThings { found, wanted } => {
                let found = if found.is_empty() { "something else" } else { found };
                write!(
                    formatter,
                    "this folder keeps {found}, and not {wanted}. Nothing was changed: give the right one"
                )
            }
            Self::Failed(reason) => formatter.write_str(reason),
        }
    }
}

impl Display for NotDone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotThere(key) => write!(formatter, "{key} is not there"),
            Self::AlreadyThere(key) => write!(formatter, "{key} is there already"),
            Self::TooLarge(key) => write!(formatter, "what {key} would hold is too large"),
            Self::Failed(reason) => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for NotOpened {}
impl std::error::Error for NotDone {}
