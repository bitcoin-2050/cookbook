//! A register of deeds for a hundred years. Each deposit makes a signed page that holds one line for all its acts, and the seal of the page
//! before. Each act can leave with a certified copy, a small text that is checked without the register and without the office.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::hex;
use bitcoin2050_shrincs::SecretKey;
use sha2::{Digest as _, Sha512};

use crate::batch::{MerkleRoot, Proof, Sealed};
use crate::files::{Readers, named, read_small, write_new};
use crate::signed_pages::{Binder, Page, each_page, last_number, page_file, read_page};

const RECEIVED: &str = "received ";
const ACTS: &str = "acts ";
const LINE: &str = "line ";
const COPY_TITLE: &str = "a certified copy of a register, version 1";
/// A page of the register, in hexadecimal, and thirty lines of proof.
const MOST_COPY_BYTES: usize = 64 << 10;
const MOST_LIST_BYTES: usize = 256 << 20;
const PIECE_BYTES: usize = 1 << 16;

/// What a page says of a deposit. It is short: a copy takes it whole, with its signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deposit {
    /// `2027-03-12`, by the clock of the office.
    pub day: String,
    pub acts: usize,
    /// One line for all the acts: change one, and it is another line.
    pub line: MerkleRoot,
}

impl Deposit {
    fn text(&self) -> String {
        format!("{RECEIVED}{}\n{ACTS}{}\n{LINE}{}\n", self.day, self.acts, self.line)
    }

    fn read(page: &Page) -> Result<Self, String> {
        let text = String::from_utf8_lossy(&page.body);
        let mut lines = text.lines();
        let mut value = |field: &str| lines.next().and_then(|line| line.strip_prefix(field));
        let deposit = (|| {
            Some(Self {
                day: value(RECEIVED)?.to_owned(),
                acts: value(ACTS)?.parse().ok()?,
                line: value(LINE)?.parse().ok()?,
            })
        })();
        deposit.ok_or_else(|| "this page is no deposit".to_owned())
    }
}

/// The register of an office. The acts are in it, beside the pages.
pub struct Register {
    folder: PathBuf,
    office: String,
}

impl Register {
    pub fn at(folder: &Path, office: &str) -> Self {
        Self { folder: folder.to_owned(), office: office.to_owned() }
    }

    fn acts_of(&self, page: u64) -> PathBuf {
        self.folder.join(format!("{page:06}.acts"))
    }

    /// The name and the salt of each act: enough to certify one later. The salts are for the office alone.
    fn list_of(&self, page: u64) -> PathBuf {
        self.folder.join(format!("{page:06}.list"))
    }

    /// Takes the acts of a folder, and gives the number of their page. The page comes last: before it, a power cut leaves no deposit.
    pub fn add(&self, acts: &Path, day: &str, key: &SecretKey) -> Result<(u64, Deposit), String> {
        let mut binder = Binder::open(&self.folder, &self.office)?;
        let page = binder.count() + 1;
        let (own, list) = (self.acts_of(page), self.list_of(page));
        // What a deposit that was cut has left: no page speaks of it.
        for path in [&own, &list] {
            let removed =
                if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
            match removed {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(named(path, &error));
                }
                _ => {}
            }
        }
        copy_folder(acts, &own)?;
        // What is sealed is what the register has on its disk, and not what the folder had.
        let sealed = Sealed::of_folder(&own).map_err(|error| error.to_string())?;
        write_new(&list, Readers::OwnerOnly, |file| file.write_all(sealed.to_string().as_bytes()))?;
        let deposit =
            Deposit { day: day.to_owned(), acts: sealed.file_count(), line: sealed.line() };
        binder.add(deposit.text().as_bytes(), key)?;
        Ok((page, deposit))
    }

    fn sealed(&self, page: u64) -> Result<(Sealed, Vec<String>), String> {
        let path = self.list_of(page);
        let text = String::from_utf8_lossy(&read_small(&path, MOST_LIST_BYTES)?).into_owned();
        let sealed = Sealed::from_text(&text).map_err(|why| named(&path, &why))?;
        // The line of the page, then a salt, a hash and a name for each act, then the sum of these lines.
        let rows = text.lines().skip(1).take(sealed.file_count());
        let names = rows.filter_map(|row| row.splitn(3, ' ').nth(2).map(str::to_owned));
        Ok((sealed, names.collect()))
    }

    pub fn deposit(&self, page: u64, public_key: &[u8]) -> Result<Deposit, String> {
        Deposit::read(&read_page(&self.folder, page, &self.office, public_key)?)
    }

    /// The certified copy of an act: the page as it was signed, and the way from this act to the line of the page.
    pub fn certify(&self, page: u64, act: &str) -> Result<String, String> {
        let proof = self.sealed(page)?.0.prove(act)?;
        let signed = read_small(&page_file(&self.folder, page), MOST_COPY_BYTES)?;
        Ok(format!("{COPY_TITLE}\n{}\n{proof}", hex::encode(&signed)))
    }

    /// Reads everything again: each page, its list, and each act. One line for each thing that is not as it was.
    pub fn inspect(&self, public_key: &[u8]) -> Result<(u64, Vec<String>), String> {
        let (mut acts, mut faults) = (0, Vec::new());
        each_page(&self.folder, &self.office, public_key, |number, page| {
            let checked = page.and_then(|page| self.check_deposit(number, &Deposit::read(&page)?));
            match checked {
                Ok((count, bad)) => {
                    acts += count;
                    faults.extend(bad.iter().map(|why| format!("page {number}: {why}")));
                }
                Err(why) => faults.push(format!("page {number}: {why}")),
            }
        })?;
        Ok((acts, faults))
    }

    fn check_deposit(&self, page: u64, deposit: &Deposit) -> Result<(u64, Vec<String>), String> {
        let (sealed, names) = self.sealed(page)?;
        if sealed.line() != deposit.line || names.len() != deposit.acts {
            return Err("its list is not the one that was signed".to_owned());
        }
        let (mut good, mut bad) = (0, Vec::new());
        for name in names {
            let act = self.acts_of(page).join(&name);
            match sealed.prove(&name)?.is_right(&act, &deposit.line) {
                Ok(true) => good += 1,
                Ok(false) => bad.push(format!("{name} is not the act that was received")),
                Err(why) => bad.push(why.to_string()),
            }
        }
        Ok((good, bad))
    }

    /// The day when SHA-256 grows old: one number for every page, every list and every act up to this page, by another hash, SHA-512. Have it
    /// published while the first one still holds, and what is old stays proved by the new one.
    pub fn renewal(&self, up_to: u64) -> Result<String, String> {
        if up_to == 0 || up_to > last_number(&self.folder)? {
            return Err(format!("the register has no page {up_to}"));
        }
        let mut hasher = Sha512::new();
        for page in 1..=up_to {
            let (_, names) = self.sealed(page)?;
            add_file(&mut hasher, &page_file(&self.folder, page), "page")?;
            add_file(&mut hasher, &self.list_of(page), "list")?;
            for name in names {
                add_file(&mut hasher, &self.acts_of(page).join(&name), &name)?;
            }
        }
        Ok(hex::encode(&hasher.finalize()))
    }
}

