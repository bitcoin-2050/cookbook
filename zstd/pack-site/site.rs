//! The packed copy beside each file of a site: `style.css.zst` beside `style.css`. It takes away the copies that it made, and nothing else.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;
use std::error::Error;
use std::fs::{self, Metadata};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::new_file::{Held, NewFile, named, own_file, remove_abandoned, wait_for, with_ending};

/// The kinds of files that get smaller. A picture or a video is compressed already.
const KINDS: [&str; 10] = ["css", "html", "js", "json", "map", "mjs", "svg", "txt", "wasm", "xml"];
/// Slow to write and as fast to open: right for a file sent a thousand times. Not above 19: a browser refuses a window
/// of more than 8 MB (RFC 9659).
const PAGE_LEVEL: i32 = 19;
/// At the top of the site: the SHA-256 of each copy that we made, then its place, one a line. It tells ours from a `data.json.zst` that people
/// download.
const LIST: &str = ".pack-site";
/// A page that changed less than this ago may still be arriving, by FTP for example.
const TIME_TO_ARRIVE: Duration = Duration::from_secs(1);
/// The new copies wait in memory up to here, then are written together.
const MOST_WAITING_BYTES: usize = 16 << 20;

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub files: usize,
    pub bytes: u64,
    pub sent_bytes: u64,
    /// Written now: the others had not changed.
    pub written: usize,
    /// Their page is gone, or has become a link: the server would still have shown the old one.
    pub removed: usize,
    /// What stays as it is, and why.
    pub notes: Vec<String>,
    /// One that cannot be read does not stop the others.
    pub errors: Vec<String>,
}

/// Packs what has changed since the last time, in this folder and those under it.
pub fn pack_site(folder: &Path) -> io::Result<Report> {
    fs::metadata(folder).map_err(|error| named(folder, &error))?;
    let list = CopiesOfOurs::open(folder.join(LIST));
    let mut round = Round {
        site: folder,
        ours: list.map_err(|error| named(&folder.join(LIST), &error))?,
        still_ours: BTreeSet::new(),
        not_read: Vec::new(),
        waiting: Vec::new(),
        waiting_bytes: 0,
        report: Report::default(),
    };
    round.pack_folder(folder)?;
    round.write_waiting()?;
    round.remove_those_without_a_page();
    // A page that could not be read today still has its copy.
    if round.report.errors.is_empty() {
        round.ours.keep_only(round.still_ours)?;
    }
    Ok(round.report)
}

struct Round<'site> {
    site: &'site Path,
    ours: CopiesOfOurs,
    still_ours: BTreeSet<Copy>,
    /// The files and the folders that gave an error.
    not_read: Vec<PathBuf>,
    waiting: Vec<NewCopy>,
    waiting_bytes: usize,
    report: Report,
}

struct NewCopy {
    path: PathBuf,
    /// Of the page.
    metadata: Metadata,
    packed: Vec<u8>,
}

