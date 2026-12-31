//! A day of rushes for another studio: one pack where each clip comes out alone, the list of what went in, and a sum of 32 bytes that both studios
//! compare. Each clip is read once, for its fingerprint and for the pack together.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread::available_parallelism;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_swiftsync::{Aggregate, ListHasher, SharedSecret};
use bitcoin2050_zstd::seekable::{DEFAULT_FRAME_CONTENT_BYTES, Reader, Writer};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

use crate::new_file::{NewFile, named, refuse_if_others_read, remove_abandoned};

pub const PACK: &str = "rushes.pack.zst";
pub const LIST: &str = "rushes.list";
const WITHOUT_A_LIST: &str = "this pack has no list: a shuttle was cut while it was made. Remove it, and make the shuttle again";
const SECRET_BYTES: usize = 64;
const PIECE_BYTES: usize = 1 << 20;
const DRAWERS: usize = 256;
/// What the first line of a list begins with. The day is in the sum: the shuttle of yesterday never passes for that of today.
const DAY_LINE: &str = "day  ";
/// Before the secret, in what tells one secret from another: this print is of no use in a sum.
const SECRET_TAG: &[u8] = b"rushes-shuttle, which secret";
const SECRET_PRINT_BYTES: usize = 8;

/// A line of the list, which is what the two studios compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub sha256: String,
    pub bytes: u64,
    /// From the folder of the day, with `/` on every system.
    pub path: String,
}

impl Clip {
    fn line(&self) -> String {
        format!("{}  {}  {}", self.sha256, self.bytes, self.path)
    }
}

/// The list of a shuttle: its day, and its clips in the order of the pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    pub name: String,
    pub clips: Vec<Clip>,
}

impl Day {
    /// The lines that are added up: the day, then each clip.
    fn lines(&self) -> impl Iterator<Item = String> + '_ {
        let day = format!("{DAY_LINE}{}", self.name);
        std::iter::once(day).chain(self.clips.iter().map(Clip::line))
    }
}

/// A clip of the pack that is not the one of the list.
#[derive(Debug, PartialEq, Eq)]
pub struct Damaged {
    pub path: String,
    pub why: String,
}

fn refused(path: &Path, why: &str) -> io::Error {
    named(path, &io::Error::other(why))
}

/// Draws the secret of two studios, in a file that its owner alone reads. It travels once, by hand.
pub fn new_secret(file: &Path) -> io::Result<()> {
    let shared = SharedSecret::from_operating_system().map_err(io::Error::other)?;
    let mut secret = NewFile::create_private(file)?;
    secret.write_all(shared.as_bytes())?;
    secret.keep()
}

pub fn read_secret(file: &Path) -> io::Result<SharedSecret> {
    let bytes = fs::read(file).map_err(|error| named(file, &error))?;
    let secret: [u8; SECRET_BYTES] = bytes
        .try_into()
        .map_err(|_| refused(file, "a secret has 64 bytes: make one with `new-secret`"))?;
    refuse_if_others_read(file, "secret")?;
    Ok(SharedSecret::from_bytes(secret))
}

/// Every file under `folder`, by its path, in the order of the names. A link is refused: nobody knows what it would bring.
fn files_under(folder: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let mut to_visit = vec![(folder.to_path_buf(), String::new())];
    while let Some((directory, prefix)) = to_visit.pop() {
        for entry in fs::read_dir(&directory).map_err(|error| named(&directory, &error))? {
            let entry = entry.map_err(|error| named(&directory, &error))?;
            let place = entry.path();
            let Ok(name) = entry.file_name().into_string() else {
                return Err(refused(&place, "its name is not text"));
            };
            if name.contains(char::is_control) {
                return Err(refused(
                    &place,
                    "a line end in a name would make two lines of the list",
                ));
            }
            let kind = entry.file_type().map_err(|error| named(&place, &error))?;
            if kind.is_dir() {
                to_visit.push((place, format!("{prefix}{name}/")));
            } else if kind.is_file() {
                found.insert(format!("{prefix}{name}"), place);
            } else {
                return Err(refused(
                    &place,
                    "a link, a pipe or a device: only files go in a shuttle",
                ));
            }
        }
    }
    if found.is_empty() {
        return Err(refused(folder, "no file here"));
    }
    Ok(found)
}

