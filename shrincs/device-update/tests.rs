use std::cell::Cell;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use bitcoin2050_shrincs::sign_stateless;
use keys::{SIGNATURE_BYTES, make_keys};
use update::{HEADER_BYTES, Header, Release, SECONDS_IN_A_DAY, signed_in, while_it_changes};

use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

const NOT_SIGNED: &str =
    "update: this signature is not that of this message, in this context, by this key";

/// A maker, an image and a device, removed at the end.
struct Workshop(PathBuf);

impl Workshop {
    fn new(name: &str) -> Workshop {
        let name = format!("device-update-{}-{name}", std::process::id());
        let workshop = Workshop(std::env::temp_dir().join(name));
        fs::create_dir_all(&workshop.0).unwrap();
        make_keys(&workshop.at("secret"), &workshop.at("public")).unwrap();
        workshop
    }

    fn secret_key(&self) -> bitcoin2050_shrincs::SecretKey {
        read_secret_key(&self.at("secret"), structure_of_keys().unwrap()).unwrap()
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn pack(&self, version: u32, image: &[u8]) {
        fs::write(self.at("new-image"), image).unwrap();
        fs::remove_file(self.at("update")).ok();
        let release = release(version);
        pack(&self.secret_key(), &self.at("new-image"), release, &self.at("update")).unwrap();
    }

    fn install(&self) -> Result<u32, String> {
        self.install_from("update")
    }

    fn install_from(&self, update: &str) -> Result<u32, String> {
        let public_key = fs::read(self.at("public")).unwrap();
        let device = Device::at(&self.at("device"), OUR_MODEL).unwrap();
        let installed = install(&public_key, &self.at(update), &device);
        let folder = format!("{}{}", self.0.display(), std::path::MAIN_SEPARATOR);
        installed.map_err(|error| error.to_string().replace(&folder, ""))
    }

    fn image(&self) -> Vec<u8> {
        self.of_the_device("image")
    }

    fn of_the_device(&self, name: &str) -> Vec<u8> {
        fs::read(self.at("device").join(name)).unwrap()
    }

    fn version(&self) -> Option<u32> {
        let device = Device::at(&self.at("device"), OUR_MODEL).unwrap();
        device.installed().unwrap().map(|release| release.version)
    }

    fn look(&self, now: u64) -> Result<String, String> {
        look(&Device::at(&self.at("device"), OUR_MODEL).unwrap(), now)
    }

    /// The names of the files of the device.
    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(self.at("device")).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }
}

const OUR_MODEL: u32 = 7;
const A_SUNDAY: u64 = 1_798_329_600;

/// The maker makes another one within ninety days of this Sunday.
fn release(version: u32) -> Release {
    Release { model: OUR_MODEL, version, next_by: A_SUNDAY + 90 * SECONDS_IN_A_DAY }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_a_new_device_then_a_newer_version() {
    let workshop = Workshop::new("passing");
    let large: Vec<u8> = (0..3_000_000_u32).flat_map(u32::to_le_bytes).collect();
    workshop.pack(1, b"the first");
    assert_eq!(workshop.install(), Ok(1));
    workshop.pack(2, &large);
    assert_eq!(workshop.install(), Ok(2));
    assert!(workshop.image() == large);
}

/// Another program takes the image away between the moment when it is hashed and the one when it is copied. A pipe says when we have read it.
#[cfg(unix)]
#[test]
fn breaking_the_image_that_cannot_be_read_is_the_one_that_is_told() {
    let workshop = Workshop::new("not-read");
    let (image, update) = (workshop.at("image"), workshop.at("update"));
    for is_a_folder_then in [false, true] {
        assert!(std::process::Command::new("mkfifo").arg(&image).status().unwrap().success());
        let refused = std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut hashed = fs::File::options().write(true).open(&image).unwrap();
                std::io::Write::write_all(&mut hashed, b"the first").unwrap();
                fs::remove_file(&image).unwrap();
                if is_a_folder_then {
                    fs::create_dir(&image).unwrap();
                }
            });
            pack(&workshop.secret_key(), &image, release(1), &update).unwrap_err().to_string()
        });
        assert!(refused.starts_with(&format!("{}: ", image.display())), "{refused}");
        assert!(!update.exists());
    }
}

