//! Updates of a device: `pack` is for the maker, `install`, `check` and `look` for the device.
//!
//! An update is a header of 60 bytes, its signature, then the image. The header says the model, the version, when the next one comes at the latest, and the
//! length and the SHA-256 of the image: signed, it stands for the whole update. The device keeps the header and its signature: they tell for years whether the
//! image is still the one that was signed.

#![allow(dead_code, reason = "the maker packs, and the device installs")]

use std::error::Error;
use std::fmt::Display;
use std::fs::{self, File, TryLockError};
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::files::{
    Readers, Source, copy_and_hash, create_again, hash_of, named, open_lock, replace,
    sync_folder_of, with_ending, write_new,
};
use crate::kept::{keep_twice, read_kept};
use crate::keys::SIGNATURE_BYTES;

use crate::held_file;

/// Ties a signature to the updates of this product. Write your own.
const CONTEXT: &[u8] = b"update of my-device v1";
/// The first bytes of an update, so that another file is told at once.
const MAGIC: [u8; 4] = *b"MYDV";
pub const HEADER_BYTES: usize = 4 + 4 + 4 + 8 + 8 + 32;
/// A device never goes back to a lower version, so one typed by mistake uses up all those before it. The devices take more: raise this if you ever
/// get there.
const LARGEST_VERSION: u32 = 1_000_000_000;
pub const SECONDS_IN_A_DAY: u64 = 24 * 3600;
/// Two numbers of 31 digits at most, the header and its signature in hexadecimal, a SHA-256, and the spaces between them.
const MOST_VERSION_BYTES: usize = 31 + 2 * (HEADER_BYTES + SIGNATURE_BYTES) + 64 + 3;
/// A file that is refused for longer is not on its way: the error comes.
const LONGEST_REFUSAL: Duration = Duration::from_secs(1);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(10);
const DAMAGED_TWICE: &str = "it is damaged, and so is version.copy: this device no longer knows which updates are old. Look at it, remove both files, and install the last update";

/// What the maker says of an image. They promise another one before `next_by`, in seconds since 1970, even if nothing has changed: a device that
/// sees nothing come knows that somebody keeps it from its updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Release {
    /// Which of your products it is for. They may share the key and the words of `CONTEXT`: one never takes the update of another.
    pub model: u32,
    pub version: u32,
    pub next_by: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub release: Release,
    pub image_bytes: u64,
    pub image_sha256: [u8; 32],
}

/// What the device keeps of an update, beside the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    header: Header,
    signature: Vec<u8>,
}

/// The maker signs an image, and writes the update in a new file.
pub fn pack(
    secret_key: &SecretKey,
    image: &Path,
    release: Release,
    update: &Path,
) -> Result<(), Box<dyn Error>> {
    if release.version > LARGEST_VERSION {
        let (version, why) = (release.version, "after such a slip, no other update could follow");
        return Err(
            format!("version {version} is too far: {why}. Take {LARGEST_VERSION} at most").into()
        );
    }
    let (image_bytes, image_sha256) = hash_of(image)?;
    let header = Header { release, image_bytes, image_sha256 }.to_bytes();
    let signature = sign_stateless(&header, CONTEXT, secret_key, None)?;
    let mut content = Source::open(image)?;
    write_new(update, Readers::Everybody, |file| {
        file.write_all(&header)?;
        file.write_all(signature.as_bytes())?;
        let (_, written_sha256) = copy_and_hash(&mut content, file)?;
        if written_sha256 != image_sha256 {
            return Err(io::Error::other("the image changed while it was packed"));
        }
        Ok(())
    })
    .map_err(|error| content.failure_or(error))?;
    Ok(())
}

