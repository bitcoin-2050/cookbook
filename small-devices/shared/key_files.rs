//! On your computer: the pairing key of each device, and the present key of its line, in files that you alone can read.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::hash_map::RandomState;
use std::error::Error;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::sealed::{Direction, KEY_BYTES, Kept, PairingKey, Saved};

use crate::held_file;

/// A folder that nobody else looks in: the names of your devices say something too. One that is there already keeps its rights.
pub fn make_folder(path: &Path) -> std::io::Result<()> {
    let mut folder = fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(path)
}

/// Makes the key of a new device: 32 bytes, that go in the device too, then a check for this computer. It never writes over a file: a key that is lost does
/// not come back.
pub fn new_key(path: &Path) -> Result<PairingKey, Box<dyn Error>> {
    let mut bytes = Zeroizing::new([0; KEY_BYTES]);
    getrandom::fill(bytes.as_mut_slice())?;
    let key = PairingKey::new(bytes.as_slice()).map_err(|_| "the system gives no random bytes")?;

    let written = write_key(path, &with_a_check(bytes.as_slice()));
    written.map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => {
            format!("{}: there is a key already, and it is never written over", path.display())
        }
        _ => format!("{}: {error}", path.display()),
    })?;
    // What a device of the same name left, or a program that was stopped here. It has another mark, and would not count.
    forget_lines(path)?;
    Ok(key)
}

pub fn read_key(path: &Path) -> Result<PairingKey, Box<dyn Error>> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let bytes = Zeroizing::new(bytes);
    let key = match bytes.len() {
        KEY_BYTES => bytes.as_slice(), // one that you drew yourself
        KEY_WITH_A_CHECK_BYTES => without_its_check(&bytes).ok_or_else(|| {
            let advice = "this key was changed on the disk: take the copy that you saved";
            format!("{}: {advice}", path.display())
        })?,
        _ => &[],
    };
    let key = PairingKey::new(key);
    let key =
        key.map_err(|_| format!("{}: this is no key of {KEY_BYTES} bytes", path.display()))?;
    refuse_if_others_read(path)?;
    Ok(key)
}