/// The old versions are signed too, and one of them may have a hole that is known.
#[test]
fn breaking_an_older_version_is_refused() {
    let workshop = Workshop::new("older");
    workshop.pack(10, b"ten");
    workshop.install().unwrap();
    for version in [9, 10] {
        workshop.pack(version, b"nine");
        let expected =
            format!("update: version {version} is not newer than 10, which is installed");
        assert_eq!(workshop.install(), Err(expected));
    }
    assert_eq!(workshop.image(), b"ten");
}

#[test]
fn breaking_an_update_changed_anywhere_is_refused() {
    let workshop = Workshop::new("changed");
    workshop.pack(1, b"the first");
    workshop.install().unwrap();
    workshop.pack(2, b"the second");
    let good = fs::read(workshop.at("update")).unwrap();
    let image_start = HEADER_BYTES + SIGNATURE_BYTES;
    let not_the_image = "update: its image is not the one that was signed";
    let not_whole = "update: this is not a whole update";
    let cut = "update: 5846 bytes of 5847: it was cut on its way";
    for (place, expected) in [
        (0, NOT_SIGNED),
        (11, NOT_SIGNED),
        (HEADER_BYTES - 1, NOT_SIGNED),
        (HEADER_BYTES + 3_000, NOT_SIGNED),
        (image_start, not_the_image),
        (good.len() - 1, not_the_image),
    ] {
        let mut changed = good.clone();
        changed[place] ^= 1;
        fs::write(workshop.at("update"), changed).unwrap();
        assert_eq!(workshop.install(), Err(expected.to_owned()), "{place}");
    }
    for (length, expected) in [(0, not_whole), (image_start - 1, not_whole), (good.len() - 1, cut)]
    {
        fs::write(workshop.at("update"), &good[..length]).unwrap();
        assert_eq!(workshop.install(), Err(expected.to_owned()), "{length}");
    }
    fs::write(workshop.at("update"), [good.as_slice(), b"!"].concat()).unwrap();
    assert_eq!(workshop.install(), Err("update: something was added at its end".to_owned()));
    assert_eq!(workshop.image(), b"the first");
    assert_eq!(workshop.files(), ["image", "lock", "version", "version.copy"]);
}

#[test]
fn breaking_the_update_of_another_maker_is_refused() {
    let (ours, theirs) = (Workshop::new("ours"), Workshop::new("theirs"));
    theirs.pack(1, b"not ours");
    fs::copy(theirs.at("update"), ours.at("update")).unwrap();
    assert_eq!(ours.install(), Err(NOT_SIGNED.to_owned()));
    assert!(!ours.at("device/image").exists());
}

/// What this key signs elsewhere is no update, even with the right bytes.
#[test]
fn breaking_a_signature_made_for_something_else_is_no_update() {
    let workshop = Workshop::new("context");
    workshop.pack(1, b"the first");
    let mut update = fs::read(workshop.at("update")).unwrap();
    let elsewhere = sign_stateless(&update[..HEADER_BYTES], b"", &workshop.secret_key(), None);
    let elsewhere = elsewhere.unwrap();
    update[HEADER_BYTES..HEADER_BYTES + SIGNATURE_BYTES].copy_from_slice(elsewhere.as_bytes());
    fs::write(workshop.at("update"), update).unwrap();
    assert_eq!(workshop.install(), Err(NOT_SIGNED.to_owned()));
}

/// The power went off after the image and before the version.
#[test]
fn neutral_an_install_cut_short_is_done_again() {
    let workshop = Workshop::new("cut-short");
    workshop.pack(1, b"the first");
    workshop.install().unwrap();
    let of_the_first = ["version", "version.copy"].map(|name| (name, workshop.of_the_device(name)));
    workshop.pack(2, b"the second");
    workshop.install().unwrap();
    for (name, bytes) in &of_the_first {
        fs::write(workshop.at("device").join(name), bytes).unwrap();
    }
    fs::write(workshop.at("device/image.new"), "half").unwrap();
    assert_eq!(workshop.install(), Ok(2));
    assert_eq!(workshop.image(), b"the second");
    assert_eq!(workshop.files(), ["image", "lock", "version", "version.copy"]);
}

