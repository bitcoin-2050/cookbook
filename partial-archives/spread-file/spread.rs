//! A file in pieces, sealed, each of them in two folders out of several, or in more. Any one of the folders may be lost, damaged, or read by a stranger.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
#[cfg(not(unix))]
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::mem;
use std::num::{NonZeroU16, NonZeroU32};
use std::path::{Path, PathBuf};
use std::slice;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use bitcoin2050_partial_archives::{ArchiveClasses, MAX_CLASS_COUNT, UnitSize};
use bitcoin2050_primitives::{Sha256, hex};

use crate::key_files::{forget_key, new_key, read_key};
use crate::sealed::{
    ADDED_BYTES, Archive, Direction, Nowhere, PairingKey, Saved, Sealer, number_of,
};
use crate::whole_file::{
    create_beside, hold, lock_in_time, open_ours, remove_unfinished, sync_folder_of, take_name,
    with_ending,
};

use crate::held_file;

/// How many folders have each piece, unless somebody asks for more: any one of them may be lost.
pub const USUAL_COPIES: usize = 2;

/// The pieces are dealt out one at a time.
const ONE_PIECE: UnitSize = UnitSize::of_blocks(NonZeroU32::MIN);
const PIECE_BYTES: usize = 64 * 1024;
/// Says, in the seal, whether another piece follows: nobody makes the file shorter without being seen.
const MARK_BYTES: usize = 1;
const LAST_PIECE: u8 = 1;
const SEALED_PIECE_BYTES: u64 = (MARK_BYTES + PIECE_BYTES + ADDED_BYTES) as u64;
/// How many pieces a key seals before the next one: 64 MB.
const PIECES_PER_KEY: u32 = 1024;
/// The pieces go to the disks by so many, a megabyte: their fingerprints are made together, in less time on some processors.
const PIECES_OF_A_BATCH: usize = 16;
/// How many batches wait for the disks at most: the memory does not follow the size of the file.
const BATCHES_IN_FLIGHT: usize = 4;
const LIST: &str = "list";
/// The name of the list until every folder is whole and the key is at a safe place.
const UNFINISHED_LIST: &str = "list.unfinished";
const PART: &str = "part-";
/// Behind the pieces that the lists know, so many places in a row where none opens are what somebody added: 64 MB. A file of four thousand gigabytes
/// that holds nothing takes no room on their disk, and we would read all of it.
const MOST_PLACES_OF_NOTHING: u32 = 1024;

/// Cuts a file in new folders, one on each disk or at each place, under a key that it makes for this file alone. With two copies of each piece, any one
/// folder may be lost; with three, any two.
///
/// It gives the number of pieces once the key was read again on its disk, and has opened every piece of every folder. When the computer goes off, at
/// whatever moment, the same call starts again, or ends what lacked its end alone.
pub fn cut(
    file: &Path,
    key_file: &Path,
    folders: &[&str],
    copies: usize,
) -> Result<usize, Box<dyn Error>> {
    // Two programs at once would each take the key of the other for what a crash left.
    let _held = hold(key_file)?;
    let in_key_file = |error: io::Error| named(key_file, &error);
    let unfinished = with_ending(key_file, ".unfinished");
    if key_file.exists() {
        let count = finish_stopped(file, &read_key(key_file)?, folders, copies)?;
        let refusal = "there is a key already, and it is never written over";
        let count = count.ok_or_else(|| format!("{}: {refusal}", key_file.display()))?;
        if unfinished.exists() {
            fs::remove_file(&unfinished).map_err(in_key_file)?; // the same key under its first name: its bytes must stay
        }
        return Ok(count);
    }

    forget_what_a_crash_left(&unfinished)?;
    let key = new_key(&unfinished)?;
    let pieces = write_pieces(file, &key, folders, copies).inspect_err(|_| {
        forget_key(&unfinished).ok(); // the folders are gone too
    })?;
    // The key has its name before the folders are finished: there is never a finished folder whose key is lost.
    take_name(&unfinished, key_file).map_err(in_key_file)?;
    let proved = read_key(key_file).and_then(|key| pieces.read_again_with(&key));
    let proved = proved.inspect_err(|_| {
        forget_key(key_file).ok(); // the folders are gone, here too
    })?;
    Ok(proved.finish()?)
}

/// The key of a cut that did not end opens nothing.
fn forget_what_a_crash_left(unfinished: &Path) -> Result<(), Box<dyn Error>> {
    if unfinished.is_symlink() {
        // To forget a key is to write over it: this would be over the file of somebody.
        let words = "this is a link, and no key of ours: remove it";
        return Err(format!("{}: {words}", unfinished.display()).into());
    }
    if unfinished.exists() { forget_key(unfinished) } else { Ok(()) }
}

