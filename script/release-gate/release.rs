//! What people sign: a file, the project that it is for, and its number. And the last number that went out.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::{
    FxmssStructure, KeyError, PublicKey, SecretKey, Sha256Engine, TreeShape, generate_keys,
    sign_stateless, verify, wipe,
};

use crate::given_files::open_file;
use crate::new_file::{NewFile, remove_abandoned};

use crate::held_file;

/// What these signatures are for, so that nothing else that these keys sign is taken for a release. Write your own.
const PURPOSE: &[u8] = b"release-gate v2";
const PIECE_BYTES: usize = 1 << 16;
const SEED_BYTES: usize = 48;
const SECRET_KEY_BYTES: usize = 82;
/// Above the size of any signature, which `verify` knows.
const MOST_SIGNATURE_BYTES: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub project: String,
    /// It goes up: a release that went out cannot be replaced by an older one.
    pub number: u64,
    pub sha256: [u8; 32],
}

impl Release {
    pub fn of_file(file: &str, project: &str, number: &str) -> Result<Self, String> {
        Self::new(project, number, sha256_of(file)?)
    }

    pub fn new(project: &str, number: &str, sha256: [u8; 32]) -> Result<Self, String> {
        let number = number.parse().map_err(|_| format!("{number}: give a number, such as 12"))?;
        if project.is_empty() || project.contains(char::is_whitespace) {
            return Err(format!("{project:?}: give the project one word"));
        }
        Ok(Self { project: project.to_owned(), number, sha256 })
    }

    /// As `Display` writes it. Nothing for a line that is not a release.
    fn of_line(line: &str) -> Option<Self> {
        let mut words = line.split(' ');
        let (project, number, sha256) = (words.next()?, words.next()?, words.next()?);
        let sha256 = hex::decode(sha256).ok()?.try_into().ok()?;
        let release = Self { project: project.to_owned(), number: number.parse().ok()?, sha256 };
        (release.to_string() == line).then_some(release)
    }

    pub fn sign(&self, secret_key: &SecretKey) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut fresh = [0; 16];
        getrandom::fill(&mut fresh)?;
        let signature =
            sign_stateless(self.to_string().as_bytes(), PURPOSE, secret_key, Some(&fresh))?;
        Ok(signature.as_bytes().to_vec())
    }

    pub fn is_signed_by(&self, public_key: &PublicKey, signature: &[u8]) -> bool {
        verify(self.to_string().as_bytes(), signature, PURPOSE, &public_key.to_bytes()).is_ok()
    }
}

/// The letters of `sha256sum`: who signs compares them first with the others.
pub fn sha256_of(file: &str) -> Result<[u8; 32], String> {
    let sha256 = open_file(Path::new(file)).and_then(|file| copy_and_hash(file, io::sink()));
    sha256.map_err(|error| format!("{file}: {error}"))
}

/// Piece by piece: the file may be larger than the memory.
fn copy_and_hash(mut file: File, mut copy: impl Write) -> io::Result<[u8; 32]> {
    let mut sha256 = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let size_bytes = file.read(&mut piece)?;
        if size_bytes == 0 {
            return Ok(sha256.finalize());
        }
        sha256.update(&piece[..size_bytes]);
        copy.write_all(&piece[..size_bytes])?;
    }
}

/// The very bytes that are judged, in a folder where nobody else writes: between the "yes" and the command that publishes, somebody could change
/// the file that they come from. Until `keep` it has a name that no other deployment has: one that is refused never takes the place of one that
/// is judged at the same moment. Without `keep`, nothing is left of it.
pub struct Copy(NewFile);

impl Copy {
    /// Copies the file, and gives the SHA-256 of what was copied.
    pub fn of(file: &str, path: &Path) -> Result<(Self, [u8; 32]), String> {
        let source = open_file(Path::new(file)).map_err(|error| format!("{file}: {error}"))?;
        let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
        let begun = remove_abandoned(folder.unwrap_or(Path::new("."))) // what a power cut left
            .and_then(|()| NewFile::in_place_of(path));
        let mut copy = begun.map_err(|error| error.to_string())?;
        let sha256 =
            copy_and_hash(source, &mut copy).map_err(|error| format!("{file}: {error}"))?;
        Ok((Self(copy), sha256))
    }

    /// Takes the place of the copy of the last release.
    pub fn keep(self) -> Result<(), String> {
        self.0.replace().map_err(|error| error.to_string())
    }
}