/// The power goes at any moment of an update to 5. A true update to 3, that is newer than the first image, never takes the place of the fifth.
#[test]
fn breaking_a_cut_does_not_open_the_way_to_an_older_version() {
    let workshop = Workshop::new("way-back");
    for (version, image) in [(3, "the third"), (5, "the fifth"), (6, "the sixth")] {
        workshop.pack(version, image.as_bytes());
        fs::rename(workshop.at("update"), workshop.at(&format!("update-{version}"))).unwrap();
    }
    workshop.pack(1, b"the first");
    workshop.install().unwrap();
    let of_the_first = ["image", "version"].map(|name| (name, workshop.of_the_device(name)));
    workshop.install_from("update-5").unwrap();
    let fifth = workshop.of_the_device("image");
    let update = fs::read(workshop.at("update-5")).unwrap();
    let put =
        |name: &str, bytes: &[u8]| fs::write(workshop.at("device").join(name), bytes).unwrap();

    // The header is there, and the image not yet: the device has the first one, and takes any that is newer.
    for (name, bytes) in &of_the_first {
        put(name, bytes);
    }
    put("coming", &update[..HEADER_BYTES]);
    put("image.new", b"half of it");
    assert_eq!(workshop.version(), Some(1));
    assert_eq!(workshop.install_from("update-3"), Ok(3));

    // The image has taken its place, and the version not yet: it is the fifth, whatever the file says.
    for (name, bytes) in &of_the_first {
        put(name, bytes);
    }
    put("coming", &update[..HEADER_BYTES]);
    put("image", &fifth);
    assert_eq!(workshop.version(), Some(5));
    let refused = "update-3: version 3 is not newer than 5, which is installed".to_owned();
    assert_eq!(workshop.install_from("update-3"), Err(refused.clone()));

    // The next update is cut too, before its image: what the cut before had left is not forgotten.
    fs::write(
        workshop.at("device/coming"),
        &fs::read(workshop.at("update-6")).unwrap()[..HEADER_BYTES],
    )
    .unwrap();
    assert_eq!(workshop.version(), Some(5));
    assert_eq!(workshop.install_from("update-3"), Err(refused));
    assert_eq!(workshop.install_from("update-6"), Ok(6));
    assert_eq!(workshop.files(), ["image", "lock", "version", "version.copy"]);
}

/// The disk does not give back what a cut had left. The device would have been the first one again, and would have taken the third in the place of the fifth.
#[test]
fn breaking_what_a_cut_left_and_nobody_can_read_is_told() {
    let workshop = Workshop::new("unread");
    workshop.pack(1, b"the first");
    workshop.install().unwrap();
    let version_of_the_first = workshop.of_the_device("version");
    workshop.pack(5, b"the fifth");
    workshop.install().unwrap();
    fs::write(workshop.at("device/version"), version_of_the_first).unwrap();
    fs::create_dir(workshop.at("device/coming")).unwrap(); // no system reads a folder as a file

    let device = Device::at(&workshop.at("device"), OUR_MODEL).unwrap();
    let unread = device.installed().err().unwrap();
    let coming = workshop.at("device").join("coming");
    assert!(unread.starts_with(&coming.display().to_string()), "{unread}");
    workshop.pack(3, b"the third");
    workshop.install().unwrap_err();
    assert_eq!(workshop.image(), b"the fifth");
}

/// A user of the device puts links in its folder: the program that installs has more rights than they have.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_folder_of_the_device_is_not_followed() {
    let workshop = Workshop::new("links");
    fs::create_dir(workshop.at("device")).unwrap();
    workshop.pack(1, b"the first");
    // The lock stays from one update to the next: a link in its place is refused, and nothing is made where it leads.
    let lock = workshop.at("device/lock");
    std::os::unix::fs::symlink(workshop.at("system-lock"), &lock).unwrap();
    let refused = "device/lock: a link is in the place of this file".to_owned();
    assert_eq!(workshop.install(), Err(refused));
    assert!(!workshop.at("system-lock").exists());
    fs::remove_file(lock).unwrap();

    for name in ["image.new", "version.being-written"] {
        fs::write(workshop.at(&format!("system-{name}")), "of the system").unwrap();
        let link = workshop.at("device").join(name);
        std::os::unix::fs::symlink(workshop.at(&format!("system-{name}")), link).unwrap();
    }
    assert_eq!(workshop.install(), Ok(1));
    assert_eq!(workshop.image(), b"the first");
    for name in ["image.new", "version.being-written"] {
        let kept = fs::read(workshop.at(&format!("system-{name}"))).unwrap();
        assert_eq!(kept, b"of the system", "{name}");
    }
}