/// Makes the shuttle of `folder` in `shuttle`, a folder that has none yet. The pack and the list have their names once they are whole.
pub fn make(folder: &Path, shuttle: &Path, day: &str, level: CompressionLevel) -> io::Result<Day> {
    if day.is_empty() || day.contains(char::is_control) {
        return Err(io::Error::other("the day is a word on one line, 2026-12-28-A for instance"));
    }
    let files = files_under(folder)?;
    fs::create_dir_all(shuttle).map_err(|error| named(shuttle, &error))?;
    let (pack_path, list_path) = (shuttle.join(PACK), shuttle.join(LIST));
    remove_abandoned(shuttle)?;
    if pack_path.exists() && !list_path.exists() {
        // The list comes last. `sum` and `take` refuse this pack, and it is for you to say that it goes.
        return Err(refused(&pack_path, WITHOUT_A_LIST));
    }
    if pack_path.exists() || list_path.exists() {
        // Said before an hour of work, and not after it.
        return Err(refused(shuttle, "a shuttle is here already: give another folder"));
    }
    // All the processors, and the same bytes whatever their number: the pack of this day is the same on every machine.
    let mut parameters = CompressionParameters::new(level);
    let threads = CompressionParameter::Threads(available_parallelism().ok());
    parameters.set(threads).map_err(io::Error::other)?;
    let pack = NewFile::create(&pack_path)?;
    let mut writer = Writer::with_parameters(pack, &parameters, DEFAULT_FRAME_CONTENT_BYTES)
        .map_err(io::Error::other)?;
    let mut clips = Vec::with_capacity(files.len());
    for (path, on_disk) in files {
        clips.push(pack_one(&mut writer, path, &on_disk)?);
        // So that this clip opens without the one before.
        writer.end_frame()?;
    }
    let day = Day { name: day.to_owned(), clips };
    let mut list = NewFile::create(&list_path)?;
    for line in day.lines() {
        writeln!(list, "{line}")?;
    }
    writer.finish()?.keep()?;
    list.keep()?;
    Ok(day)
}

/// One reading for both: the fingerprint, and the pack.
fn pack_one(writer: &mut impl Write, path: String, on_disk: &Path) -> io::Result<Clip> {
    let mut source = File::open(on_disk).map_err(|error| named(on_disk, &error))?;
    let announced = source.metadata().map_err(|error| named(on_disk, &error))?.len();
    let (mut hasher, mut bytes) = (Sha256::new(), 0u64);
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = source.read(&mut piece).map_err(|error| named(on_disk, &error))?;
        if read == 0 {
            break;
        }
        hasher.update(&piece[..read]);
        writer.write_all(&piece[..read])?;
        bytes += read as u64;
    }
    if bytes != announced {
        return Err(refused(
            on_disk,
            "it changed while it was packed: is the card still being copied?",
        ));
    }
    Ok(Clip { sha256: hex::encode(&hasher.finalize()), bytes, path })
}

/// The list that came with the shuttle.
pub fn read_list(shuttle: &Path) -> io::Result<Day> {
    let path = shuttle.join(LIST);
    let text = fs::read_to_string(&path).map_err(|error| named(&path, &error))?;
    let mut lines = text.lines();
    let name = lines.next().and_then(|line| line.strip_prefix(DAY_LINE));
    let name = name.ok_or_else(|| refused(&path, "line 1 does not say the day"))?;
    let mut clips = Vec::new();
    for (index, line) in lines.enumerate() {
        let wrong =
            || refused(&path, &format!("line {} is not `fingerprint  bytes  path`", index + 2));
        let mut parts = line.splitn(3, "  ");
        let (Some(sha256), Some(bytes), Some(clip)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(wrong());
        };
        let bytes = bytes.parse().map_err(|_| wrong())?;
        if sha256.len() != 64 || clip.is_empty() {
            return Err(wrong());
        }
        clips.push(Clip { sha256: sha256.to_owned(), bytes, path: clip.to_owned() });
    }
    // The list comes from the courier: past this, the place of a clip in the pack would be that of another one.
    let whole = clips.iter().try_fold(0_u64, |whole, clip: &Clip| whole.checked_add(clip.bytes));
    whole.ok_or_else(|| refused(&path, "its sizes add up to more than any disk holds"))?;
    Ok(Day { name: name.to_owned(), clips })
}

fn open_pack(shuttle: &Path) -> io::Result<Reader<BufReader<File>>> {
    let path = shuttle.join(PACK);
    let file = File::open(&path).map_err(|error| named(&path, &error))?;
    Reader::new(BufReader::new(file)).map_err(|error| named(&path, &error))
}

/// Reads one clip of the pack, gives it to `output` as it comes, and says its fingerprint.
fn read_clip(
    pack: &mut Reader<BufReader<File>>,
    start: u64,
    clip: &Clip,
    mut output: impl Write,
) -> io::Result<String> {
    pack.seek(SeekFrom::Start(start))?;
    let (mut hasher, mut left) = (Sha256::new(), clip.bytes);
    let mut piece = vec![0; PIECE_BYTES];
    while left > 0 {
        let wanted = usize::try_from(left).unwrap_or(PIECE_BYTES).min(PIECE_BYTES);
        let read = pack.read(&mut piece[..wanted])?;
        if read == 0 {
            return Err(io::Error::other("the pack ends before this clip does"));
        }
        hasher.update(&piece[..read]);
        output.write_all(&piece[..read])?;
        left -= read as u64;
    }
    Ok(hex::encode(&hasher.finalize()))
}