/// What this file holds, if it may be a signature. Whoever asks for a "yes" writes this file, and may put anything there.
pub fn read_signature(file: &str) -> io::Result<Vec<u8>> {
    let mut signature = Vec::new();
    open_file(Path::new(file))?.take(MOST_SIGNATURE_BYTES).read_to_end(&mut signature)?;
    Ok(signature)
}

/// A new file in the place of what a power cut left, or of a link that somebody put there: it is never followed.
fn create_again(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => File::create_new(path),
    }
}

/// `my-shop 12 1f3a…`: the line that everybody signs, and that the gate remembers.
impl std::fmt::Display for Release {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {} {}", self.project, self.number, hex::encode(&self.sha256))
    }
}

/// The first line of the file, so that one that is empty, or cut, is not taken for a new one.
const FIRST_LINE: &str = "# the last release of each project";

/// How the last line starts: the SHA-256 of those before it comes after. A number that the disk has changed, or a line that is gone, would let an old
/// release pass, or an order be obeyed twice.
const LAST_LINE: &str = "# their sha256 ";

/// Written beside it once it is made.
const MARK: &[u8] = b"released.txt was made: if it is gone, put a copy back\n";

/// Whether the very release that went out last may go out again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondTime {
    /// A program: its deployment was cut perhaps, and the same bytes do no harm.
    Allowed,
    /// An order: it would be obeyed twice.
    Refused,
}

/// The last release of each project, one a line. It is held until this goes: two deployments take their turn.
pub struct Released {
    path: PathBuf,
    last: Vec<Release>,
    held: File,
}

impl Released {
    /// A file that is damaged, or gone, is an error: without it, an old release would pass for the first one. The file beside it says
    /// whether there was one, so a first time that was cut starts again by itself.
    pub fn open(path: &Path) -> Result<Self, String> {
        let beside = with_ending(path, ".lock");
        let in_beside = |error| format!("{}: {error}", beside.display());
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        let mut held = open_ours(&beside, &options).map_err(in_beside)?;
        held.lock().map_err(in_beside)?;
        let mut mark = Vec::new();
        held.read_to_end(&mut mark).map_err(in_beside)?;

        let mut released = Self { path: path.to_path_buf(), last: Vec::new(), held };
        match fs::read_to_string(path) {
            Err(error) if error.kind() == ErrorKind::NotFound && mark.is_empty() => {
                released.write()?;
            }
            read => {
                let put_back = |why| {
                    let path = path.display();
                    format!("{path}: {why}. Put its last copy back: it says what went out")
                };
                let text = read.map_err(|error| put_back(error.to_string()))?;
                let last = releases_in(&text);
                released.last = last.ok_or_else(|| put_back("it is damaged".to_owned()))?;
            }
        }
        // Nothing goes out before this mark is on the disk: from here on, the file must be there.
        if mark.is_empty() {
            let marked = released.held.write_all(MARK).and_then(|()| released.held.sync_all());
            marked.map_err(in_beside)?;
        }
        Ok(released)
    }

    /// Nothing when this release may follow.
    pub fn refusal_of(&self, release: &Release, second_time: SecondTime) -> Option<String> {
        let last = self.last.iter().find(|last| last.project == release.project)?;
        let is_allowed_again = last == release && second_time == SecondTime::Allowed;
        (release.number <= last.number && !is_allowed_again).then(|| {
            format!("{} {} went out already: sign a larger number", last.project, last.number)
        })
    }

    /// Written on the disk before the release goes out.
    pub fn remember(&mut self, release: &Release) -> Result<(), String> {
        self.last.retain(|last| last.project != release.project);
        self.last.push(release.clone());
        self.write()
    }

    fn write(&self) -> Result<(), String> {
        let releases: String = self.last.iter().map(|release| format!("{release}\n")).collect();
        let lines = format!("{FIRST_LINE}\n{releases}");
        let unfinished = with_ending(&self.path, ".unfinished");
        let written = create_again(&unfinished).and_then(|mut file| {
            write!(file, "{lines}{}", last_line_after(&lines))?;
            file.sync_all()?;
            held_file::rename(&unfinished, &self.path)?;
            sync_folder_of(&self.path)
        });
        written.map_err(|error| format!("{}: {error}", self.path.display()))
    }
}