#[test]
fn inverse_a_header_is_read_as_it_was_written() {
    let header = Header { release: release(7), image_bytes: 1 << 40, image_sha256: [9; 32] };
    let bytes = header.to_bytes();
    assert_eq!(bytes.len(), HEADER_BYTES);
    assert_eq!(Header::read_from(&bytes).unwrap(), header);
    let error = Header::read_from(&[0; HEADER_BYTES]).unwrap_err();
    assert_eq!(error.to_string(), "this is not an update");
}

#[test]
fn derived_an_update_is_the_image_and_5837_bytes() {
    let workshop = Workshop::new("derived");
    workshop.pack(1, b"");
    assert_eq!(fs::metadata(workshop.at("update")).unwrap().len(), 5_837);
    assert_eq!(workshop.install(), Ok(1));
    assert_eq!(workshop.image(), b"");
}

/// Twelve updates at once, each with an image of its own: what is installed is one of them, and the version is that of this image.
#[test]
fn derived_updates_at_once_never_mix_their_images() {
    let workshop = Workshop::new("at-once");
    for version in 1..=12_u8 {
        workshop.pack(version.into(), &vec![version; 2_000_000]);
        fs::rename(workshop.at("update"), workshop.at(&format!("update-{version}"))).unwrap();
    }
    let answers: Vec<Result<u32, String>> = std::thread::scope(|scope| {
        let workshop = &workshop;
        let installers: Vec<_> = (1..=12)
            .map(|version| scope.spawn(move || workshop.install_from(&format!("update-{version}"))))
            .collect();
        installers.into_iter().map(|one| one.join().unwrap()).collect()
    });
    let newest = answers.iter().filter_map(|answer| answer.as_ref().ok()).max().unwrap();
    assert!(workshop.image() == vec![u8::try_from(*newest).unwrap(); 2_000_000]);
    assert_eq!(workshop.version(), Some(*newest));
    let version = fs::read_to_string(workshop.at("device/version")).unwrap();
    assert!(version.starts_with(&format!("{newest} {} ", release(*newest).next_by)), "{version}");
    for refusal in answers.iter().filter_map(|answer| answer.as_ref().err()) {
        let busy = "device: another update is being installed: wait for it";
        assert!(refusal == busy || refusal.contains("is not newer than"), "{refusal}");
    }
}

#[test]
fn breaking_arguments_that_are_missing_or_wrong_are_refused() {
    let refusal = |words: &[&str]| {
        let arguments: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&arguments).unwrap_err().to_string()
    };
    assert_eq!(refusal(&["install", "my.public"]), USAGE);
    let version = refusal(&["pack", "my.secret", "image", "1.2", "90", "update"]);
    assert_eq!(version, "the version is a whole number: 1, 2, 3");
    for wrong in ["soon", "0", "-1", "3651"] {
        let days = refusal(&["pack", "my.secret", "image", "1", wrong, "update"]);
        assert_eq!(days, "in how many days does the next update come? From 1 to 3650");
    }
}

/// Somebody on the network answers "there is nothing new", for ever. Nothing false arrives, and nothing true either.
#[test]
fn breaking_a_device_that_somebody_keeps_from_its_updates_says_it() {
    let workshop = Workshop::new("kept-away");
    let days = |count: u64| A_SUNDAY + count * SECONDS_IN_A_DAY;
    let nothing = "nothing is installed yet";
    assert_eq!(workshop.look(A_SUNDAY), Err(nothing.to_owned()));
    workshop.pack(1, b"the first");
    workshop.install().unwrap();
    let on_time = |left: &str| Ok(format!("version 1, and the next one comes within {left}"));
    assert_eq!(workshop.look(A_SUNDAY), on_time("90 days"));
    assert_eq!(workshop.look(days(89)), on_time("1 day"));
    let late = |late: &str| {
        let words = "somebody may be keeping the updates from this device";
        Err(format!("version 1, and the next one was due {late} ago: {words}"))
    };
    assert_eq!(workshop.look(days(90) + 1), late("1 day"));
    assert_eq!(workshop.look(days(102)), late("12 days"));
}