/// The name, the length, then the content: two files never pass for one.
fn add_file(hasher: &mut Sha512, path: &Path, name: &str) -> Result<(), String> {
    let mut add = || -> io::Result<()> {
        let file = fs::File::open(path)?;
        let length = file.metadata()?.len();
        hasher.update(format!("{name}\n{length}\n"));
        let mut content = BufReader::with_capacity(PIECE_BYTES, file).take(length);
        let mut piece = vec![0; PIECE_BYTES];
        loop {
            match content.read(&mut piece)? {
                0 => return Ok(()),
                count => hasher.update(&piece[..count]),
            }
        }
    };
    add().map_err(|error| named(path, &error))
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|error| named(to, &error))?;
    for entry in fs::read_dir(from).map_err(|error| named(from, &error))? {
        let path = entry.map_err(|error| named(from, &error))?.path();
        let Some(name) = path.file_name() else { continue };
        let target = to.join(name);
        if path.is_dir() {
            copy_folder(&path, &target)?;
            continue;
        }
        copy_for_good(&path, &target).map_err(|error| named(&path, &error))?;
    }
    Ok(())
}

/// With the rights of the act, down to the disk. All through one open file: Windows brings to the disk only what is open for writing, and an act
/// may be read-only.
fn copy_for_good(act: &Path, target: &Path) -> io::Result<()> {
    let mut act = fs::File::open(act)?;
    let rights = act.metadata()?.permissions();
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(rights.mode());
    }
    let mut copy = options.open(target)?;
    io::copy(&mut act, &mut copy)?;
    copy.set_permissions(rights)?;
    copy.sync_all()
}

/// What a certified copy proves of the act that comes with it.
#[derive(Debug, PartialEq, Eq)]
pub struct Certified {
    pub day: String,
    pub page: u64,
    /// `2 of 3`.
    pub place: String,
}

/// Checks an act with its copy and the public key of the office: no register, no network, nobody to ask.
pub fn verify(
    act: &Path,
    copy: &str,
    office: &str,
    public_key: &[u8],
) -> Result<Certified, String> {
    let mut parts = copy.splitn(3, '\n').map(str::trim_end);
    let (Some(COPY_TITLE), Some(page), Some(proof)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err("this is no certified copy".to_owned());
    };
    let page = hex::decode(page).map_err(|_| "this copy is damaged")?;
    let page =
        Page::from_bytes(&page, office, public_key).map_err(|why| format!("its page: {why}"))?;
    let deposit = Deposit::read(&page)?;
    let proof = Proof::from_text(proof)?;
    if !proof.is_right(act, &deposit.line).map_err(|error| error.to_string())? {
        return Err("this is not the act of this copy, as it was received".to_owned());
    }
    Ok(Certified { day: deposit.day, page: page.number, place: proof.place() })
}