impl Round<'_> {
    fn pack_folder(&mut self, folder: &Path) -> io::Result<()> {
        remove_abandoned(folder)?;
        for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
            let entry = entry.map_err(|error| named(folder, &error))?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            let done = if kind.is_dir() {
                self.pack_folder(&path).map_err(Box::from)
            } else if kind.is_file() {
                self.pack_or_clean(&path)
                    .map_err(|error| format!("{}: {error}", path.display()).into())
            } else {
                Ok(()) // a link: what it shows goes out as it is
            };
            if let Err(error) = done {
                let error: Box<dyn Error> = error;
                self.report.errors.push(error.to_string());
                self.not_read.push(path);
            }
        }
        Ok(())
    }

    fn pack_or_clean(&mut self, path: &Path) -> Result<(), Box<dyn Error>> {
        if is_of_a_site(path) {
            return self.pack(path);
        }
        // Itself, and not what a link leads to: the page may have become one, and this copy is that of the old page.
        let is_a_file = |page: PathBuf| fs::symlink_metadata(page).is_ok_and(|page| page.is_file());
        if page_of(path).is_none_or(is_a_file) {
            return Ok(());
        }
        if self.ours.has(&fs::read(path)?) {
            fs::remove_file(path)?;
            self.report.removed += 1;
        } else {
            self.report.notes.push(format!("{}: not made here, it stays", path.display()));
        }
        Ok(())
    }

    fn pack(&mut self, page: &Path) -> Result<(), Box<dyn Error>> {
        let packed_path = with_ending(page, ".zst");
        let (metadata, content, is_whole) = read_page(page)?;
        let copy = match fs::read(&packed_path) {
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            copy => Some(copy?),
        };
        let is_ours = copy.as_ref().is_none_or(|copy| self.ours.has(copy));
        self.report.files += 1;
        self.report.bytes += content.len() as u64;

        // The content, and not the date: a page may change and keep its date, when a program publishes the site.
        if let Some(copy) = copy.filter(|copy| opens_to(copy, &content)) {
            self.report.sent_bytes += copy.len() as u64;
            if is_ours {
                self.still_ours.insert(self.copy_at(&packed_path, &copy));
            }
            return Ok(());
        }
        if !is_ours {
            let name = packed_path.file_name().unwrap_or_default().display();
            return Err(format!(
                "{name} is not a copy of it, and was not made here. Give one of them another name"
            )
            .into());
        }

        let is_told_right = is_binary(page) || str::from_utf8(&content).is_ok();
        if !is_told_right {
            self.report
                .notes
                .push(format!("{}: not in UTF-8, it is sent as it is", page.display()));
        }
        if !is_whole {
            let until = "it is still arriving, and is sent as it is until the next round";
            self.report.notes.push(format!("{}: {until}", page.display()));
        }
        let options = EncoderOptions::new(CompressionLevel::new(PAGE_LEVEL)?);
        let packed = (is_told_right && is_whole).then(|| compress(&content, &options));
        let Some(packed) = packed.filter(|packed| packed.len() < content.len()) else {
            self.report.sent_bytes += content.len() as u64;
            return match fs::remove_file(&packed_path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
                _ => Ok(()),
            };
        };
        self.waiting_bytes += packed.len();
        self.waiting.push(NewCopy { path: packed_path, metadata, packed });
        if self.waiting_bytes >= MOST_WAITING_BYTES {
            self.write_waiting()?;
        }
        Ok(())
    }

    fn write_waiting(&mut self) -> io::Result<()> {
        // Known as ours before they have their names: a power cut leaves no copy that we would not know.
        let waiting = std::mem::take(&mut self.waiting);
        let new: Vec<Copy> =
            waiting.iter().map(|copy| self.copy_at(&copy.path, &copy.packed)).collect();
        self.ours.add(new.clone())?;
        self.waiting_bytes = 0;
        for (new, ours) in waiting.iter().zip(new) {
            if let Err(error) = new.write() {
                self.report.errors.push(error.to_string());
                continue;
            }
            self.still_ours.insert(ours);
            self.report.written += 1;
            self.report.sent_bytes += new.packed.len() as u64;
        }
        Ok(())
    }

    /// Our copies that show an old page: a folder has become a link, and we do not go in, or the disk was full, and the new copy was not written.
    fn remove_those_without_a_page(&mut self) {
        let present: BTreeSet<&str> =
            self.still_ours.iter().map(|copy| copy.place.as_str()).collect();
        for Copy { place, .. } in &self.ours.copies {
            let path = self.site.join(place);
            let is_in_doubt = self.not_read.iter().any(|not_read| {
                path.starts_with(not_read) || path == with_ending(not_read, ".zst")
            });
            // Whoever may write in the site may write in our list: it never leads us to any other file.
            let is_of_the_site = page_of(&path).is_some() && !place.contains("..");
            if present.contains(place.as_str()) || is_in_doubt || !is_of_the_site {
                continue;
            }
            if fs::read(&path).is_ok_and(|copy| self.ours.has(&copy)) {
                match fs::remove_file(&path) {
                    Ok(()) => self.report.removed += 1,
                    Err(error) => self.report.errors.push(named(&path, &error).to_string()),
                }
            }
        }
    }

    fn copy_at(&self, path: &Path, packed: &[u8]) -> Copy {
        let place = path.strip_prefix(self.site).unwrap_or(path);
        Copy { hash: hash_of(packed), place: place.to_string_lossy().into_owned() }
    }
}