/// Whoever reads a key speaks in the name of the device, and `cp` or an editor may have opened it to all. Windows gives a file the rights of its folder.
#[cfg_attr(not(unix), expect(clippy::unnecessary_wraps, reason = "nothing is refused there"))]
fn refuse_if_others_read(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        const THE_OTHERS: u32 = 0o077;
        let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let metadata = fs::metadata(path).map_err(|error| named(&error))?;
        if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & THE_OTHERS != 0 {
            let path = path.display();
            return Err(named(&format!("others can read this key: chmod 600 {path}")));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

const UNFINISHED: &str = ".unfinished";
/// In the name of a key that is not finished: `gate.key.0f3c5a7e9b1d2468.unfinished`.
const DIGITS: usize = 16;
const CHECK_BYTES: usize = 4;
const KEY_WITH_A_CHECK_BYTES: usize = KEY_BYTES + CHECK_BYTES;

/// What goes in a file: these bytes, then their check. A disk loses a bit one day. A key would then be another one, a line would go back to numbers that have
/// served, and no program would see it.
pub fn with_a_check(bytes: &[u8]) -> Zeroizing<Vec<u8>> {
    let mut checked = Zeroizing::new(Vec::with_capacity(bytes.len() + CHECK_BYTES));
    checked.extend(bytes.iter().chain(&check_of(bytes)));
    checked
}

/// What `replace_with` was given, or nothing when a single bit has changed since.
pub fn without_its_check(written: &[u8]) -> Option<&[u8]> {
    let (bytes, check) = written.split_last_chunk()?;
    (check_of(bytes) == *check).then_some(bytes)
}

/// CRC-32, the one of zip files (ISO 3309). It is against a disk, and not against somebody, who would make it again.
fn check_of(bytes: &[u8]) -> [u8; CHECK_BYTES] {
    const REVERSED_POLYNOMIAL: u32 = 0xEDB8_8320;
    let mut check = u32::MAX;
    for byte in bytes {
        check ^= u32::from(*byte);
        for _ in 0..u8::BITS {
            let is_odd = check & 1 == 1;
            check >>= 1;
            if is_odd {
                check ^= REVERSED_POLYNOMIAL;
            }
        }
    }
    (!check).to_le_bytes()
}

/// Forgets a device: its pairing key, then the present keys of its lines. In this order: a line whose key is gone opens nothing any more, and a
/// key without its line would take the old messages again. Call it again if it was stopped in between.
pub fn forget_key(path: &Path) -> Result<(), Box<dyn Error>> {
    if path.is_symlink() {
        // Without it the key would stay where it is, and the thief with it.
        return Err(
            format!("{}: this is a link: forget the key that it shows", path.display()).into()
        );
    }
    let had_a_key = wipe(path)?;
    let had_a_line = forget_lines(path)?;
    if had_a_key || had_a_line {
        return Ok(());
    }
    Err(format!("{}: there is no such key", path.display()).into())
}

/// Says whether there was one.
fn forget_lines(key_file: &Path) -> Result<bool, Box<dyn Error>> {
    let mut had_one = false;
    for direction in [Direction::FromDevice, Direction::ToDevice] {
        let line = line_of(key_file, direction);
        if let Some(count) = Count::path_of(&line) {
            wipe(&count)?;
        }
        for path in [with_ending(&line, LOCK), unfinished(&line), line] {
            had_one |= wipe(&path)?;
        }
    }
    forget_unfinished_keys(key_file)?;
    Ok(had_one)
}

/// What a program that was stopped left of a key of this name. It has never served, or it is a second name of the key itself.
fn forget_unfinished_keys(key_file: &Path) -> Result<(), Box<dyn Error>> {
    let folder = key_file.parent().filter(|folder| !folder.as_os_str().is_empty());
    let folder = folder.unwrap_or(Path::new("."));
    let start = format!("{}.", key_file.file_name().unwrap_or_default().to_string_lossy());
    let named = |error: std::io::Error| format!("{}: {error}", folder.display());
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries.map_err(named)?,
    };
    for entry in entries {
        let entry = entry.map_err(named)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let digits = name.strip_prefix(&start).and_then(|rest| rest.strip_suffix(UNFINISHED));
        let is_one = digits.is_some_and(|digits| {
            digits.len() == DIGITS && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
        });
        if is_one {
            held_file::remove(entry.path()).map_err(named)?;
        }
    }
    Ok(())
}

/// Writes over a key, then removes the file. A disk may still keep a copy that was moved: what protects you is that no program reads this key
/// any more. Says whether there was one. Of a link that somebody put there, the link alone goes: the file that it shows is another one.
fn wipe(path: &Path) -> Result<bool, Box<dyn Error>> {
    let named = |error: std::io::Error| format!("{}: {error}", path.display());
    if path.is_symlink() {
        fs::remove_file(path).map_err(named)?;
        return Ok(true);
    }
    let mut file = match OpenOptions::new().write(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(named(error).into()),
    };
    let length = file.metadata().map_err(named)?.len();
    if length > 0 {
        let mut noise = vec![0; usize::try_from(length)?];
        getrandom::fill(&mut noise)?;
        file.write_all(&noise).and_then(|()| file.sync_all()).map_err(named)?;
    }
    fs::remove_file(path).map_err(named)?;
    Ok(true)
}

/// The file beside a pairing key where the present key of a line goes: `gate.key.from-device`, for what `gate` says.
fn line_of(key_file: &Path, direction: Direction) -> PathBuf {
    with_ending(
        key_file,
        match direction {
            Direction::FromDevice => ".from-device",
            Direction::ToDevice => ".to-device",
        },
    )
}

fn unfinished(path: &Path) -> PathBuf {
    with_ending(path, UNFINISHED)
}

/// After the whole name: `john.doe` and `john.smith` have two files.
fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
}

/// Where your computer keeps the present key of a line: what a sector of flash is for a device. This file is all that there is of the line. When the
/// pairing key stays beside it, take `KeptLine`.
pub struct KeptFile(pub PathBuf);

impl KeptFile {
    /// What was written last. Nothing for a line that begins.
    pub fn saved(&self) -> Result<Option<Saved>, Box<dyn Error>> {
        self.read()?.map(|bytes| self.line_in(&bytes)).transpose()
    }

    fn read(&self) -> Result<Option<Zeroizing<Vec<u8>>>, Box<dyn Error>> {
        let written = match fs::read(&self.0) {
            Ok(bytes) => Zeroizing::new(bytes),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", self.0.display()).into()),
        };
        let bytes = without_its_check(&written).ok_or_else(|| self.no_line())?;
        refuse_if_others_read(&self.0)?;
        Ok(Some(Zeroizing::new(bytes.to_vec())))
    }

    fn line_in(&self, bytes: &[u8]) -> Result<Saved, Box<dyn Error>> {
        Ok(Saved::from_bytes(bytes).map_err(|_| self.no_line())?)
    }