/// The device installs the update in its folder, and says the version. Whatever goes wrong, it keeps the one that it has. The update that is installed
/// already is taken again when its image was damaged.
pub fn install(public_key: &[u8], update: &Path, device: &Device) -> Result<u32, Box<dyn Error>> {
    let mut content = Source::open(update)?;
    let update_bytes = content.size_bytes()?;
    let mut file = BufReader::new(&mut content);
    let mut start = [0; HEADER_BYTES + SIGNATURE_BYTES];
    file.read_exact(&mut start).map_err(|_| named(update, &"this is not a whole update"))?;
    let (header, signature) = start.split_at(HEADER_BYTES);

    // Nothing of the update is believed before this line.
    verify(header, signature, CONTEXT, public_key)
        .map_err(|error| named(update, &error.explanation()))?;
    let header = Header::read_from(header).map_err(|error| named(update, &error))?;
    device.refuse_another_model(header.release.model).map_err(|why| named(update, &why))?;
    let expected_bytes = header.image_bytes.saturating_add(start.len() as u64);
    if update_bytes < expected_bytes {
        let why = format!("{update_bytes} bytes of {expected_bytes}: it was cut on its way");
        return Err(named(update, &why).into());
    }
    if update_bytes > expected_bytes {
        return Err(named(update, &"something was added at its end").into());
    }

    // Held until the end: two updates at once would write in the same file.
    let _lock = device.lock()?;
    let version = header.release.version;
    if let Some(installed) = device.settled()? {
        let is_newer = version > installed.header.release.version;
        let mends = !is_newer && header == installed.header && !device.has_image_of(&header)?;
        if !is_newer && !mends {
            let installed = installed.header.release.version;
            let why =
                format!("version {version} is not newer than {installed}, which is installed");
            return Err(named(update, &why).into());
        }
    }
    // The image and its version are two files, and the power may go between them. So the header comes first: it says which image has this version.
    let signed = Signed { signature: signature.to_vec(), header };
    replace(&device.coming_file(), Readers::Everybody, &signed.to_bytes())
        .map_err(|error| named(&device.coming_file(), &error))?;
    if device.has_image_of(&signed.header)? {
        // Signed again, to say that nobody keeps the updates away: it takes no room on the disk.
        fs::remove_file(device.unfinished_image()).ok(); // of an install that was cut
    } else {
        let mut image = file.take(signed.header.image_bytes);
        let written = device.write_image(&mut image, &signed.header, update);
        written.map_err(|error| content.failure_or(error)).inspect_err(|_| {
            // What did not come says nothing of the image that is there.
            if matches!(device.signed_of_a_cut(), Ok(None)) {
                fs::remove_file(device.coming_file()).ok();
            }
        })?;
    }
    device.write_signed(&signed)?;
    fs::remove_file(device.coming_file()).ok(); // it says nothing more: the next update writes over it
    Ok(version)
}

/// Each time that the device starts, before it runs its image: says the version, once the image is the one that you signed for this model. It writes
/// nothing, since a disk may only be read at that moment.
pub fn check(public_key: &[u8], device: &Device) -> Result<u32, String> {
    let Signed { header, signature } = device.whole()?;
    let of_the_device = |why: &dyn Display| named(&device.version_file(), why);
    verify(&header.to_bytes(), &signature, CONTEXT, public_key)
        .map_err(|error| of_the_device(&error.explanation()))?;
    device.refuse_another_model(header.release.model).map_err(|why| of_the_device(&why))?;
    Ok(header.release.version)
}

/// Each day: what the device has. An error when its image was damaged, or once the next update should have come. `now` is in seconds since 1970, by the
/// clock of the device.
pub fn look(device: &Device, now: u64) -> Result<String, String> {
    let Release { version, next_by, .. } = device.whole()?.header.release;
    if now > next_by {
        let late = in_days(now - next_by);
        let words = "somebody may be keeping the updates from this device";
        return Err(format!("version {version}, and the next one was due {late} ago: {words}"));
    }
    let left = in_days(next_by - now);
    Ok(format!("version {version}, and the next one comes within {left}"))
}

fn in_days(seconds: u64) -> String {
    let days = seconds.div_ceil(SECONDS_IN_A_DAY);
    if days == 1 { "1 day".to_owned() } else { format!("{days} days") }
}

/// The device is ours until this is dropped.
pub struct Alone(File);

impl Drop for Alone {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant.
        self.0.unlock().ok();
    }
}

/// The folder where a device keeps what it runs.
pub struct Device {
    folder: PathBuf,
    /// Its place among your products.
    model: u32,
}