/// A slip in the line of `cron`: no folder is made, and the answer is no "all is well".
#[test]
fn breaking_a_look_at_a_folder_that_is_not_there_makes_none() {
    let workshop = Workshop::new("no-folder");
    let folder = workshop.at("devise");
    let refused = run(&["look".into(), folder.clone().into()]).unwrap_err().to_string();
    assert_eq!(refused, format!("{}: there is no device here", folder.display()));
    assert!(!folder.exists());
}

/// The date goes with the version, wherever the power went off.
/// Every ninety days, the maker signs the same image again. On a disk without room, `install` said that it could not write it, and `check` that it was
/// there. Here nothing can have the name that a new image takes first.
#[test]
fn neutral_the_same_image_under_a_new_number_is_not_written_again() {
    let workshop = Workshop::new("signed-again");
    workshop.pack(5, b"the pump");
    workshop.install().unwrap();
    fs::create_dir(workshop.at("device/image.new")).unwrap();
    workshop.pack(6, b"the pump");
    assert_eq!((workshop.install(), workshop.version()), (Ok(6), Some(6)));
    workshop.pack(7, b"another pump");
    // The system writes this name, `device\image` on Windows.
    let image = std::path::Path::new("device").join("image");
    let refused = workshop.install().unwrap_err();
    assert!(refused.starts_with(&format!("{}: ", image.display())), "{refused}");
    assert_eq!(workshop.version(), Some(6));
}

#[test]
fn neutral_a_cut_keeps_the_date_of_the_image_that_is_there() {
    let workshop = Workshop::new("date-of-a-cut");
    workshop.pack(2, b"the second");
    workshop.install().unwrap();
    let update = fs::read(workshop.at("update")).unwrap();
    fs::write(workshop.at("device/version"), "1 0").unwrap();
    fs::write(workshop.at("device/coming"), &update[..HEADER_BYTES]).unwrap();
    let on_time = "version 2, and the next one comes within 90 days".to_owned();
    assert_eq!(workshop.look(A_SUNDAY), Ok(on_time));
}

/// A device never goes back: after the last number that it can hold, it would take no update for ever.
#[test]
fn breaking_a_version_that_leaves_none_after_it_is_not_packed() {
    let workshop = Workshop::new("too-far");
    fs::write(workshop.at("image"), "an image").unwrap();
    let pack = |version| {
        let packed = pack(
            &workshop.secret_key(),
            &workshop.at("image"),
            release(version),
            &workshop.at("far"),
        );
        packed.map_err(|error| error.to_string())
    };
    let words =
        "is too far: after such a slip, no other update could follow. Take 1000000000 at most";
    assert_eq!(pack(4_294_967_295), Err(format!("version 4294967295 {words}")));
    assert!(!workshop.at("far").exists());
    pack(20_261_227).unwrap(); // a date will do
}

/// An update is a new file: the one of another version is never written over.
#[test]
fn neutral_packing_never_writes_over_an_update() {
    let workshop = Workshop::new("over");
    workshop.pack(1, b"the first");
    let before = fs::read(workshop.at("update")).unwrap();
    let new_image = workshop.at("new-image");
    let packed = pack(&workshop.secret_key(), &new_image, release(2), &workshop.at("update"));
    let error = packed.unwrap_err().to_string();
    assert!(error.ends_with("there is a file of this name already: take another name"), "{error}");
    assert!(fs::read(workshop.at("update")).unwrap() == before);
}