    fn no_line(&self) -> String {
        format!("{}: this is no key of a line", self.0.display())
    }

    /// Under another name, down to the disk, and then under its own: a cut of power leaves the one before, or this one. A check goes behind these bytes, that
    /// `without_its_check` reads again.
    pub fn replace_with(&self, bytes: &[u8]) -> std::io::Result<()> {
        let unfinished = unfinished(&self.0);
        // Left by a cut of power, or a link that somebody put there: `write_new` follows none.
        match held_file::remove(&unfinished) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        write_new(&unfinished, &with_a_check(bytes))?;
        held_file::rename(&unfinished, &self.0)?;
        // The new name is on the disk once the folder is. Windows does it by itself.
        #[cfg(unix)]
        if let Some(folder) = self.0.parent().filter(|folder| !folder.as_os_str().is_empty()) {
            File::open(folder)?.sync_all()?;
        }
        Ok(())
    }
}

impl Kept for KeptFile {
    type Error = std::io::Error;

    fn write(&mut self, saved: &Saved) -> std::io::Result<()> {
        self.replace_with(&saved.to_bytes())
    }
}

/// The present key of a line, in a file beside the pairing key of the device, with the mark of this pairing in front.
pub struct KeptLine {
    file: KeptFile,
    mark: [u8; KEY_BYTES],
    count: Count,
    /// Held as long as this program lives. Two programs that would seal with one line would give one number to two messages, and that opens both.
    lock: File,
}

/// A file of its own, that is empty: Windows lets nobody read a file that is locked.
const LOCK: &str = ".lock";

impl KeptLine {
    /// When your program starts: the present key of a device, and where it writes the next ones. What a device that had the same name left there
    /// does not count: the line begins. An old copy of the file is refused, since what came after it would be taken a second time.
    pub fn beside(
        key_file: &Path,
        direction: Direction,
        messages_per_key: u32,
    ) -> Result<(Saved, Self), Box<dyn Error>> {
        let key = read_key(key_file)?;
        let first = key.start(direction, messages_per_key).ok_or("no first key")?;
        let mark = key.mark().ok_or("no mark for this key")?;
        let path = line_of(key_file, direction);
        let named = |reason: &str| format!("{}: {reason}", path.display());
        let lock = open_lock(&with_ending(&path, LOCK));
        let lock = lock.map_err(|error| named(&error.to_string()))?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => named("another program is at work with this line"),
            TryLockError::Error(error) => named(&error.to_string()), // some disks know no lock
        })?;
        let count = Count::open(&path, &mark)?;
        let mut kept = Self { file: KeptFile(path), mark, count, lock };
        let saved = kept.file.read()?.map(|bytes| kept.line_of_this_pairing(&bytes)).transpose()?;
        let saved = saved.flatten().unwrap_or(first);
        let refused = |reason| format!("{}: {reason}", kept.file.0.display());
        kept.count.goes_on_from(&saved).map_err(refused)?;
        Ok((saved, kept))
    }

    /// Nothing for what a device that had the same name left.
    fn line_of_this_pairing(&self, bytes: &[u8]) -> Result<Option<Saved>, Box<dyn Error>> {
        let (mark, line) = bytes.split_at(bytes.len().min(KEY_BYTES));
        let is_of_another = mark.len() == KEY_BYTES && mark != self.mark;
        if is_of_another { Ok(None) } else { self.file.line_in(line).map(Some) }
    }
}

impl Drop for KeptLine {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant. So `beside` never has to wait.
        self.lock.unlock().ok();
    }
}

impl Kept for KeptLine {
    type Error = std::io::Error;

    fn write(&mut self, saved: &Saved) -> std::io::Result<()> {
        let bytes_of_the_line = saved.to_bytes();
        let mut bytes = Zeroizing::new(Vec::with_capacity(KEY_BYTES + bytes_of_the_line.len()));
        bytes.extend(self.mark.iter().chain(bytes_of_the_line.iter()));
        // In this order, a cut of power between the two leaves a line that is further than its count, and that is no old copy.
        self.file.replace_with(&bytes)?;
        self.count.write(saved.numbers_over())
    }
}

/// How far a line went, away from its folder, where this account keeps such things: whoever puts the folder back as it was yesterday does not take
/// this back. It is for the line that has this place: the two ends of a line, on one computer, have a count each.
struct Count {
    path: PathBuf,
    file: File,
    numbers_over: u32,
    /// The count is there twice, and each in its turn is written over: a cut of power leaves the other one.
    turn: u64,
}