impl Device {
    pub fn at(folder: &Path, model: u32) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        Ok(Self { folder: folder.to_owned(), model })
    }

    fn refuse_another_model(&self, model: u32) -> Result<(), String> {
        if model == self.model {
            return Ok(());
        }
        Err(format!("this is for model {model}, and this device is model {}", self.model))
    }

    pub fn image_file(&self) -> PathBuf {
        self.folder.join("image")
    }

    fn unfinished_image(&self) -> PathBuf {
        with_ending(&self.image_file(), ".new")
    }

    fn version_file(&self) -> PathBuf {
        self.folder.join("version")
    }

    /// The header of the update that is on its way, or that was when the power went.
    fn coming_file(&self) -> PathBuf {
        self.folder.join("coming")
    }

    /// The system releases it when the program ends, even by a crash.
    pub fn lock(&self) -> Result<Alone, String> {
        let path = self.folder.join("lock");
        let lock = open_lock(&path).map_err(|error| named(&path, &error))?;
        match lock.try_lock() {
            Ok(()) => Ok(Alone(lock)),
            Err(TryLockError::WouldBlock) => {
                Err(named(&self.folder, &"another update is being installed: wait for it"))
            }
            Err(TryLockError::Error(error)) => Err(named(&path, &error)),
        }
    }

    /// `None` on a new device.
    pub fn installed(&self) -> Result<Option<Release>, String> {
        Ok(self.signed()?.map(|signed| signed.header.release))
    }

    /// When the power went during an update, the image itself says whether it is the new one.
    fn signed(&self) -> Result<Option<Signed>, String> {
        match self.signed_of_a_cut()? {
            None => self.written_signed(),
            signed => Ok(signed),
        }
    }

    /// What is installed, once its image is found whole. It takes no lock, that would write on the disk.
    fn whole(&self) -> Result<Signed, String> {
        loop {
            let signed = self.signed()?.ok_or("nothing is installed yet")?;
            if self.has_image_of(&signed.header)? {
                return Ok(signed);
            }
            // An update may have put its image there between these two lines: what is installed is then another one.
            if self.signed()?.as_ref() == Some(&signed) {
                let version = signed.header.release.version;
                let advice = "install this update again, or a newer one";
                return Err(format!("version {version}, and its image is damaged: {advice}"));
            }
        }
    }

    fn has_image_of(&self, header: &Header) -> Result<bool, String> {
        let image = self.image_file();
        let opened = match while_it_changes(|| File::open(&image)) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            opened => opened,
        };
        let hashed = opened.and_then(|mut file| copy_and_hash(&mut file, &mut io::sink()));
        let found = hashed.map_err(|error| named(&image, &error))?;
        Ok(found == (header.image_bytes, header.image_sha256))
    }

    /// The same, written where it belongs: the next update takes the place of what `coming` says. Hold the lock.
    fn settled(&self) -> Result<Option<Signed>, String> {
        let signed = self.signed()?;
        if let Some(signed) = signed.as_ref().filter(|_| self.coming_file().exists()) {
            self.write_signed(signed)?;
        }
        Ok(signed)
    }

    /// That of the update that was on its way, if its image has taken its place.
    fn signed_of_a_cut(&self) -> Result<Option<Signed>, String> {
        let coming = self.coming_file();
        let bytes = match while_it_changes(|| fs::read(&coming)) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            read => read.map_err(|error| named(&coming, &error))?,
        };
        let signed = Signed::read_from(&bytes).map_err(|error| named(&coming, &error))?;
        let is_there = self.has_image_of(&signed.header)?;
        Ok(is_there.then_some(signed))
    }

    /// The version and when the next one is due, for who opens this file, what the maker signed, then the SHA-256 of all this: with one bit changed, 2 would
    /// be 3.
    fn write_signed(&self, signed: &Signed) -> Result<(), String> {
        let Release { version, next_by, .. } = signed.header.release;
        let text = format!("{version} {next_by} {}", hex::encode(&signed.to_bytes()));
        let sum = hex::encode(&Sha256::digest(text.as_bytes()));
        keep_twice(&self.version_file(), format!("{text} {sum}").as_bytes())
    }

    fn written_signed(&self) -> Result<Option<Signed>, String> {
        read_kept(&self.version_file(), MOST_VERSION_BYTES, |bytes| {
            signed_in(bytes).ok_or_else(|| DAMAGED_TWICE.to_owned())
        })
    }

    /// The image of this update has its name once it is whole, and read back from the disk as the one that was signed.
    fn write_image(
        &self,
        image: &mut impl Read,
        header: &Header,
        update: &Path,
    ) -> Result<(), String> {
        let (path, unfinished) = (self.image_file(), self.unfinished_image());
        let signed = (header.image_bytes, header.image_sha256);
        let written = create_again(&unfinished, Readers::Everybody).and_then(|mut file| {
            let copied = copy_and_hash(image, &mut file)?;
            file.sync_all()?;
            Ok(copied)
        });
        let checked = written.map_err(|error| named(&path, &error)).and_then(|copied| {
            if copied != signed {
                return Err(named(update, &"its image is not the one that was signed"));
            }
            if hash_of(&unfinished)? != signed {
                return Err(named(&path, &"the disk did not keep the image as it was written"));
            }
            let renamed =
                held_file::rename(&unfinished, &path).and_then(|()| sync_folder_of(&path));
            renamed.map_err(|error| named(&path, &error))
        });
        checked.inspect_err(|_| {
            fs::remove_file(&unfinished).ok(); // the next update writes over what stays
        })
    }
}