/// Each folder keeps its own part, and that of the next one, or of the next ones.
pub(crate) fn write_pieces(
    file: &Path,
    key: &PairingKey,
    folders: &[&str],
    copies: usize,
) -> Result<Pieces, Box<dyn Error>> {
    if folders.len() < USUAL_COPIES {
        return Err("give two folders at least: each piece goes in two of them".into());
    }
    if copies < USUAL_COPIES {
        return Err(
            "two copies of each piece at least: with one, a dead disk takes the file".into()
        );
    }
    if copies > folders.len() {
        let there = folders.len();
        return Err(format!("{copies} copies need {copies} folders, and there are {there}").into());
    }
    refuse_one_place_for_two(folders)?;
    let marked_pieces = MarkedPieces::of(file).map_err(|error| named(file, &error))?;
    let mut shares = Vec::new();
    let count = u16::try_from(folders.len()).ok().and_then(NonZeroU16::new);
    let count = count.ok_or("these folders are too many")?;
    for (place, folder) in (0..).zip(folders) {
        let keeps = ArchiveClasses::new(count, parts_of(place, count, copies))?;
        // When it goes before the end, it takes its folder away.
        shares.push(NewShare::create(Path::new(folder), keeps)?);
    }

    let sealer = Sealer::new(first_key(key)?, Nowhere);
    let (to_the_disks, sealed) = sync_channel(BATCHES_IN_FLIGHT);
    // The disks take some pieces while the next ones are sealed.
    let (all_sealed, written) = thread::scope(|scope| {
        let writer = scope.spawn(|| write_batches(sealed, &mut shares));
        let all_sealed = seal_batches(file, marked_pieces, sealer, &to_the_disks);
        drop(to_the_disks); // nothing more comes: the writer ends
        (all_sealed, writer.join())
    });
    all_sealed?;
    let fingerprints = written.map_err(|_| "the pieces could not be written")??;
    for share in &mut shares {
        share.write_list(&fingerprints)?;
    }
    Ok(Pieces { shares, count: fingerprints.len() })
}

/// Sealed pieces that follow one another.
struct Batch {
    first_number: u32,
    pieces: Vec<Vec<u8>>,
}

fn seal_batches(
    file: &Path,
    marked_pieces: MarkedPieces,
    mut sealer: Sealer<Nowhere>,
    to_the_disks: &SyncSender<Batch>,
) -> Result<(), String> {
    let mut batch = Batch { first_number: sealer.next_number(), pieces: Vec::new() };
    for marked in marked_pieces {
        let marked = marked.map_err(|error| named(file, &error))?;
        batch.pieces.push(sealer.seal(&marked).map_err(|error| error.to_string())?);
        if batch.pieces.len() == PIECES_OF_A_BATCH {
            let next = Batch { first_number: sealer.next_number(), pieces: Vec::new() };
            if to_the_disks.send(mem::replace(&mut batch, next)).is_err() {
                return Ok(()); // a disk has refused a piece, and `write_batches` says why
            }
        }
    }
    to_the_disks.send(batch).ok(); // the same
    Ok(())
}

/// Gives the fingerprint of every piece.
fn write_batches(sealed: Receiver<Batch>, shares: &mut [NewShare]) -> Result<Vec<String>, String> {
    let mut fingerprints = Vec::new();
    for Batch { first_number, pieces } in sealed {
        let digests = Sha256::digest_many(&pieces);
        fingerprints.extend(digests.iter().map(|digest| hex::encode(digest)));
        for (number, piece) in (first_number..).zip(&pieces) {
            shares.iter_mut().try_for_each(|share| share.keep(number, piece))?;
        }
    }
    Ok(fingerprints)
}

/// What the folder of this place keeps, out of so many.
fn parts_of(place: u16, count: NonZeroU16, copies: usize) -> BTreeSet<u16> {
    (0..count.get()).cycle().skip(usize::from(place)).take(copies).collect()
}

/// The pieces of a file, one after the other, each behind the mark that says whether another one follows.
struct MarkedPieces {
    source: File,
    next: Vec<u8>,
    is_over: bool,
}

impl MarkedPieces {
    fn of(file: &Path) -> io::Result<Self> {
        let mut source = File::open(file)?;
        Ok(Self { next: read_piece(&mut source)?, source, is_over: false })
    }
}

impl Iterator for MarkedPieces {
    type Item = io::Result<Vec<u8>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.is_over {
            return None;
        }
        Some(read_piece(&mut self.source).map(|after| {
            self.is_over = after.is_empty();
            let piece = mem::replace(&mut self.next, after);
            [&[u8::from(self.is_over)], piece.as_slice()].concat()
        }))
    }
}

/// A folder that is given twice, or that is inside another one, is lost with it.
fn refuse_one_place_for_two(folders: &[&str]) -> Result<(), String> {
    let mut places: Vec<PathBuf> = Vec::new();
    for folder in folders {
        let place =
            place_of(Path::new(folder)).map_err(|error| named(Path::new(folder), &error))?;
        if places.iter().any(|other| place.starts_with(other) || other.starts_with(&place)) {
            return Err(format!("{folder}: this is the place of another one of these folders"));
        }
        places.push(place);
    }
    Ok(())
}

/// Where a folder is, or will be once it is made, whatever the way there.
fn place_of(folder: &Path) -> io::Result<PathBuf> {
    let folder = std::path::absolute(folder)?;
    match (folder.canonicalize(), folder.parent(), folder.file_name()) {
        (Err(_), Some(parent), Some(name)) => Ok(parent.canonicalize()?.join(name)),
        (place, _, _) => place,
    }
}

/// Every piece of a file, on the disks for good. The folders go away if nobody finishes them.
pub(crate) struct Pieces {
    shares: Vec<NewShare>,
    count: usize,
}

impl Pieces {
    /// Reads every folder again. What was written is worth nothing if this key does not open it, or if a disk gives back something else.
    pub(crate) fn read_again_with(self, key: &PairingKey) -> Result<Proved, Box<dyn Error>> {
        let again = |share: &NewShare| Share {
            name: share.folder.display().to_string(),
            parts: open_parts(&share.folder, &share.keeps),
            folder: share.folder.clone(),
            keeps: share.keeps.clone(),
            fingerprints: None,
        };
        let shares: Vec<Share> = self.shares.iter().map(again).collect();
        let opened = open_up_to(self.count, key, &shares)?;
        match opened.faults.first() {
            Some(fault) => Err(format!("{fault}: this disk does not keep what is written").into()),
            None if opened.copies.len() == self.count => Ok(Proved(self)),
            None => Err("the end of the file did not come back from the disks".into()),
        }
    }
}