/// Thirty years on a wall, and the disk loses a bit. The device took no update for ever, or thought that it had a version that nobody made.
#[test]
fn neutral_a_version_that_the_disk_damaged_is_read_from_its_copy() {
    /// Each byte is damaged in memory, and one in so many on the disk: an antivirus reads each file again, and there are twelve thousand.
    const ONE_IN: usize = 97;
    let workshop = Workshop::new("one-bit");
    workshop.pack(2, b"the second");
    workshop.install().unwrap();
    let whole = workshop.of_the_device("version");
    assert!(signed_in(&whole).is_some());
    let damage = |bytes: &[u8]| fs::write(workshop.at("device/version"), bytes).unwrap();
    for place in 0..whole.len() {
        let mut changed = whole.clone();
        changed[place] ^= 1;
        assert!(signed_in(&changed).is_none(), "byte {place}");
        if place % ONE_IN == 0 {
            damage(&changed);
            assert_eq!(workshop.version(), Some(2), "byte {place}");
        }
    }
    damage(b"");
    assert_eq!(workshop.version(), Some(2));
    // It still knows what is old, and the next update writes both again.
    workshop.pack(1, b"the first");
    let refused = "update: version 1 is not newer than 2, which is installed".to_owned();
    assert_eq!(workshop.install(), Err(refused));
    workshop.pack(3, b"the third");
    assert_eq!(workshop.install(), Ok(3));
    assert_eq!(workshop.of_the_device("version"), workshop.of_the_device("version.copy"));
}

/// Without both, it no longer knows which updates are old: somebody has to go there.
#[test]
fn breaking_a_version_that_is_damaged_twice_takes_no_update() {
    let workshop = Workshop::new("twice-damaged");
    workshop.pack(2, b"the second");
    workshop.install().unwrap();
    for name in ["version", "version.copy"] {
        fs::write(workshop.at("device").join(name), "2 1800000000 0f").unwrap();
    }
    workshop.pack(3, b"the third");
    let why = "it is damaged, and so is version.copy: this device no longer knows which updates are old. Look at it, remove both files, and install the last update";
    let path = Path::new("device").join("version");
    assert_eq!(workshop.install(), Err(format!("{}: {why}", path.display())));
    assert_eq!(workshop.image(), b"the second");
    for name in ["version", "version.copy"] {
        fs::remove_file(workshop.at("device").join(name)).unwrap();
    }
    assert_eq!(workshop.install(), Ok(3));
}

impl Workshop {
    fn check(&self) -> Result<u32, String> {
        let public_key = fs::read(self.at("public")).unwrap();
        let folder = self.at("device");
        let checked = check(&public_key, &Device::at(&folder, OUR_MODEL).unwrap());
        let folder = format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR);
        checked.map_err(|why| why.replace(&folder, ""))
    }
}

/// Thirty years on a wall, and the disk loses a bit of the image. Nothing said it, and the only update that had this image was refused.
#[test]
fn breaking_an_image_that_was_damaged_is_told_and_the_same_update_mends_it() {
    let workshop = Workshop::new("image-damaged");
    assert_eq!(workshop.check(), Err("nothing is installed yet".to_owned()));
    workshop.pack(2, b"the second");
    workshop.install().unwrap();
    assert_eq!(workshop.check(), Ok(2));
    let image = workshop.at("device/image");
    for damaged in [Some(&b"the sEcond"[..]), Some(b"the secon"), Some(b""), None] {
        match damaged {
            Some(bytes) => fs::write(&image, bytes).unwrap(),
            None => fs::remove_file(&image).unwrap(),
        }
        let told = "version 2, and its image is damaged: install this update again, or a newer one";
        assert_eq!(workshop.look(A_SUNDAY), Err(told.to_owned()));
        assert_eq!(workshop.check(), Err(told.to_owned()));
        // The power goes while it is mended.
        let update = fs::read(workshop.at("update")).unwrap();
        fs::write(workshop.at("device/coming"), &update[..HEADER_BYTES + SIGNATURE_BYTES]).unwrap();
        fs::write(workshop.at("device/image.new"), "half").unwrap();
        assert_eq!(workshop.check(), Err(told.to_owned()));

        assert_eq!(workshop.install(), Ok(2));
        assert_eq!((workshop.image(), workshop.check()), (b"the second".to_vec(), Ok(2)));
        assert_eq!(workshop.files(), ["image", "lock", "version", "version.copy"]);
    }
    // Once it is whole, the same update is an old one again.
    let refused = "update: version 2 is not newer than 2, which is installed".to_owned();
    assert_eq!(workshop.install(), Err(refused));
}