/// Reads a file that an update may be replacing or removing at this moment. Windows then refuses it for an instant, where the other systems give what was
/// there or say that it is gone: it is no damage.
pub fn while_it_changes<Content>(read: impl Fn() -> io::Result<Content>) -> io::Result<Content> {
    let start = Instant::now();
    loop {
        match read() {
            Err(error)
                if cfg!(windows)
                    && error.kind() == ErrorKind::PermissionDenied
                    && start.elapsed() < LONGEST_REFUSAL =>
            {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            done => return done,
        }
    }
}

/// What `write_signed` wrote, or nothing when one bit of it has changed.
pub fn signed_in(version_file: &[u8]) -> Option<Signed> {
    let (text, sum) = str::from_utf8(version_file).ok()?.rsplit_once(' ')?;
    let is_whole = hex::encode(&Sha256::digest(text.as_bytes())) == sum;
    let (_, signed) = text.rsplit_once(' ').filter(|_| is_whole)?;
    Signed::read_from(&hex::decode(signed).ok()?).ok()
}

impl Signed {
    fn to_bytes(&self) -> Vec<u8> {
        [self.header.to_bytes(), self.signature.clone()].concat()
    }

    fn read_from(bytes: &[u8]) -> io::Result<Self> {
        let header = Header::read_from(bytes)?;
        Ok(Self { header, signature: bytes[HEADER_BYTES..].to_vec() })
    }
}

impl Header {
    pub fn to_bytes(&self) -> Vec<u8> {
        let Release { model, version, next_by } = self.release;
        [
            &MAGIC[..],
            &model.to_be_bytes(),
            &version.to_be_bytes(),
            &next_by.to_be_bytes(),
            &self.image_bytes.to_be_bytes(),
            &self.image_sha256,
        ]
        .concat()
    }

    pub fn read_from(mut bytes: &[u8]) -> io::Result<Self> {
        let mut magic = [0; 4];
        let mut model = [0; 4];
        let mut version = [0; 4];
        let mut next_by = [0; 8];
        let mut length = [0; 8];
        let mut image_sha256 = [0; 32];
        bytes.read_exact(&mut magic)?;
        bytes.read_exact(&mut model)?;
        bytes.read_exact(&mut version)?;
        bytes.read_exact(&mut next_by)?;
        bytes.read_exact(&mut length)?;
        bytes.read_exact(&mut image_sha256)?;
        if magic != MAGIC {
            return Err(io::Error::other("this is not an update"));
        }
        let release = Release {
            model: u32::from_be_bytes(model),
            version: u32::from_be_bytes(version),
            next_by: u64::from_be_bytes(next_by),
        };
        Ok(Self { release, image_bytes: u64::from_be_bytes(length), image_sha256 })
    }
}