/// Pieces that their key has opened, in every folder. Nothing else can be finished.
pub(crate) struct Proved(Pieces);

impl Proved {
    /// Gives the number of pieces.
    fn finish(self) -> Result<usize, String> {
        let Self(Pieces { mut shares, count }) = self;
        shares.iter_mut().try_for_each(|share| {
            share.is_finished = true;
            name_the_list(&share.folder)
        })?;
        Ok(count)
    }
}

/// For a cut that was stopped when its key had its name already: every piece is there, and only names may be missing. Gives the number of pieces, or
/// nothing when these folders do not hold this file, as it is today, under this key.
fn finish_stopped(
    file: &Path,
    key: &PairingKey,
    folders: &[&str],
    copies: usize,
) -> Result<Option<usize>, Box<dyn Error>> {
    let mut shares = Vec::new();
    for folder in folders {
        // Windows lets nobody read a list that another program has locked: it would pass for a damaged one.
        if let Ok(list) = File::open(Path::new(folder).join(UNFINISHED_LIST)) {
            refuse_if_locked(&list, Path::new(folder))?;
        }
        match Share::open(folder) {
            Ok(share) if share.fingerprints.is_some() => shares.push(share),
            _ => return Ok(None),
        }
    }
    let unnamed: Vec<&Share> = shares.iter().filter(|share| !share.is_finished()).collect();
    // Held until they have their names: a cut under another key would take them for what a crash left.
    let _held =
        unnamed.iter().map(|share| hold_unfinished(share)).collect::<Result<Vec<_>, _>>()?;
    let Ok(opened) = open_every_copy(key, &shares) else { return Ok(None) };
    let is_whole = opened.faults.is_empty() && opened.copies.iter().all(|count| *count >= copies);
    if !is_whole || !is_the_file(file, key, &shares)? {
        return Ok(None);
    }
    unnamed.iter().try_for_each(|share| name_the_list(&share.folder))?;
    Ok(Some(opened.copies.len()))
}

fn hold_unfinished(share: &Share) -> Result<File, String> {
    open_for_us_alone(&share.folder.join(UNFINISHED_LIST), Path::new(&share.name))
}

/// Whether these folders give this file, as it is now.
fn is_the_file(file: &Path, key: &PairingKey, shares: &[Share]) -> Result<bool, Box<dyn Error>> {
    let in_file = |error: io::Error| named(file, &error);
    let mut marked_pieces = MarkedPieces::of(file).map_err(in_file)?;
    let mut is_same = true;
    for_each_piece(key, shares, |piece| {
        let marked = marked_pieces.next().transpose().map_err(in_file)?;
        is_same &= marked.is_some_and(|marked| marked == piece.marked);
        Ok(())
    })?;
    Ok(is_same && marked_pieces.next().is_none())
}

fn name_the_list(folder: &Path) -> Result<(), String> {
    held_file::rename(folder.join(UNFINISHED_LIST), folder.join(LIST))
        .and_then(|()| sync_folder_of(&folder.join(LIST)))
        .and_then(|()| sync_folder_of(folder))
        .map_err(|error| named(folder, &error))
}

fn read_piece(source: &mut File) -> io::Result<Vec<u8>> {
    let mut piece = Vec::with_capacity(PIECE_BYTES);
    source.take(PIECE_BYTES as u64).read_to_end(&mut piece)?;
    Ok(piece)
}

/// Makes the file again out of the folders that are left. Nothing has its name before the last piece is there. What a computer that went off
/// left of the same work goes away first.
pub fn restore(
    new_file: &Path,
    key: &PairingKey,
    shares: &[Share],
) -> Result<usize, Box<dyn Error>> {
    remove_unfinished(new_file)?;
    if new_file.exists() {
        return Err(format!("{}: there is a file already", new_file.display()).into());
    }
    let in_new_file = |error: io::Error| named(new_file, &error);
    let (unfinished, mut output) = create_beside(new_file, None).map_err(in_new_file)?;
    let write = |piece: Piece| Ok(output.write_all(piece.content()).map_err(in_new_file)?);
    let restored = for_each_piece(key, shares, write).and_then(|count| {
        let named_at_last = output.sync_all().and_then(|()| take_name(&unfinished, new_file));
        named_at_last.map_err(in_new_file)?;
        Ok(count)
    });
    fs::remove_file(&unfinished).ok(); // the file has its own name now, or was not finished
    restored
}