/// A page, and whether it is whole: half a page that was packed would be shown until the next round. After a publication, the first page alone waits here:
/// the others are older by then.
fn read_page(page: &Path) -> io::Result<(Metadata, Vec<u8>, bool)> {
    let before = fs::metadata(page)?;
    let age = before.modified()?.elapsed().unwrap_or(TIME_TO_ARRIVE); // a date in the future says nothing
    thread::sleep(TIME_TO_ARRIVE.saturating_sub(age));
    let content = fs::read(page)?;
    let after = fs::metadata(page)?;
    let is_whole = after.len() == before.len() && after.modified()? == before.modified()?;
    Ok((after, content, is_whole))
}

impl NewCopy {
    /// Beside, then in its place: a visitor never gets half a file. Who may read the page may read its copy.
    fn write(&self) -> io::Result<()> {
        let mut file = NewFile::again(&self.path, &self.metadata)?;
        file.write_all(&self.packed)?;
        file.file().set_modified(self.metadata.modified()?)?;
        file.replace_soon()
    }
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Copy {
    hash: String,
    /// From the top of the site.
    place: String,
}

impl Copy {
    fn in_line(line: &str) -> Option<Self> {
        let (hash, place) = line.split_once(' ')?;
        Some(Self { hash: hash.to_owned(), place: place.to_owned() })
    }
}

/// The copies that we made. Another round, in the same folder, waits for its turn.
struct CopiesOfOurs {
    list: PathBuf,
    copies: BTreeSet<Copy>,
    _turn: Held,
}

impl CopiesOfOurs {
    fn open(list: PathBuf) -> io::Result<Self> {
        let turn = wait_for(&with_ending(&list, ".lock"))?;
        let text = match own_file(&list)? {
            Some(_) => fs::read_to_string(&list)?,
            None => String::new(),
        };
        let copies = text.lines().filter_map(Copy::in_line).collect();
        Ok(Self { list, copies, _turn: turn })
    }

    /// Wherever it is now: a folder may have another name since.
    fn has(&self, copy: &[u8]) -> bool {
        let first = Copy { hash: hash_of(copy), place: String::new() };
        self.copies.range(&first..).next().is_some_and(|known| known.hash == first.hash)
    }

    /// They are on the disk when it comes back.
    fn add(&mut self, copies: Vec<Copy>) -> io::Result<()> {
        if copies.is_empty() {
            return Ok(());
        }
        self.copies.extend(copies);
        self.write()
    }

    /// Forgets the copies that are gone.
    fn keep_only(mut self, copies: BTreeSet<Copy>) -> io::Result<()> {
        if self.copies == copies {
            return Ok(());
        }
        self.copies = copies;
        self.write()
    }

    /// The list of before stays until the new one is whole: without it, we would not know our own copies.
    fn write(&self) -> io::Result<()> {
        let mut list = NewFile::in_place_of(&self.list)?;
        list.write_all(text_of(&self.copies).as_bytes())?;
        list.replace()
    }
}

fn text_of<'copy>(copies: impl IntoIterator<Item = &'copy Copy>) -> String {
    copies.into_iter().map(|Copy { hash, place }| format!("{hash} {place}\n")).collect()
}

fn hash_of(copy: &[u8]) -> String {
    hex::encode(&Sha256::digest(copy))
}

fn opens_to(copy: &[u8], content: &[u8]) -> bool {
    let limits = DecoderLimits::for_output(content.len() as u64);
    decompress(copy, &limits, None).is_ok_and(|opened| opened == content)
}

fn is_of_a_site(path: &Path) -> bool {
    path.extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| KINDS.contains(&ending))
}

/// `style.css` for `style.css.zst`, and nothing for any other file.
fn page_of(copy: &Path) -> Option<PathBuf> {
    let page = copy.extension().filter(|ending| *ending == "zst").map(|_| copy.with_extension(""));
    page.filter(|page| is_of_a_site(page))
}

/// The others are texts, that the server says to be in UTF-8.
fn is_binary(page: &Path) -> bool {
    page.extension().is_some_and(|ending| ending == "wasm")
}