const COUNT_BYTES: usize = 4 + CHECK_BYTES;
/// Behind the mark of the pairing and its check.
const COUNTS_START: usize = KEY_BYTES + CHECK_BYTES;

impl Count {
    fn open(line: &Path, mark: &[u8; KEY_BYTES]) -> Result<Self, Box<dyn Error>> {
        let folder = counts_of_this_account()?;
        make_folder(&folder).map_err(|error| {
            let advice = "This account keeps its counts there: for a service, give another folder in XDG_STATE_HOME";
            format!("{}: {error}. {advice}", folder.display())
        })?;
        let path = Self::path_in(&folder, line)
            .ok_or_else(|| format!("{}: its folder is not there", line.display()))?;
        let in_count = |error: std::io::Error| format!("{}: {error}", path.display());
        let mut written = Vec::new();
        match File::open(&path) {
            Ok(mut file) => _ = file.read_to_end(&mut written).map_err(in_count)?,
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(in_count(error).into()),
        }
        let file = open_lock(&path).map_err(in_count)?;
        let mut count = Self { path: path.clone(), file, numbers_over: 0, turn: 0 };
        match counted(&written, mark) {
            Ok(Some((numbers_over, turn))) => {
                (count.numbers_over, count.turn) = (numbers_over, turn);
            }
            Ok(None) => count.begin(mark).map_err(in_count)?,
            Err(Changed) => {
                let path = path.display();
                return Err(
                    format!("{path}: this count was changed on the disk. {A_NEW_KEY}").into()
                );
            }
        }
        Ok(count)
    }

    /// For a pairing that has no message yet.
    fn begin(&mut self, mark: &[u8; KEY_BYTES]) -> std::io::Result<()> {
        let nothing = with_a_check(&0_u32.to_be_bytes());
        self.file.set_len(0)?;
        self.file.write_all(&[&with_a_check(mark)[..], &nothing, &nothing].concat())?;
        self.file.sync_all()
    }

    /// Refuses a line that went further than this copy of it. One that is further than its count was moved here, or the power was cut just after it was
    /// written.
    fn goes_on_from(&mut self, saved: &Saved) -> Result<(), String> {
        let numbers_over = saved.numbers_over();
        if numbers_over < self.numbers_over {
            return Err(format!(
                "this is an old copy of the line, and what came since would be taken a second time. {A_NEW_KEY}. If this \
                 end only listens, and your program knows what it has by its number, remove {}: the line goes on from this copy",
                self.path.display()
            ));
        }
        self.write(numbers_over).map_err(|error| error.to_string())
    }

    fn write(&mut self, numbers_over: u32) -> std::io::Result<()> {
        if numbers_over == self.numbers_over {
            return Ok(());
        }
        let place = COUNTS_START as u64 + self.turn % 2 * COUNT_BYTES as u64;
        let written = self.file.seek(SeekFrom::Start(place)).and_then(|_| {
            self.file.write_all(&with_a_check(&numbers_over.to_be_bytes()))?;
            self.file.sync_data()
        });
        let named = |error: std::io::Error| {
            std::io::Error::new(error.kind(), format!("{}: {error}", self.path.display()))
        };
        written.map_err(named)?;
        (self.numbers_over, self.turn) = (numbers_over, self.turn + 1);
        Ok(())
    }

    /// Nothing when this account has no folder for the counts, or when the folder of the line is gone: there is no count then.
    fn path_of(line: &Path) -> Option<PathBuf> {
        Self::path_in(&counts_of_this_account().ok()?, line)
    }

    /// The name comes out of the whole path of the line: `gate` in two folders is two lines.
    fn path_in(counts: &Path, line: &Path) -> Option<PathBuf> {
        let folder = line.parent().filter(|folder| !folder.as_os_str().is_empty());
        let folder = fs::canonicalize(folder.unwrap_or(Path::new("."))).ok()?;
        let whole_path = folder.join(line.file_name()?);
        Some(counts.join(format!("{:016x}", number_of(whole_path.as_os_str().as_encoded_bytes()))))
    }
}

const A_NEW_KEY: &str = "Give this device a new key";

/// A disk has changed both counts, or the mark in front of them.
struct Changed;