/// Makes again, in a new place, the folder that is not among these: each of its pieces is in one of them too. They are all opened on the way, so
/// nothing that a disk or a stranger has changed goes in it.
///
/// When all the folders of the file should be there with the new one, and some pieces still have fewer copies than at first, this is an error: another
/// folder does not hold what it says. The new one is good, and stays.
pub fn replace(
    new_folder: &Path,
    key: &PairingKey,
    shares: &[Share],
) -> Result<usize, Box<dyn Error>> {
    let missing = missing_from(shares)?;
    if let Some(made) = made_before(new_folder, key, shares, &missing)? {
        return told(new_folder, made, shares);
    }
    let mut new = NewShare::create(new_folder, missing.clone())?;
    let mut fingerprints = Vec::new();
    let mut thin_count = 0;
    let count = for_each_piece(key, shares, |piece| {
        // The seal of a piece is always the same: a folder that has these very bytes has the piece.
        let has_it = |share: &&Share| share.piece(piece.number).as_ref() == Some(&piece.sealed);
        let copies = shares.iter().filter(has_it).count()
            + usize::from(missing.keeps_height(piece.number, ONE_PIECE));
        thin_count += usize::from(copies < missing.kept().len());
        fingerprints.push(fingerprint_of(&piece.sealed));
        Ok(new.keep(piece.number, &piece.sealed)?)
    })?;
    new.write_list(&fingerprints)?;
    Pieces { shares: vec![new], count }.read_again_with(key)?.finish()?;
    told(new_folder, Made { count, thin_count }, shares)
}

/// The folder that `replace` has made.
#[derive(Clone, Copy)]
struct Made {
    /// Of the pieces of the file.
    count: usize,
    /// Of those that have fewer copies than at first.
    thin_count: usize,
}

fn told(new_folder: &Path, made: Made, shares: &[Share]) -> Result<usize, Box<dyn Error>> {
    let Made { count, thin_count } = made;
    if thin_count > 0 && still_away(shares) == 0 {
        let new_folder = new_folder.display();
        return Err(format!("{new_folder}: made again, and {thin_count} of {count} pieces still have fewer copies than at first: another folder is bad, or away, and spread-file check says which").into());
    }
    Ok(count)
}

/// For a `replace` that was stopped once its folder had its list, before anybody was told. Nothing when this folder is not the one that is missing, or
/// when the key does not open all that it should have.
fn made_before(
    new_folder: &Path,
    key: &PairingKey,
    shares: &[Share],
    missing: &ArchiveClasses,
) -> Result<Option<Made>, Box<dyn Error>> {
    let Some(made) = new_folder.to_str().and_then(|name| Share::open(name).ok()) else {
        return Ok(None);
    };
    if !made.is_finished() || made.fingerprints.is_none() || made.keeps != *missing {
        return Ok(None);
    }
    let Ok(alone) = open_every_copy(key, slice::from_ref(&made)) else { return Ok(None) };
    if !alone.faults.is_empty() {
        return Ok(None);
    }
    sync_folder_of(&made.folder.join(LIST)).map_err(|error| named(new_folder, &error))?;
    let count = alone.copies.len();
    let others = open_every_copy(key, shares)?.copies;
    let is_thin = |number: &u32| {
        let held = others.get(*number as usize).copied().unwrap_or(0);
        held + usize::from(missing.keeps_height(*number, ONE_PIECE)) < missing.kept().len()
    };
    let thin_count = (0..).take(count).filter(is_thin).count();
    Ok(Some(Made { count, thin_count }))
}

/// How many folders of this file are still missing, once the one that `replace` makes is there.
pub fn still_away(shares: &[Share]) -> usize {
    let count = shares.iter().find(|share| share.fingerprints.is_some());
    let count = count.map_or(0, |share| usize::from(share.keeps.class_count().get()));
    count.saturating_sub(shares.len() + 1)
}

/// Nobody signs a list: whoever holds a folder can write another one, that says that the file was cut in eight. What the folders say must be the same,
/// or we would make a folder that has half of the pieces.
pub fn lists_that_differ(shares: &[Share]) -> Option<String> {
    let counts: BTreeSet<_> = shares.iter().filter_map(Share::parts_of_the_file).collect();
    let with_a_list = shares.iter().filter(|share| share.fingerprints.is_some());
    let copies: BTreeSet<_> = with_a_list.map(|share| share.keeps.kept().len()).collect();
    if counts.len() <= 1 && copies.len() <= 1 {
        return None;
    }
    let said = shares.iter().map(|share| format!("{} says {}", share.name, share.keeps));
    let said = said.collect::<Vec<_>>().join(", ");
    Some(format!("these folders do not say the same of how the file was cut: {said}"))
}

/// The parts of the first folder that is not there.
fn missing_from(shares: &[Share]) -> Result<ArchiveClasses, Box<dyn Error>> {
    if let Some(words) = lists_that_differ(shares) {
        return Err(
            format!("{words}. Leave out the one that was changed, or restore the file").into()
        );
    }
    let with_a_list = shares.iter().find(|share| share.fingerprints.is_some());
    let keeps = &with_a_list.ok_or(NO_GOOD_LIST)?.keeps;
    let (count, copies) = (keeps.class_count(), keeps.kept().len());
    let mut there: Vec<&BTreeSet<u16>> = shares.iter().map(|share| share.keeps.kept()).collect();
    for place in 0..count.get() {
        let parts = parts_of(place, count, copies);
        match there.iter().position(|kept| **kept == parts) {
            // Each counts once: of two folders, both have the same parts.
            Some(found) => there.swap_remove(found),
            None => return Ok(ArchiveClasses::new(count, parts)?),
        };
    }
    Err("none of these folders is missing: leave out the one to make again".into())
}

/// A piece, as it lies in a folder and as it was in the file.
struct Piece {
    number: u32,
    sealed: Vec<u8>,
    /// With the mark that says whether another one follows.
    marked: Vec<u8>,
}

impl Piece {
    fn content(&self) -> &[u8] {
        self.marked.get(MARK_BYTES..).unwrap_or_default()
    }

    fn is_last(&self) -> bool {
        self.marked.first() == Some(&LAST_PIECE)
    }
}