/// Opens a file of ours, or makes it. Everybody knows its name: somebody may put a link there, and we would write in a file of their choice.
fn open_ours(path: &Path, options: &OpenOptions) -> io::Result<File> {
    match options.clone().create_new(true).open(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if path.is_symlink() {
                return Err(io::Error::other("a link is in the place of this file"));
            }
            options.open(path)
        }
        new => new,
    }
}

fn last_line_after(lines: &str) -> String {
    format!("{LAST_LINE}{}\n", hex::encode(&Sha256::digest(lines.as_bytes())))
}

/// Nothing for a file that is not whole, or not as it was written.
fn releases_in(text: &str) -> Option<Vec<Release>> {
    let (text, last_line) = text.split_at(text.rfind(LAST_LINE)?);
    if last_line != last_line_after(text) {
        return None;
    }
    let mut lines = text.lines();
    let is_ours = lines.next() == Some(FIRST_LINE);
    let releases: Option<Vec<Release>> = lines.map(Release::of_line).collect();
    releases.filter(|_| is_ours)
}

/// A name is on the disk once its folder is. Windows does it by itself.
fn sync_folder_of(path: &Path) -> io::Result<()> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    if cfg!(unix) { File::open(folder.unwrap_or(Path::new(".")))?.sync_all() } else { Ok(()) }
}

/// Makes `<name>.secret`, for its owner alone, and `<name>.public`. Neither is ever written over. Stopped between the two, it makes the second
/// one from the first when it is asked again.
pub fn make_key(name: &str) -> Result<(), Box<dyn Error>> {
    let (secret, public) = (format!("{name}.secret"), format!("{name}.public"));
    if Path::new(&public).exists() {
        return Err(there_already(&public).into());
    }
    let key = if Path::new(&secret).exists() {
        let advice = "if it was cut while it was written, delete it and ask again";
        read_secret_key(&secret).map_err(|error| format!("{error}: {advice}"))?
    } else {
        make_secret_key(&secret)?
    };
    Ok(write_new(&public, &key.public_key().to_bytes())?)
}

fn make_secret_key(file: &str) -> Result<SecretKey, Box<dyn Error>> {
    let mut seed = [0; SEED_BYTES];
    getrandom::fill(&mut seed)?;
    let key = generate_keys(&seed, structure_of_keys()?);
    wipe(&mut seed);
    let mut secret = [0; SECRET_KEY_BYTES];
    key.write_to(&mut secret);
    let kept = write_whole(NewFile::create_private(Path::new(file)), file, &secret);
    wipe(&mut secret);
    kept?;
    Ok(key)
}

/// The shape counts for the short signatures alone, which need a state. None is made here.
fn structure_of_keys() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, 255)
}

/// Who reads the key of somebody signs in their name: two people out of three are then one. Windows gives a file the rights of its folder.
#[cfg_attr(not(unix), allow(clippy::unnecessary_wraps, reason = "nothing is refused there"))]
fn refuse_if_others_read(file: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        const THE_OTHERS: u32 = 0o077;
        let metadata = fs::metadata(file).map_err(|error| format!("{file}: {error}"))?;
        if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & THE_OTHERS != 0 {
            return Err(format!("{file}: others can read this key: chmod 600 {file}"));
        }
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

pub fn read_secret_key(file: &str) -> Result<SecretKey, String> {
    refuse_if_others_read(file)?;
    let mut secret = fs::read(file).map_err(|error| format!("{file}: {error}"))?;
    let secret_key = SecretKey::from_bytes(&secret);
    wipe(&mut secret);
    let secret_key = secret_key.map_err(|error| format!("{file}: {error}"))?;
    // One bit changed in the file can say another structure, that would take hours to check.
    let structure = structure_of_keys().map_err(|error| error.to_string())?;
    if !secret_key.is_consistent_with(structure, Sha256Engine::fastest()) {
        return Err(format!("{file}: this key is damaged"));
    }
    Ok(secret_key)
}

pub fn read_public_key(path: &Path) -> Result<PublicKey, String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    PublicKey::from_bytes(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// Never over another file, and whole or not at all.
pub fn write_new(file: &str, content: &[u8]) -> Result<(), String> {
    write_whole(NewFile::create(Path::new(file)), file, content)
}

fn write_whole(new_file: io::Result<NewFile>, file: &str, content: &[u8]) -> Result<(), String> {
    let written = new_file.and_then(|mut new_file| {
        new_file.write_all(content)?;
        new_file.keep()
    });
    written.map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => there_already(file),
        _ => error.to_string(),
    })
}

fn there_already(file: &str) -> String {
    format!("{file}: it is there already")
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
}