/// A thief damages the image to open the way to another one: only the update that is installed mends it, or a newer one.
#[test]
fn breaking_a_damaged_image_does_not_open_the_way_to_another_one() {
    let workshop = Workshop::new("not-mended");
    workshop.pack(2, b"the second");
    workshop.install().unwrap();
    fs::write(workshop.at("device/image"), "damaged").unwrap();
    for (version, image) in [(1, "the first"), (2, "another second")] {
        workshop.pack(version, image.as_bytes());
        let refused = format!("update: version {version} is not newer than 2, which is installed");
        assert_eq!(workshop.install(), Err(refused));
        assert_eq!(workshop.image(), b"damaged");
    }
    workshop.pack(3, b"the third");
    assert_eq!((workshop.install(), workshop.check()), (Ok(3), Ok(3)));
}

/// Somebody who can write in the folder puts an image of their own there, with a header that agrees with it: they do not have the key.
#[test]
fn breaking_an_image_that_the_maker_did_not_sign_is_not_run() {
    let (ours, theirs) = (Workshop::new("ours-to-run"), Workshop::new("theirs-to-run"));
    ours.pack(1, b"the first");
    ours.install().unwrap();
    theirs.pack(9, b"that of a thief");
    theirs.install().unwrap();
    for name in ["image", "version", "version.copy"] {
        fs::write(ours.at("device").join(name), theirs.of_the_device(name)).unwrap();
    }
    assert_eq!(ours.check(), Err(NOT_SIGNED.replace("update:", "version:")));
}

/// Two products of one maker, with one key and one line `CONTEXT`: a true update of the other one, and a newer version.
#[test]
fn breaking_the_update_of_another_model_is_refused() {
    let workshop = Workshop::new("models");
    workshop.pack(1, b"for the seventh model");
    workshop.install().unwrap();
    let (image, update) = (workshop.at("new-image"), workshop.at("other-update"));
    let release = Release { model: 8, ..release(2) };
    pack(&workshop.secret_key(), &image, release, &update).unwrap();
    let refused = "this is for model 8, and this device is model 7";
    assert_eq!(workshop.install_from("other-update"), Err(format!("other-update: {refused}")));
    assert_eq!(workshop.check(), Ok(1));

    // The disk of the one, in the case of the other.
    let public_key = fs::read(workshop.at("public")).unwrap();
    let other = Device::at(&workshop.at("device"), 8).unwrap();
    let why = check(&public_key, &other).unwrap_err();
    assert!(why.ends_with("this is for model 7, and this device is model 8"), "{why}");
}

/// When a device starts, its disk may be there to read only.
#[cfg(unix)]
#[test]
fn neutral_a_check_writes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let workshop = Workshop::new("read-only");
    workshop.pack(1, b"the first");
    workshop.install().unwrap();
    let device = workshop.at("device");
    fs::set_permissions(&device, fs::Permissions::from_mode(0o500)).unwrap();
    let before = workshop.files();
    let answers = (workshop.check(), workshop.look(A_SUNDAY).is_ok());
    fs::set_permissions(&device, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!((answers, workshop.files()), ((Ok(1), true), before));
}

/// `cron` looks while an update takes the place of the one before: the image is that of one version, and the version that of the other.
#[test]
fn derived_a_look_during_an_update_sees_no_damage() {
    let workshop = Workshop::new("look-during");
    for version in 1..=20_u8 {
        workshop.pack(version.into(), &[version; 1_000]);
        fs::rename(workshop.at("update"), workshop.at(&format!("update-{version}"))).unwrap();
    }
    workshop.install_from("update-1").unwrap();
    std::thread::scope(|scope| {
        let installing = scope.spawn(|| {
            for version in 2..=20 {
                workshop.install_from(&format!("update-{version}")).unwrap();
            }
        });
        while !installing.is_finished() {
            workshop.look(A_SUNDAY).unwrap();
        }
    });
    assert_eq!(workshop.check(), Ok(20));
}