/// Opens the pieces of the file, from the first one to the last, and gives their number.
fn for_each_piece(
    key: &PairingKey,
    shares: &[Share],
    mut act: impl FnMut(Piece) -> Result<(), Box<dyn Error>>,
) -> Result<usize, Box<dyn Error>> {
    let mut archive = Archive::new(first_key(key)?);
    for number in 0..=u32::MAX {
        let piece = open_piece(&mut archive, shares, number).ok_or_else(|| {
            let missing = format!("piece {number} is in none of these folders");
            let opens = |share: &&Share| opens_what_was_written(key, share);
            match shares.iter().find(|share| opens(share) == Some(false)) {
                None => missing,
                Some(share) if shares.iter().any(|share| opens(&share) == Some(true)) => {
                    format!("{missing}. {} was cut under another key", share.name)
                }
                Some(_) => ANOTHER_KEY.to_owned(),
            }
        })?;
        let is_last = piece.is_last();
        act(piece)?;
        if is_last {
            return Ok(number as usize + 1);
        }
    }
    Err("this file has no end".into())
}

/// From the first folder where it opens. A piece that was changed does not, and the fingerprints do not count here: who holds a folder can
/// write others.
fn open_piece<'folder>(
    archive: &mut Archive,
    shares: impl IntoIterator<Item = &'folder Share>,
    number: u32,
) -> Option<Piece> {
    let mut sealed = shares.into_iter().filter_map(|share| share.piece(number));
    sealed.find_map(|sealed| opened(archive, number, sealed))
}

fn opened(archive: &mut Archive, number: u32, sealed: Vec<u8>) -> Option<Piece> {
    match archive.open(&sealed) {
        Ok((found, marked)) if found == number => Some(Piece { number, sealed, marked }),
        _ => None,
    }
}

/// One key for each file, so no number comes twice under it.
fn first_key(key: &PairingKey) -> Result<Saved, &'static str> {
    key.start(Direction::FromDevice, PIECES_PER_KEY).ok_or("no key comes out of this one")
}

const NO_GOOD_LIST: &str = "the list of each of these folders is damaged: restore the file";
const ANOTHER_KEY: &str = "this is not the key of this file";

/// The first piece did not open, and it is as it was written: the key is another one. A piece that the disk has changed accuses nobody.
fn is_of_another_key(shares: &[Share]) -> bool {
    shares.iter().any(Share::has_its_first_piece)
}

/// Whether this key opens a piece of the folder that is as it was written. If not, the folder is of another file, or of the same one on another day. Nothing when
/// the disk has kept none.
fn opens_what_was_written(key: &PairingKey, share: &Share) -> Option<bool> {
    let mut fingerprints = (0..).zip(share.fingerprints.iter().flatten());
    let (number, _) =
        fingerprints.find(|(number, fingerprint)| share.is_as_written(*number, fingerprint))?;
    let mut archive = Archive::new(first_key(key).ok()?);
    Some(open_piece(&mut archive, [share], number).is_some())
}

/// What the key opens in these folders.
pub struct Opened {
    /// How many folders gave each piece of the file.
    pub copies: Vec<usize>,
    /// A line for each folder that does not have all that it should.
    pub faults: Vec<String>,
}

/// Opens every piece of every folder. Nothing less says that this key is the right one, and that the disks hold what was written.
pub fn open_every_copy(key: &PairingKey, shares: &[Share]) -> Result<Opened, Box<dyn Error>> {
    // When the last piece itself is lost, the lists say where the end was.
    let listed = shares.iter().filter_map(|share| Some(share.fingerprints.as_ref()?.len())).max();
    open_up_to(listed.unwrap_or(0), key, shares)
}

/// Goes on to the last piece, and to this number of them at least when nobody has it. A thread for each folder: they are on different disks.
fn open_up_to(
    piece_count: usize,
    key: &PairingKey,
    shares: &[Share],
) -> Result<Opened, Box<dyn Error>> {
    let first_key = first_key(key)?;
    let looks: Vec<Look> = thread::scope(|scope| {
        let look = |share| Look::at(share, piece_count, Archive::new(first_key.clone()));
        let threads: Vec<_> = shares.iter().map(|share| scope.spawn(move || look(share))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap_or_default()).collect()
    });
    let is_the_first_open = looks.iter().any(|look| look.opened.first() == Some(&0));
    if !is_the_first_open && is_of_another_key(shares) {
        return Err(ANOTHER_KEY.into());
    }

    let highest = looks.iter().filter_map(|look| look.opened.last()).max();
    let known_count = highest.map_or(0, |highest| *highest as usize + 1);
    let has_the_end = looks.iter().any(|look| look.has_the_end);
    // Without its end, the file has one piece more, at least.
    let count = if has_the_end { known_count } else { piece_count.max(known_count + 1) };
    let mut copies = vec![0; count];
    for number in looks.iter().flat_map(|look| &look.opened) {
        copies[*number as usize] += 1;
    }
    let faults = shares.iter().zip(&looks).filter_map(|(share, look)| {
        Some(format!("{}: {}", share.name, look.fault_of(share, count)?))
    });
    Ok(Opened { faults: faults.collect(), copies })
}

/// What the key found in one folder.
#[derive(Default)]
struct Look {
    /// The numbers of the pieces that open.
    opened: Vec<u32>,
    has_the_end: bool,
    is_list_false: bool,
}