/// The count of this pairing, and which of the two is the oldest. Nothing for a new file, one whose making was cut, and one of another pairing.
fn counted(written: &[u8], mark: &[u8; KEY_BYTES]) -> Result<Option<(u32, u64)>, Changed> {
    if written.len() < COUNTS_START + 2 * COUNT_BYTES {
        return Ok(None);
    }
    let (pairing, counts) = written.split_at(COUNTS_START);
    if without_its_check(pairing).ok_or(Changed)? != mark {
        return Ok(None);
    }
    let (first, second) = counts.split_at(COUNT_BYTES);
    let [first, second] = [first, second].map(|count| {
        let count = without_its_check(count)?;
        Some(u32::from_be_bytes(count.try_into().ok()?))
    });
    let last = first.max(second).ok_or(Changed)?;
    Ok(Some((last, u64::from(first > second))))
}

/// FNV-1a, the same number for the same bytes on every computer.
fn number_of(bytes: &[u8]) -> u64 {
    const START: u64 = 0xCBF2_9CE4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01B3;
    bytes.iter().fold(START, |number, byte| (number ^ u64::from(*byte)).wrapping_mul(PRIME))
}

/// Where this account remembers how far its lines went: apart from the keys, so that a copy of their folder does not bring an old count back. The tests of a
/// program leave nothing there.
pub fn counts_of_this_account() -> Result<PathBuf, String> {
    if cfg!(test) {
        return Ok(std::env::temp_dir().join(format!("line-counts-{}", std::process::id())));
    }
    let folder_in = |variable: &str| std::env::var_os(variable).map(PathBuf::from);
    let of_the_system = if cfg!(windows) {
        // Out of the folder of the account, that a backup puts back as a whole.
        let places = folder_in("PROGRAMDATA").zip(folder_in("LOCALAPPDATA"));
        let places = places.filter(|(all, own)| all.is_absolute() && own.is_absolute());
        let apart = places.zip(std::env::var("USERNAME").ok()).map(|((all, own), name)| {
            held_file::folder_apart(&all, &own.join("folder-apart"), &name)
                .map_err(|error| format!("{}: {error}", all.display()))
        });
        apart.transpose()?
    } else {
        folder_in("XDG_STATE_HOME")
    };
    counts_in(of_the_system, std::env::home_dir())
}

/// A folder of the system that is empty, or that starts from where we are, counts for nothing, as its standard says: the counts would be beside
/// the keys, and come back with them.
pub fn counts_in(of_the_system: Option<PathBuf>, home: Option<PathBuf>) -> Result<PathBuf, String> {
    let folder = of_the_system
        .filter(|folder| folder.is_absolute())
        .or_else(|| home.map(|home| home.join(".local/state")).filter(|home| home.is_absolute()));
    let folder = folder.ok_or("this account has no folder of its own to keep the counts in")?;
    Ok(folder.join("line-counts"))
}

/// Never where a link leads, that somebody would have put there: it would make a file of their choice.
fn open_lock(path: &Path) -> std::io::Result<File> {
    loop {
        let file = match fs::symlink_metadata(path) {
            Ok(there) if there.is_file() => for_us_alone().open(path),
            Ok(_) => {
                return Err(std::io::Error::other(
                    "a link, or a folder, is in the place of its lock",
                ));
            }
            Err(_) => for_us_alone().create_new(true).open(path),
        };
        match file {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {} // another program has just made it
            file => return file,
        }
    }
}

/// How a file is made that nobody else reads.
fn for_us_alone() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

/// A key that was not there. It has its name once it is whole on the disk: a program that is stopped on the way would leave an empty one, that says "there is
/// a key already", and the device would not be paired. The name that it has until then is its own: two programs that make one key do not mix them.
fn write_key(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if path.symlink_metadata().is_ok() {
        return Err(ErrorKind::AlreadyExists.into());
    }
    let digits = RandomState::new().build_hasher().finish();
    let unfinished = with_ending(path, &format!(".{digits:016x}{UNFINISHED}"));
    let written = write_new(&unfinished, bytes).and_then(|()| take_name(&unfinished, path));
    fs::remove_file(&unfinished).ok(); // it may have its name already: what matters is the first error
    written
}

/// Never in the place of another file: `fs::rename` would write over it.
fn take_name(unfinished: &Path, path: &Path) -> std::io::Result<()> {
    match fs::hard_link(unfinished, path) {
        Ok(()) => Ok(()),
        Err(_) => rename_alone(unfinished, path),
    }
}

/// For a disk that knows no second name for a file, as most USB sticks: an empty one holds the name for us, for an instant.
pub fn rename_alone(unfinished: &Path, path: &Path) -> std::io::Result<()> {
    File::create_new(path)?;
    held_file::rename(unfinished, path).inspect_err(|_| {
        fs::remove_file(path).ok(); // the empty one
    })
}

/// A file that was not there.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = for_us_alone().create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