/// Windows refuses for an instant a file that is being replaced or removed. Elsewhere a refusal is for good, and nobody waits.
#[test]
fn neutral_only_windows_reads_again_a_file_that_it_refused() {
    let tries = Cell::new(0);
    let read = while_it_changes(|| {
        tries.set(tries.get() + 1);
        if tries.get() < 3 { Err(ErrorKind::PermissionDenied.into()) } else { Ok("whole") }
    });
    let expected =
        if cfg!(windows) { (Ok("whole"), 3) } else { (Err(ErrorKind::PermissionDenied), 1) };
    assert_eq!((read.map_err(|error| error.kind()), tries.get()), expected);
}

/// The whole of it by the words that the page gives, with the keys that this program makes and a model.
#[test]
fn inverse_what_a_maker_packs_is_what_a_device_checks() {
    let workshop = Workshop::new("words");
    let play = |words: &[&str]| {
        let named = |word: &&str| match *word {
            "keygen" | "pack" | "install" | "check" | "look" | "3" | "90" | "12" | "x" => {
                OsString::from(word)
            }
            file => workshop.at(file).into(),
        };
        let arguments: Vec<OsString> = words.iter().map(named).collect();
        let folder = format!("{}{}", workshop.0.display(), std::path::MAIN_SEPARATOR);
        let answer = run(&arguments).map_err(|error| error.to_string());
        answer.map(|text| text.replace(&folder, "")).map_err(|text| text.replace(&folder, ""))
    };
    fs::write(workshop.at("image"), "the third").unwrap();
    let keys = "my.secret: keep it for yourself\nmy.public: give it to those who verify";
    assert_eq!(play(&["keygen", "my.secret", "my.public"]).unwrap(), keys);
    let packed = play(&["pack", "my.secret", "image", "3", "90", "third", "12"]);
    assert_eq!(packed.unwrap(), "third: version 3, signed");
    let installed = play(&["install", "my.public", "third", "wall", "12"]);
    assert_eq!(installed.unwrap(), "wall: version 3 is installed");
    let as_signed = "wall: version 3, as it was signed";
    assert_eq!(play(&["check", "my.public", "wall", "12"]).unwrap(), as_signed);
    assert!(play(&["look", "wall"]).unwrap().starts_with("wall: version 3, and the next one"));

    let without = play(&["check", "my.public", "wall"]).unwrap_err();
    assert!(without.ends_with("this is for model 12, and this device is model 1"), "{without}");
    let not_a_model = "the model is a whole number: 1, 2, 3";
    assert_eq!(play(&["check", "my.public", "wall", "x"]), Err(not_a_model.to_owned()));
    let nowhere = play(&["check", "my.public", "roof", "12"]);
    assert_eq!(nowhere, Err("roof: there is no device here".to_owned()));
    assert!(!workshop.at("roof").exists());
}

/// Another thread starts programs, and each has a copy of our lock for an instant: the next update was told that another one was being installed.
#[cfg(unix)]
#[test]
fn neutral_a_device_that_was_let_go_is_free_while_programs_start() {
    let folder =
        std::env::temp_dir().join(format!("device-update-{}-starting", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let device = Device::at(&folder, 1).unwrap();
    let refusals: Vec<String> =
        starting::while_programs_start(|| (0..2_000).filter_map(|_| device.lock().err()).collect());
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
}

/// The disk does not say what `version` is, and its copy is good. Then it says nothing of the copy either: this is no new device, that would take any version.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_cannot_be_looked_at_is_not_a_missing_one() {
    let workshop = Workshop::new("not-looked-at");
    workshop.pack(5, b"the fifth");
    workshop.install().unwrap();
    // A file that no program may open, though its folder names it.
    let close = |name: &str| {
        let file = workshop.at("device").join(name);
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&file, &file).unwrap();
    };
    close("version");
    assert_eq!(workshop.check(), Ok(5));
    close("version.copy");
    workshop.check().unwrap_err();
    workshop.pack(3, b"the third");
    workshop.install().unwrap_err();
    assert_eq!(workshop.image(), b"the fifth");
}