impl Look {
    fn at(share: &Share, piece_count: usize, mut archive: Archive) -> Self {
        let mut look = Self::default();
        let mut places_of_nothing = 0;
        for number in (0..=u32::MAX).filter(|number| share.has(*number)) {
            let Some(sealed) = share.piece(number) else {
                if (number as usize) < piece_count {
                    continue; // a hole: the next ones may be there
                }
                break;
            };
            let Some(piece) = opened(&mut archive, number, sealed) else {
                places_of_nothing += u32::from(number as usize >= piece_count);
                if places_of_nothing == MOST_PLACES_OF_NOTHING {
                    break;
                }
                continue;
            };
            places_of_nothing = 0;
            look.opened.push(number);
            look.is_list_false |= share.lists_another(&piece);
            if piece.is_last() {
                look.has_the_end = true;
                break;
            }
        }
        look
    }

    fn fault_of(&self, share: &Share, count: usize) -> Option<String> {
        let kept = (0..).take(count).filter(|number| share.has(*number)).count();
        let lost = kept.saturating_sub(self.opened.len());
        if lost > 0 {
            return Some(format!("pieces that are lost there: {lost} of {kept}"));
        }
        if self.is_list_false {
            return Some("its list was changed".to_owned());
        }
        share.what_follows(count)
    }
}

/// What one folder holds: a file for each part that it keeps, and the fingerprints of all the pieces.
pub struct Share {
    /// As you gave it.
    pub name: String,
    folder: PathBuf,
    keeps: ArchiveClasses,
    /// Open as long as we read: 60 GB are a million pieces.
    parts: BTreeMap<u16, File>,
    /// Nothing when the list is damaged. The pieces are good all the same: each proves itself with its seal.
    fingerprints: Option<Vec<String>>,
}

/// How many folders had each piece when the file was cut.
pub fn copies_wanted(shares: &[Share]) -> usize {
    shares.iter().map(|share| share.keeps.kept().len()).max().unwrap_or(USUAL_COPIES)
}

/// The folders that can be read, each once. The others are left out. `report` hears of these, and of the lists that are damaged.
pub fn open_all(folders: &[&str], mut report: impl FnMut(String)) -> Result<Vec<Share>, String> {
    let mut shares: Vec<Share> = Vec::new();
    for folder in folders {
        match Share::open(folder) {
            Ok(share) if shares.iter().any(|other| other.folder == share.folder) => {}
            Ok(share) => {
                if share.fingerprints.is_none() {
                    report(format!(
                        "{folder}: its list is damaged, and its pieces serve without it"
                    ));
                }
                shares.push(share);
            }
            Err(error) => report(format!("without {folder}: {error}")),
        }
    }
    if shares.is_empty() {
        return Err("none of these folders can be read".to_owned());
    }
    Ok(shares)
}

/// Two folders that would be lost together: they are on one disk.
pub fn on_one_disk(folders: &[&str]) -> Option<(String, String)> {
    let mut disks = BTreeMap::new();
    for folder in folders {
        let Some(disk) = disk_of(Path::new(folder)) else { continue };
        if let Some(other) = disks.insert(disk, *folder) {
            return Some((other.to_owned(), (*folder).to_owned()));
        }
    }
    None
}

#[cfg(unix)]
fn disk_of(folder: &Path) -> Option<u64> {
    fs::metadata(folder).ok().map(|folder| std::os::unix::fs::MetadataExt::dev(&folder))
}

/// The letter of the disk, or the name of the server.
#[cfg(not(unix))]
fn disk_of(folder: &Path) -> Option<OsString> {
    let folder = folder.canonicalize().ok()?;
    folder.components().next().map(|disk| disk.as_os_str().to_owned())
}

impl Share {
    fn open(name: &str) -> Result<Self, Box<dyn Error>> {
        let folder = Path::new(name).canonicalize()?; // one folder has one path, whatever the way there
        let (keeps, fingerprints) = match read_list(&folder) {
            Some((keeps, fingerprints)) => (keeps, Some(fingerprints)),
            None => (parts_without_a_list(&folder)?, None),
        };
        let parts = open_parts(&folder, &keeps);
        Ok(Self { name: name.to_owned(), folder, keeps, parts, fingerprints })
    }

    /// Whether its cut went to its very end. The pieces may be whole without that, and the same command given again ends it.
    pub fn is_finished(&self) -> bool {
        self.folder.join(LIST).exists()
    }

    /// In how many parts the file was cut, as this folder says. Nothing when it has no list, and too few pieces to say it.
    fn parts_of_the_file(&self) -> Option<NonZeroU16> {
        let count = self.keeps.class_count();
        (self.fingerprints.is_some() || count.get() != MAX_CLASS_COUNT).then_some(count)
    }

    /// Whether this folder must have the piece.
    fn has(&self, number: u32) -> bool {
        self.keeps.keeps_height(number, ONE_PIECE)
    }

    /// The sealed piece, if this folder keeps it.
    fn piece(&self, number: u32) -> Option<Vec<u8>> {
        if !self.has(number) {
            return None;
        }
        let part = self.keeps.class_of(ONE_PIECE.unit_of(number));
        let place = u64::from(number / u32::from(self.keeps.class_count().get()));
        let mut file = self.parts.get(&part)?;
        file.seek(SeekFrom::Start(place * SEALED_PIECE_BYTES)).ok()?;
        let mut sealed = Vec::new();
        file.take(SEALED_PIECE_BYTES).read_to_end(&mut sealed).ok()?;
        (!sealed.is_empty()).then_some(sealed)
    }