/// Reads the whole pack again, and gives the list of what is really in it, with the clips that are not those of the list that came.
/// The sums of a studio are made of what it read, never of what it was told.
pub fn read_again(shuttle: &Path) -> io::Result<(Day, Vec<Damaged>)> {
    let announced = read_list(shuttle)?;
    let mut pack = open_pack(shuttle)?;
    let (mut start, mut damaged, mut found) = (0u64, Vec::new(), Vec::new());
    for clip in &announced.clips {
        match read_clip(&mut pack, start, clip, io::sink()) {
            Ok(sha256) if sha256 == clip.sha256 => found.push(clip.clone()),
            Ok(sha256) => {
                let why = "it is not the clip of the list".to_owned();
                damaged.push(Damaged { path: clip.path.clone(), why });
                found.push(Clip { sha256, ..clip.clone() });
            }
            // What cannot be read is not in the list of this studio: the drawer of the true clip differs, and no other.
            Err(error) => {
                let why = format!("it does not open, {error}");
                damaged.push(Damaged { path: clip.path.clone(), why });
            }
        }
        start += clip.bytes;
    }
    let held = pack.seek(SeekFrom::End(0))?;
    if held != start {
        let why = format!("the pack holds {held} bytes, and the list {start}");
        damaged.push(Damaged { path: PACK.to_owned(), why });
    }
    Ok((Day { name: announced.name, clips: found }, damaged))
}

/// Takes one clip out, without opening the others. Nothing is given to `output` that is not the clip of the list: it is compared first.
pub fn take(shuttle: &Path, path: &str, mut output: impl Write) -> io::Result<()> {
    let day = read_list(shuttle)?;
    let mut start = 0;
    let mut found = None;
    for clip in &day.clips {
        if clip.path == path {
            found = Some(clip);
            break;
        }
        start += clip.bytes;
    }
    let pack_path = shuttle.join(PACK);
    let clip = found.ok_or_else(|| refused(&pack_path, &format!("`{path}` is not in its list")))?;
    let mut pack = open_pack(shuttle)?;
    let damaged = || refused(&pack_path, &format!("`{path}` was damaged: ask for this clip again"));
    if read_clip(&mut pack, start, clip, io::sink()).map_err(|_| damaged())? != clip.sha256 {
        return Err(damaged());
    }
    read_clip(&mut pack, start, clip, &mut output).map(|_| ())
}

/// The print of a line, and its drawer: the first byte of the print, the same in both studios.
fn print_of(hasher: &ListHasher, line: &str) -> (Aggregate, usize) {
    let mut alone = Aggregate::ZERO;
    alone.add(&hasher.digest_of_bytes(line.as_bytes()));
    let [first, ..] = alone.to_bytes();
    (alone, usize::from(first))
}

/// The sum of a day, in hexadecimal: 32 bytes, to read to the other studio. The same sum: the same day, the same clips.
pub fn sum(day: &Day, secret: &SharedSecret) -> String {
    let hasher = ListHasher::new(secret);
    let whole = day
        .lines()
        .fold(Aggregate::ZERO, |sum, line| sum.combined_with(print_of(&hasher, &line).0));
    hex::encode(&whole.to_bytes())
}

/// The same sum in 256 parts, a line each, after the line that says which secret and which day: when the sums differ, the parts say where to look.
pub fn drawers(day: &Day, secret: &SharedSecret) -> Vec<String> {
    let hasher = ListHasher::new(secret);
    let mut sums = vec![Aggregate::ZERO; DRAWERS];
    for line in day.lines() {
        let (print, drawer) = print_of(&hasher, &line);
        sums[drawer] = sums[drawer].combined_with(print);
    }
    let sums = sums.iter().map(|sum| hex::encode(&sum.to_bytes()));
    std::iter::once(head_of(day, secret)).chain(sums).collect()
}

/// The first line of the drawers: which secret they were made with, in a few digits that give nothing of it, and of which day they are.
fn head_of(day: &Day, secret: &SharedSecret) -> String {
    let print = Sha256::digest(&[SECRET_TAG, secret.as_bytes()].concat());
    format!("secret {}  {DAY_LINE}{}", hex::encode(&print[..SECRET_PRINT_BYTES]), day.name)
}

/// The clips of `day` to send again: those of the drawers that are not the same at the other studio. A clip that arrived whole may be among
/// them, when it shares a drawer with what the other studio read in place of a damaged one.
pub fn to_send_again<'day>(
    day: &'day Day,
    secret: &SharedSecret,
    their_drawers: &[String],
) -> Result<Vec<&'day Clip>, String> {
    let expected = 1 + DRAWERS;
    if their_drawers.len() != expected {
        return Err(format!("{expected} lines are expected, and {} came", their_drawers.len()));
    }
    let ours = drawers(day, secret);
    let (our_head, their_head) = (ours[0].as_str(), their_drawers[0].trim());
    if their_head != our_head {
        // With another secret, or for another day, every drawer differs: that says nothing of the clips.
        return Err(format!(
            "theirs is `{their_head}`, and yours is `{our_head}`: compare the file of the secret and the day before you send anything"
        ));
    }
    let (ours, their_drawers) = (&ours[1..], &their_drawers[1..]);
    let hasher = ListHasher::new(secret);
    let differs = |clip: &&Clip| {
        let drawer = print_of(&hasher, &clip.line()).1;
        ours[drawer] != their_drawers[drawer].trim()
    };
    Ok(day.clips.iter().filter(differs).collect())
}