    fn is_as_written(&self, number: u32, fingerprint: &str) -> bool {
        self.piece(number).is_some_and(|sealed| fingerprint_of(&sealed) == fingerprint)
    }

    /// Whether the list has another fingerprint for this piece, that the key has opened: somebody wrote the list again.
    fn lists_another(&self, piece: &Piece) -> bool {
        let Some(fingerprints) = &self.fingerprints else { return false };
        let listed = usize::try_from(piece.number).ok().and_then(|number| fingerprints.get(number));
        listed.is_none_or(|listed| *listed != fingerprint_of(&piece.sealed))
    }

    /// What somebody added behind the last piece of the file, that no key would ever look at.
    fn what_follows(&self, piece_count: usize) -> Option<String> {
        let first = u32::try_from(piece_count).ok()?;
        let after = first..first.checked_add(self.keeps.class_count().get().into())?;
        let is_there = after.into_iter().any(|number| self.piece(number).is_some());
        is_there.then(|| "something was added after its last piece".to_owned())
    }

    /// Without the key: how many pieces this folder keeps, and how many of them are no longer as its list says. Nothing when the list is damaged.
    pub fn kept_and_changed(&self) -> Option<(usize, usize)> {
        let listed = (0..).zip(self.fingerprints.as_ref()?).filter(|(number, _)| self.has(*number));
        let is_good: Vec<bool> =
            listed.map(|(number, fingerprint)| self.is_as_written(number, fingerprint)).collect();
        Some((is_good.len(), is_good.iter().filter(|is_good| !**is_good).count()))
    }

    fn has_its_first_piece(&self) -> bool {
        let first = self.fingerprints.as_ref().and_then(|all| all.first());
        first.is_some_and(|fingerprint| self.is_as_written(0, fingerprint))
    }
}

/// A part that cannot be opened is as one that is gone: its pieces are missing here.
fn open_parts(folder: &Path, keeps: &ArchiveClasses) -> BTreeMap<u16, File> {
    let opened = |part: &u16| Some((*part, open_a_file(&file_of(folder, *part)).ok()?));
    keeps.kept().iter().filter_map(opened).collect()
}

/// Whoever holds a folder may put a pipe there, under the name of a file of ours: to open it is to wait for ever.
fn open_a_file(path: &Path) -> io::Result<File> {
    if fs::metadata(path)?.is_file() {
        File::open(path)
    } else {
        Err(io::Error::other("this is not a file"))
    }
}

/// The parts that a folder keeps, and the fingerprint of every piece, if this list is as it was written. That of a cut that was stopped just before its
/// end is whole too.
fn read_list(folder: &Path) -> Option<(ArchiveClasses, Vec<String>)> {
    let list = open_a_file(&folder.join(LIST))
        .or_else(|_| open_a_file(&folder.join(UNFINISHED_LIST)))
        .ok()?;
    let list = text_of_list(list)?;
    let (fingerprint, list) = list.split_once('\n')?;
    if fingerprint_of(list.as_bytes()) != fingerprint {
        return None;
    }
    let mut lines = list.lines();
    let keeps = ArchiveClasses::parse(lines.next()?).ok()?;
    Some((keeps, lines.map(str::to_owned).collect()))
}

/// Reads a list as long as it is one. Whoever holds the folder can make it a thousand gigabytes long, with zeros that take no room on their disk, and
/// would fill our memory.
pub(crate) fn text_of_list(mut list: impl Read) -> Option<String> {
    let mut text = Vec::new();
    loop {
        let start = text.len();
        list.by_ref().take(PIECE_BYTES as u64).read_to_end(&mut text).ok()?;
        if start == text.len() {
            return String::from_utf8(text).ok();
        }
        // The fingerprints, `4:0,1`, and the ends of the lines.
        let is_ours = |byte: &u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f' | b':' | b',' | b'\n');
        if !text[start..].iter().all(is_ours) {
            return None;
        }
    }
}

/// Without its list, a folder says it all the same: its files have the numbers of their parts, and from one piece of a part to the next one, there are
/// as many pieces as there are parts.
fn parts_without_a_list(folder: &Path) -> Result<ArchiveClasses, Box<dyn Error>> {
    let names = names_in(folder)?;
    let parts: BTreeSet<u16> = names.iter().filter_map(|name| part_in(name)).collect();
    let count = parts.iter().find_map(|part| step_of(&file_of(folder, *part)));
    // When no part has two pieces, each starts with its own, and the count says nothing more.
    let count = count.or(NonZeroU16::new(MAX_CLASS_COUNT)).ok_or("no part")?;
    Ok(ArchiveClasses::new(count, parts).map_err(|_| "it has no list, and no piece")?)
}

/// How far the second piece of a part is from the first one. The number of a piece is in front of it.
fn step_of(part: &Path) -> Option<NonZeroU16> {
    let mut file = open_a_file(part).ok()?;
    let mut number_at = |place: u64| {
        let mut start = [0; ADDED_BYTES];
        file.seek(SeekFrom::Start(place * SEALED_PIECE_BYTES)).ok()?;
        file.read_exact(&mut start).ok()?;
        number_of(&start).ok()
    };
    let (first, second) = (number_at(0)?, number_at(1)?);
    NonZeroU16::new(second.checked_sub(first)?.try_into().ok()?)
}

/// A folder being written. It goes away if the work stops before its end.
struct NewShare {
    folder: PathBuf,
    keeps: ArchiveClasses,
    files: BTreeMap<u16, File>,
    /// Locked as long as this program lives.
    list: File,
    is_finished: bool,
}

impl NewShare {
    /// In a new folder, an empty one, or one where a cut was stopped, at whatever moment that was.
    fn create(folder: &Path, keeps: ArchiveClasses) -> Result<Self, String> {
        let failed = |error: io::Error| named(folder, &error);
        match fs::create_dir(folder) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                return Err(failed(error));
            }
            _ => refuse_what_is_yours(folder)?,
        }
        let unfinished = folder.join(UNFINISHED_LIST);
        let list = open_for_us_alone(&unfinished, folder)?;
        if folder.join(LIST).exists() {
            fs::remove_file(&unfinished).ok(); // another program has finished this folder just before the lock
            return Err(format!("{}: another program has finished it", folder.display()));
        }
        let mut share = Self {
            folder: folder.to_owned(),
            keeps,
            files: BTreeMap::new(),
            list,
            is_finished: false,
        };
        share.list.set_len(0).and_then(|()| sync_folder_of(&unfinished)).map_err(failed)?;
        remove_parts(folder).map_err(failed)?;
        for part in share.keeps.kept() {
            let file = File::create_new(file_of(folder, *part)).map_err(failed)?;
            share.files.insert(*part, file);
        }
        Ok(share)
    }

    fn keep(&mut self, number: u32, sealed: &[u8]) -> Result<(), String> {
        if !self.keeps.keeps_height(number, ONE_PIECE) {
            return Ok(());
        }
        let part = self.keeps.class_of(ONE_PIECE.unit_of(number));
        let written = self.files.get_mut(&part).map_or(Ok(()), |file| file.write_all(sealed));
        written.map_err(|error| named(&self.folder, &error))
    }

    /// Once every piece is on the disk: a folder whose list is empty was cut short, and is not used.
    fn write_list(&mut self, fingerprints: &[String]) -> Result<(), String> {
        let list = format!("{}\n{}", self.keeps, fingerprints.join("\n"));
        let list = format!("{}\n{list}", fingerprint_of(list.as_bytes()));
        let synced = self.files.values().try_for_each(File::sync_all);
        synced
            .and_then(|()| self.list.write_all(list.as_bytes()))
            .and_then(|()| self.list.sync_all())
            .and_then(|()| sync_folder_of(&self.folder.join(LIST)))
            .map_err(|error| named(&self.folder, &error))
    }
}

/// The list of a folder that one program writes at a time, whether it was there or not. Some network disks have no lock: two programs are not kept apart
/// there.
fn open_for_us_alone(list: &Path, folder: &Path) -> Result<File, String> {
    let list = open_ours(list, File::options().write(true)).map_err(|error| named(list, &error))?;
    refuse_if_locked(&list, folder)?;
    Ok(list)
}

/// Locks the list, unless another program has it.
fn refuse_if_locked(list: &File, folder: &Path) -> Result<(), String> {
    match lock_in_time(list) {
        Err(TryLockError::WouldBlock) => {
            Err(format!("{}: another program is writing it", folder.display()))
        }
        _ => Ok(()),
    }
}

impl Drop for NewShare {
    fn drop(&mut self) {
        if self.is_finished {
            return;
        }
        self.files.clear(); // closed, or Windows would keep them
        // The list goes last: as long as it is there, everybody knows that the parts are ours. An error here is told by nobody: what matters
        // is the one that stopped the work.
        let unfinished = self.folder.join(UNFINISHED_LIST);
        let removed = remove_parts(&self.folder).and_then(|()| sync_folder_of(&unfinished));
        if removed.is_ok() && fs::remove_file(&unfinished).is_ok() {
            fs::remove_dir(&self.folder).ok();
        }
    }
}

/// A cut writes its unfinished list first, and removes it last. So a folder where a computer went off in the middle has this list, and parts.
/// Anything else is yours, parts without a list too, and nothing of yours is written over. A name that starts with a dot is of your system.
fn refuse_what_is_yours(folder: &Path) -> Result<(), String> {
    let names = names_in(folder).map_err(|error| named(folder, &error))?;
    // A link of this name is not our list: somebody would have us write over the file that it leads to.
    let was_stopped = names.iter().any(|name| name == UNFINISHED_LIST)
        && !folder.join(UNFINISHED_LIST).is_symlink();
    let is_yours = |name: &&String| {
        let is_ours = was_stopped && (is_part(name) || name.as_str() == UNFINISHED_LIST);
        !is_ours && !name.starts_with('.')
    };
    // The first by its name: a disk lists them in an order of its own.
    match names.iter().filter(is_yours).min() {
        Some(name) => {
            let folder = folder.display();
            Err(format!("{folder}: {name} is there already, and nothing is written over"))
        }
        None => Ok(()),
    }
}

fn remove_parts(folder: &Path) -> io::Result<()> {
    let names = names_in(folder)?;
    names
        .iter()
        .filter(|name| is_part(name))
        .try_for_each(|name| fs::remove_file(folder.join(name)))
}

fn names_in(folder: &Path) -> io::Result<Vec<String>> {
    let names = fs::read_dir(folder)?;
    names.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned())).collect()
}

/// `part-7`.
fn is_part(name: &str) -> bool {
    part_in(name).is_some()
}

fn part_in(name: &str) -> Option<u16> {
    name.strip_prefix(PART)?.parse().ok()
}

fn named(path: &Path, error: &io::Error) -> String {
    format!("{}: {error}", path.display())
}

fn file_of(folder: &Path, part: u16) -> PathBuf {
    folder.join(format!("{PART}{part}"))
}

fn fingerprint_of(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes))
}
