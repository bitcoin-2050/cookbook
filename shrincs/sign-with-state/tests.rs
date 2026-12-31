use std::fs::{self, File};
use std::path::PathBuf;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_shrincs::{SecretKey, StateRecord, generate_keys, sign_stateful};
use key_folder::{NoState, PUBLIC_KEY, SECRET_KEY, STATE, STATE_IS_LOST, WITNESS, bytes_of_short};
use keys::read_secret_key;

use super::*;

/// Ten seconds are enough for a user, and not for ten signers on a computer whose disk is busy.
const LONG_PATIENCE: Duration = Duration::from_secs(600);

/// A folder for a key, removed at the end.
struct TestKey(PathBuf);

impl TestKey {
    fn new(name: &str) -> TestKey {
        TestKey::with_depth(name, TREE_DEPTH)
    }

    fn with_depth(name: &str, depth: u8) -> TestKey {
        let name = format!("sign-with-state-{}-{name}", std::process::id());
        let key = TestKey(std::env::temp_dir().join(name));
        let structure = FxmssStructure::new(TreeShape::Unbalanced, depth).unwrap();
        KeyFolder::create(&key.0, &key.counts(), structure).unwrap();
        key
    }

    /// What this machine remembers of the key: a folder that no backup of the key holds.
    fn counts(&self) -> PathBuf {
        self.0.with_extension("counts")
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The file where the account remembers how far this key went.
    fn count(&self) -> PathBuf {
        let mut files = fs::read_dir(self.counts()).unwrap().map(|entry| entry.unwrap().path());
        files.find(|path| path.extension().is_none()).unwrap()
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
        self.sign_and_tell(message).map(|(signature, _)| signature)
    }

    fn sign_and_tell(&self, message: &[u8]) -> Result<(Vec<u8>, Kind), String> {
        self.sign_as_account(&self.counts(), message)
    }

    /// `counts` is what the account that signs remembers.
    fn sign_as_account(&self, counts: &Path, message: &[u8]) -> Result<(Vec<u8>, Kind), String> {
        let key = KeyFolder::open(&self.0, counts, self.structure(), Duration::ZERO);
        key.and_then(|mut key| key.sign(message, CONTEXT)).map_err(|error| error.to_string())
    }

    /// That of `with_depth`.
    fn structure(&self) -> FxmssStructure {
        SecretKey::from_bytes(&fs::read(self.at(SECRET_KEY)).unwrap()).unwrap().structure()
    }

    /// Why the next signature is a long one.
    fn why_long(&self) -> NoState {
        let (signature, kind) = self.sign_and_tell(b"a message").unwrap();
        assert_eq!(signature.len(), 5_777);
        assert!(self.accepts(b"a message", &signature));
        match kind {
            Kind::Long(why) => why,
            Kind::Short { .. } => panic!("a short signature"),
        }
    }

    /// What `cp -a` or `robocopy` gives, with the rights and the times of the files.
    fn copied(&self, name: &str) -> TestKey {
        let copy = TestKey(self.0.with_file_name(format!("{name}-of-{}", std::process::id())));
        for (from, to) in [(&self.0, &copy.0), (&self.counts(), &copy.counts())] {
            fs::create_dir(to).unwrap();
            for file in fs::read_dir(from).unwrap() {
                let file = file.unwrap();
                fs::copy(file.path(), to.join(file.file_name())).unwrap();
                give_times(&to.join(file.file_name()), &file.metadata().unwrap());
            }
        }
        copy
    }

    fn counter(&self) -> u64 {
        let key = read_secret_key(&self.at(SECRET_KEY), self.structure()).unwrap();
        let state = fs::read(self.at(STATE)).unwrap();
        StateRecord::from_bytes(state.try_into().unwrap()).next_counter(&key).unwrap()
    }

    fn accepts(&self, message: &[u8], signature: &[u8]) -> bool {
        verify(message, signature, CONTEXT, &fs::read(self.at(PUBLIC_KEY)).unwrap()).is_ok()
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(self.counts());
    }
}

/// A task of every night whose signature cannot be written: the name is taken, or the folder is not there. It used up a number each
/// time, and the key had no short signature left after eight months.
#[test]
fn breaking_a_signature_that_cannot_be_written_costs_no_number() {
    let key = TestKey::new("refused");
    let document = key.at("document.txt");
    fs::write(&document, b"a certificate").unwrap();
    let sign_as = |signature: &str| {
        let words = [
            OsString::from("sign"),
            key.0.clone().into(),
            document.clone().into(),
            key.at(signature).into(),
        ];
        run(&words, || Ok(key.counts()))
    };
    assert!(sign_as("first.sig").unwrap().ends_with("548 bytes, 255 short signatures left"));
    let before = key.counter();
    for _ in 0..3 {
        let taken = sign_as("first.sig").unwrap_err().to_string();
        assert!(
            taken.ends_with("there is a file of this name already: take another name"),
            "{taken}"
        );
        let nowhere = sign_as("no-folder/second.sig").unwrap_err().to_string();
        assert!(nowhere.contains("no-folder") && nowhere.contains("second.sig"), "{nowhere}");
    }
    assert_eq!(key.counter(), before);
    assert!(sign_as("second.sig").unwrap().ends_with("254 short signatures left"));
}

/// The certificate goes in a square code: a signature that is too long for it is of no use, and must not use up a number.
#[test]
fn breaking_a_signature_longer_than_asked_is_not_made() {
    let key = TestKey::new("most-bytes");
    let document = key.at("document.txt");
    fs::write(&document, b"a certificate").unwrap();
    let sign_in = |most_bytes: &str, signature: &str| {
        let paths = [key.0.clone(), document.clone(), key.at(signature)];
        let mut words = vec![OsString::from("sign")];
        words.extend(paths.map(PathBuf::into_os_string));
        words.push(most_bytes.into());
        let answer = run(&words, || Ok(key.counts())).map_err(|error| error.to_string());
        let folder = format!("{}{}", key.0.display(), std::path::MAIN_SEPARATOR);
        answer.map(|text| text.replace(&folder, "")).map_err(|text| text.replace(&folder, ""))
    };
    assert_eq!(sign_in("548", "one").unwrap(), "one: 548 bytes, 255 short signatures left");
    let refused = "two: no signature of 563 bytes at most: the next one has 564";
    assert_eq!(sign_in("563", "two"), Err(refused.to_owned()));
    assert!(!key.at("two").exists());
    assert_eq!(key.counter(), 1);
    assert_eq!(sign_in("564", "two").unwrap(), "two: 564 bytes, 254 short signatures left");

    let not_a_size = "the size is a number of bytes: 2953 for a square code";
    assert_eq!(sign_in("small", "three"), Err(not_a_size.to_owned()));
    fs::remove_file(key.at(STATE)).unwrap();
    for why in ["the state is lost or damaged", "this key has no state any more"] {
        let refused = format!("three: no signature of 5776 bytes at most: {why}");
        assert_eq!(sign_in("5776", "three"), Err(refused));
    }
    assert!(!key.at("three").exists());
    assert!(sign_in("5777", "three").unwrap().starts_with("three: 5777 bytes, a long signature"));
}

/// A task of the night signs under another account, once. The one that made the key had 253 short signatures left, and lost them all.
#[test]
fn neutral_a_signature_under_another_account_costs_no_short_one() {
    let key = TestKey::new("two-accounts");
    let other = TestKey(key.0.with_extension("other-account"));
    key.sign(b"one").unwrap();
    let (long, kind) = key.sign_as_account(&other.0, b"two").unwrap();
    assert_eq!((long.len(), kind), (5_777, Kind::Long(NoState::FromElsewhere)));
    assert!(key.accepts(b"two", &long));
    let (_, kind) = key.sign_and_tell(b"three").unwrap();
    assert_eq!(kind, Kind::Short { left: 254 });
    // The other one still knows nothing of it.
    let (_, kind) = key.sign_as_account(&other.0, b"four").unwrap();
    assert_eq!(kind, Kind::Long(NoState::FromElsewhere));
}

/// A key that is there has all its parts: a program that is stopped while it makes one leaves nothing under this name.
#[test]
fn derived_a_key_has_its_name_once_it_is_whole() {
    let folder = std::env::temp_dir().join(format!("sign-with-state-{}-new", std::process::id()));
    let keys: Vec<TestKey> =
        (0..20).map(|round| TestKey(folder.with_extension(format!("{round}")))).collect();
    std::thread::scope(|scope| {
        let making = scope.spawn(|| {
            for key in &keys {
                KeyFolder::create(&key.0, &key.counts(), structure().unwrap()).unwrap();
            }
        });
        while !making.is_finished() {
            for key in &keys {
                // The first file that is written, then the last.
                assert!(!key.at(SECRET_KEY).exists() || key.at(PUBLIC_KEY).exists());
            }
        }
    });
}

/// Signed once with `sudo`, the files of the state may belong to the administrator. They are not lost, and the key used to be told so for ever.
#[test]
fn breaking_a_state_that_cannot_be_read_is_not_a_lost_one() {
    let key = TestKey::new("unreadable");
    key.sign(b"one").unwrap();
    let count = fs::read_dir(key.counts()).unwrap().map(|entry| entry.unwrap().path());
    let count = count.into_iter().find(|path| path.extension().is_none()).unwrap();
    for path in [key.at(STATE), key.at(WITNESS), count] {
        // A folder cannot be read as a file, whatever the account and the system.
        let aside = path.with_extension("aside");
        fs::rename(&path, &aside).unwrap();
        fs::create_dir(&path).unwrap();
        let refused = key.sign(b"two").unwrap_err();
        assert!(refused.starts_with(&format!("{}: ", path.display())), "{refused}");
        assert!(!key.at(STATE_IS_LOST).exists());
        fs::remove_dir(&path).unwrap();
        fs::rename(&aside, &path).unwrap();
    }
    assert_eq!(key.sign_and_tell(b"two").unwrap().1, Kind::Short { left: 254 });
}

/// The power went off while a key was made. The next try needs no help.
#[test]
fn neutral_half_a_key_that_a_crash_left_goes_away() {
    let folder = std::env::temp_dir().join(format!("sign-with-state-{}-half", std::process::id()));
    // What says that a folder is being written, then this folder.
    let left = folder.with_extension("0123456789abcdef.being-written");
    let half = folder.with_extension("0123456789abcdef.being-written.folder");
    fs::write(&left, "").unwrap();
    fs::create_dir(&half).unwrap();
    fs::write(half.join(SECRET_KEY), "half a key").unwrap();
    let key = TestKey(folder);
    let made = run(&["keygen".into(), key.0.clone().into()], || Ok(key.counts())).unwrap();
    assert!(made.ends_with(": a key and its state, to keep together and never copy"), "{made}");
    assert!(!half.exists() && !left.exists());
    assert!(matches!(key.sign_and_tell(b"one").unwrap().1, Kind::Short { left: 255 }));
}

/// Two accounts of one computer, each with its own counts: the second erased what the first one was writing.
#[test]
fn breaking_two_programs_that_make_one_key_at_once_make_one() {
    for round in 0..15 {
        let name = format!("sign-with-state-{}-twice-{round}", std::process::id());
        let (key, other) = (TestKey(std::env::temp_dir().join(&name)), name + "-other");
        let other = TestKey(std::env::temp_dir().join(other));
        let make =
            |counts: PathBuf| run(&["keygen".into(), key.0.clone().into()], || Ok(counts.clone()));
        let said = std::thread::scope(|scope| {
            let second = scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(round));
                make(other.counts()).map_err(|error| error.to_string())
            });
            let first = make(key.counts()).map_err(|error| error.to_string());
            [first, second.join().unwrap()]
        });
        let refused: Vec<&String> = said.iter().filter_map(|one| one.as_ref().err()).collect();
        let why = ["another program writes this file now", "take another name"];
        assert_eq!(refused.len(), 1, "{said:?}");
        assert!(why.iter().any(|why| refused[0].ends_with(why)), "{said:?}");
        let counts = if said[0].is_ok() { key.counts() } else { other.counts() };
        let signed = key.sign_as_account(&counts, b"one").unwrap();
        assert_eq!(signed.1, Kind::Short { left: 255 });
        assert!(key.accepts(b"one", &signed.0));
    }
}

/// `KeyFolder` counts the bytes before it signs, to use up no number for nothing: the count must be that of the crate, for each number.
#[test]
fn derived_the_size_of_a_signature_is_known_before_it_is_made() {
    for (shape, depth) in [(TreeShape::Unbalanced, 255), (TreeShape::Balanced, 4)] {
        let structure = FxmssStructure::new(shape, depth).unwrap();
        let key = generate_keys(&[7; 48], structure);
        let mut state = StateRecord::new(&key).unwrap();
        for number in 0..structure.signature_budget() {
            let reserved = state.reserve(&key).unwrap();
            let made = sign_stateful(b"one", CONTEXT, &key, reserved).unwrap();
            assert_eq!(bytes_of_short(structure, number), Some(made.as_bytes().len()), "{number}");
        }
        assert_eq!(bytes_of_short(structure, structure.signature_budget()), None);
    }
}

#[test]
fn passing_signatures_are_short_and_good() {
    let key = TestKey::new("passing");
    let first = key.sign(b"one").unwrap();
    let second = key.sign(b"two").unwrap();
    assert_eq!((first.len(), second.len()), (548, 564));
    assert!(key.accepts(b"one", &first) && key.accepts(b"two", &second));
}

/// The worst mistake would be to make a new state here, or to read an old one: a leaf would sign twice.
#[test]
fn breaking_a_lost_state_is_never_read_again() {
    let key = TestKey::new("lost-state");
    let backup = fs::read(key.at(STATE)).unwrap();
    key.sign(b"one").unwrap();
    fs::remove_file(key.at(STATE)).unwrap();

    let without_state = key.sign(b"two").unwrap();
    assert!(!key.at(STATE).exists());
    fs::write(key.at(STATE), &backup).unwrap();
    let after_the_backup = key.sign(b"three").unwrap();

    assert_eq!((without_state.len(), after_the_backup.len()), (5_777, 5_777));
    assert!(key.accepts(b"two", &without_state) && key.accepts(b"three", &after_the_backup));
    assert_eq!(fs::read(key.at(STATE)).unwrap(), backup);
}

#[test]
fn breaking_a_damaged_state_is_not_trusted() {
    for name in [STATE, WITNESS] {
        let key = TestKey::new(&format!("damaged-{name}"));
        let mut bytes = fs::read(key.at(name)).unwrap();
        bytes[0] ^= 1;
        fs::write(key.at(name), bytes).unwrap();
        // The witness then says another place for the key, or is no number at all.
        assert!(matches!(key.why_long(), NoState::LostOrDamaged | NoState::Copied), "{name}");
        assert!(key.at(STATE_IS_LOST).exists());
        assert_eq!(key.why_long(), NoState::SinceBefore);
    }
}

/// The state alone comes back from a backup: it says that numbers are free, and they are not.
#[test]
fn breaking_an_old_state_put_back_is_seen() {
    let key = TestKey::new("old-state");
    key.sign(b"one").unwrap();
    let old = fs::read(key.at(STATE)).unwrap();
    key.sign(b"two").unwrap();
    fs::write(key.at(STATE), old).unwrap();
    assert_eq!(key.why_long(), NoState::WentBack);
}

/// A backup is put back over the folder, as `rsync -a` and `cp` do: the key file is the same one, and the state and the witness, both of last
/// Monday, agree with each other. Only this machine knows that two signatures were made since.
#[test]
fn breaking_a_backup_put_back_over_the_folder_is_seen() {
    let key = TestKey::new("put-back");
    let backup = [STATE, WITNESS].map(|name| (name, fs::read(key.at(name)).unwrap()));
    key.sign(b"one").unwrap();
    key.sign(b"two").unwrap();
    for (name, bytes) in backup {
        fs::write(key.at(name), bytes).unwrap();
    }
    assert_eq!(key.why_long(), NoState::WentBack);
}

/// The times of a file go with it in a backup. On Windows, the moment when it was made too.
fn give_times(path: &Path, times: &fs::Metadata) {
    let given = fs::FileTimes::new().set_modified(times.modified().unwrap());
    #[cfg(windows)]
    let given = {
        use std::os::windows::fs::FileTimesExt;
        given.set_created(times.created().unwrap())
    };
    File::options().write(true).open(path).unwrap().set_times(given).unwrap();
}

/// How a tool puts a file back over the one that is there.
#[derive(Debug, Clone, Copy)]
enum PutBack {
    /// `cp -a`, `robocopy`: it writes in the file.
    InPlace,
    /// `rsync -a`: it makes another one, and gives it the name.
    Renamed,
    /// `tar -x`: it removes the file, then makes another one.
    MadeAgain,
}

impl PutBack {
    fn put(self, path: &Path, bytes: &[u8], times: &fs::Metadata) {
        match self {
            Self::InPlace => {}
            Self::Renamed => {
                let other = path.with_extension("other");
                fs::write(&other, bytes).unwrap();
                fs::rename(other, path).unwrap();
            }
            Self::MadeAgain => fs::remove_file(path).unwrap(),
        }
        fs::write(path, bytes).unwrap();
        give_times(path, times);
    }
}

/// The folder of the user is put back as it was last night, the key and what the account remembers together. The key file did not change, so the tool leaves
/// it alone; the state, the witness and the count agree with each other. The next number had signed something else today, and signed again.
#[test]
fn breaking_the_whole_account_put_back_as_it_was_makes_no_short_signature() {
    for how in [PutBack::InPlace, PutBack::Renamed, PutBack::MadeAgain] {
        for signed_since in 1..=3 {
            let key = TestKey::new(&format!("account-{how:?}-{signed_since}"));
            key.sign(b"yesterday").unwrap();
            let files = [key.at(STATE), key.at(WITNESS), key.count()];
            let backup =
                files.map(|path| (fs::read(&path).unwrap(), path.metadata().unwrap(), path));
            for _ in 0..signed_since {
                assert!(matches!(key.sign_and_tell(b"today").unwrap().1, Kind::Short { .. }));
            }
            for _ in 0..2 {
                for (bytes, times, path) in &backup {
                    how.put(path, bytes, times);
                }
                fs::remove_file(key.at(STATE_IS_LOST)).ok(); // the backup did not have it
                assert_eq!(key.why_long(), NoState::Copied, "{how:?}, {signed_since}");
            }
        }
    }
}

/// The key is on a volume of its own, that goes back as its snapshot was: its files are the very ones of last night, and the witness agrees with the state. The
/// account did not go back, and remembers one signature more.
#[test]
fn breaking_a_volume_that_goes_back_alone_is_seen_by_the_account() {
    let key = TestKey::new("snapshot");
    key.sign(b"yesterday").unwrap();
    fs::write(key.count(), format!("0-0 {}", key.counter() + 1)).unwrap();
    assert_eq!(key.why_long(), NoState::WentBack);
}

/// A backup that keeps second names of the files, as `cp -al` makes them: put back by `mv`, they are the very files of last night. As long as it is there,
/// the key signs without its state.
#[test]
fn breaking_a_state_with_a_second_name_makes_no_short_signature() {
    let key = TestKey::new("second-name");
    key.sign(b"yesterday").unwrap();
    let second_name = key.at("state-of-last-night");
    fs::hard_link(key.at(STATE), &second_name).unwrap();
    assert_eq!(key.why_long(), NoState::Copied);
    fs::rename(second_name, key.at(STATE)).unwrap();
    assert_eq!(key.why_long(), NoState::SinceBefore);
}

/// `chmod -R` over the whole account, or a tool that marks the files that it has saved: the state is still the one that we wrote.
#[cfg(not(target_env = "musl"))]
#[test]
fn neutral_the_rights_and_the_date_of_the_state_cost_no_short_signature() {
    let key = TestKey::new("rights");
    for left in [255, 254, 253] {
        for path in [key.at(STATE), key.at(WITNESS), key.count()] {
            let before = path.metadata().unwrap().permissions();
            let mut closed = before.clone();
            closed.set_readonly(true);
            fs::set_permissions(&path, closed).unwrap();
            fs::set_permissions(&path, before).unwrap();
            let tomorrow = std::time::SystemTime::now() + Duration::from_secs(24 * 3600);
            File::options().write(true).open(&path).unwrap().set_modified(tomorrow).unwrap();
        }
        assert_eq!(key.sign_and_tell(b"a message").unwrap().1, Kind::Short { left });
    }
}

/// The power goes at each step of a signature, or the disk is full: a file cannot be written, and those after it are not. It costs one number at most.
#[test]
fn neutral_a_cut_at_any_step_costs_one_number_at_most() {
    let ending = |path: PathBuf, ending: &str| {
        let mut name = path.into_os_string();
        name.push(ending);
        PathBuf::from(name)
    };
    let key = TestKey::new("steps");
    key.sign(b"one").unwrap();
    for (in_the_way, number_is_lost) in [
        (ending(key.at(STATE), ".next"), false),
        (ending(key.at(WITNESS), ".being-written"), false),
        (ending(key.count(), ".being-written"), true),
    ] {
        let before = key.counter();
        fs::create_dir(&in_the_way).unwrap(); // no file takes the place of a folder
        key.sign(b"that nobody received").unwrap_err();
        fs::remove_dir(&in_the_way).unwrap();
        assert_eq!(key.counter(), before + u64::from(number_is_lost), "{}", in_the_way.display());
        let left = 255 - key.counter();
        assert_eq!(key.sign_and_tell(b"the next one").unwrap().1, Kind::Short { left });
    }

    // Once the witness names the next state, and before it takes the place of this one.
    let witness = fs::read_to_string(key.at(WITNESS)).unwrap();
    let this_one = witness.lines().nth(1).unwrap();
    let lines = format!("{this_one}\n0-0 {}\n", key.counter() + 1);
    let sum = bitcoin2050_primitives::hex::encode(&Sha256::digest(lines.as_bytes()));
    fs::write(key.at(WITNESS), lines + &sum).unwrap();
    let left = 255 - key.counter();
    assert_eq!(key.sign_and_tell(b"the next one").unwrap().1, Kind::Short { left });
}

/// The folder goes to another machine, disk included: it says how far it went when it left, and the first one may have signed since.
#[test]
fn breaking_a_key_that_comes_from_elsewhere_makes_no_short_signature() {
    let key = TestKey::new("elsewhere");
    key.sign(b"one").unwrap();
    fs::remove_dir_all(key.counts()).unwrap();
    assert_eq!(key.why_long(), NoState::FromElsewhere);
}

/// The whole folder is copied, with all that this machine knows: the key is another file, and both would use the same numbers.
#[test]
fn breaking_a_copy_of_the_folder_makes_no_short_signature() {
    let key = TestKey::new("original");
    key.sign(b"one").unwrap();
    let copy = key.copied("copy");
    assert_eq!(copy.why_long(), NoState::Copied);
    // The one that was not moved goes on.
    assert_eq!(key.sign_and_tell(b"two").unwrap().1, Kind::Short { left: 254 });
}

/// The power goes off once the state is written, before the witness is: a number is lost, and nothing else.
#[test]
fn neutral_a_power_cut_costs_one_number() {
    let key = TestKey::new("power-cut");
    key.sign(b"one").unwrap();
    let witness = fs::read(key.at(WITNESS)).unwrap();
    key.sign(b"two, that nobody received").unwrap();
    fs::write(key.at(WITNESS), witness).unwrap();
    fs::write(key.at("state.being-written"), "half").unwrap();
    let (signature, kind) = key.sign_and_tell(b"three").unwrap();
    assert_eq!((signature.len(), kind), (580, Kind::Short { left: 253 }));
}

#[test]
fn breaking_a_damaged_key_signs_nothing() {
    let key = TestKey::new("damaged-key");
    let mut bytes = fs::read(key.at(SECRET_KEY)).unwrap();
    bytes[60] ^= 1;
    fs::write(key.at(SECRET_KEY), bytes).unwrap();
    let expected = format!("{}: this key is damaged", key.at(SECRET_KEY).display());
    assert_eq!(key.sign(b"one"), Err(expected));
}

#[test]
fn breaking_a_second_signer_at_the_same_time_is_stopped() {
    let key = TestKey::new("two-signers");
    let files = fs::read_dir(key.counts()).unwrap().map(|entry| entry.unwrap().path());
    let count = files.into_iter().find(|path| path.extension().is_none()).unwrap();
    let lock = File::create(count.with_extension("lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(key.sign(b"one"), Err("another signer uses this key".to_owned()));
    assert_eq!(key.counter(), 0);
}

#[test]
fn neutral_a_key_is_never_made_over_another() {
    let key = TestKey::new("neutral");
    let before = fs::read(key.at(SECRET_KEY)).unwrap();
    let words = ["keygen".into(), key.0.clone().into()];
    let error = run(&words, || Ok(key.counts())).unwrap_err().to_string();
    assert!(error.starts_with(&format!("{}: ", key.0.display())), "{error}");
    assert_eq!(fs::read(key.at(SECRET_KEY)).unwrap(), before);
}

#[test]
fn inverse_another_message_does_not_pass_with_the_signature() {
    let key = TestKey::new("inverse");
    let signature = key.sign(b"one").unwrap();
    assert!(!key.accepts(b"two", &signature));
}

#[test]
fn derived_each_signature_uses_up_one_leaf() {
    let key = TestKey::new("derived");
    for expected in 0..4 {
        assert_eq!(key.counter(), expected);
        key.sign(b"message").unwrap();
    }
}

/// Ten programs that sign at once wait for each other: no leaf is used twice.
#[test]
fn derived_signers_at_once_use_ten_leaves() {
    let key = TestKey::new("at-once");
    let signatures: Vec<Vec<u8>> = std::thread::scope(|scope| {
        let signers: Vec<_> = (0..10)
            .map(|_| {
                scope.spawn(|| {
                    let structure = structure().unwrap();
                    let folder = KeyFolder::open(&key.0, &key.counts(), structure, LONG_PATIENCE);
                    folder.unwrap().sign(b"one", CONTEXT).unwrap().0
                })
            })
            .collect();
        signers.into_iter().map(|signer| signer.join().unwrap()).collect()
    });
    let mut sizes: Vec<usize> = signatures.iter().map(Vec::len).collect();
    sizes.sort_unstable();
    // Each leaf gives a size of its own.
    assert_eq!(sizes, [548, 564, 580, 596, 612, 628, 644, 660, 677, 693]);
    assert_eq!(key.counter(), 10);
}

/// A key of three numbers only: the signatures after them are long, and good.
#[test]
fn derived_a_key_goes_on_when_its_numbers_are_used() {
    let key = TestKey::with_depth("used", 2);
    let sizes: Vec<usize> = (0..3).map(|_| key.sign(b"one").unwrap().len()).collect();
    assert_eq!(sizes, [548, 564, 564]);
    assert_eq!(key.why_long(), NoState::AllUsed);
    assert_eq!(key.why_long(), NoState::SinceBefore);
}

#[test]
fn derived_the_program_says_which_kind_it_made_and_verified() {
    let key = TestKey::new("kinds");
    fs::write(key.at("file"), "a certificate").unwrap();
    let command = |verb: &str, names: &[&str]| {
        let paths = names.iter().map(|name| key.at(name).into_os_string());
        let folder = format!("{}{}", key.0.display(), std::path::MAIN_SEPARATOR);
        let words: Vec<OsString> = [OsString::from(verb)].into_iter().chain(paths).collect();
        let alone = |text: String| text.replace(&folder, "");
        run(&words, || Ok(key.counts())).map(alone).map_err(|error| alone(error.to_string()))
    };
    let first = command("sign", &["", "file", "sig-1"]).unwrap();
    assert_eq!(first, "sig-1: 548 bytes, 255 short signatures left");
    let good = "file: a good signature, made with a state";
    assert_eq!(command("verify", &[PUBLIC_KEY, "file", "sig-1"]).unwrap(), good);

    fs::remove_file(key.at(STATE)).unwrap();
    let second = command("sign", &["", "file", "sig-2"]).unwrap();
    assert_eq!(second, "sig-2: 5777 bytes, a long signature: the state is lost or damaged");
    let good = "file: a good signature, made without a state";
    assert_eq!(command("verify", &[PUBLIC_KEY, "file", "sig-2"]).unwrap(), good);

    let there = "sig-2: there is a file of this name already: take another name";
    assert_eq!(command("sign", &["", "file", "sig-2"]), Err(there.to_owned()));
    fs::write(key.at("file"), "another").unwrap();
    let not_this = "file: this signature is not that of this message, in this context, by this key";
    assert_eq!(command("verify", &[PUBLIC_KEY, "file", "sig-1"]), Err(not_this.to_owned()));
    assert_eq!(command("keygen", &[]), Err(USAGE.to_owned()));
}

#[cfg(unix)]
#[test]
fn derived_nobody_else_reads_the_key_or_its_state() {
    use std::os::unix::fs::PermissionsExt;
    let key = TestKey::new("private");
    let modes = || {
        [SECRET_KEY, STATE, WITNESS]
            .map(|name| fs::metadata(key.at(name)).unwrap().permissions().mode() & 0o777)
    };
    assert_eq!(modes(), [0o600; 3]);
    key.sign(b"one").unwrap();
    assert_eq!(modes(), [0o600; 3]);
}

/// The counts are not beside the key, whatever the variables of the system say: a backup of the folder where one works would bring back both, and
/// a number of the key would sign twice.
#[test]
fn breaking_a_variable_that_is_empty_or_relative_does_not_put_the_counts_beside_the_key() {
    let absolute = |name: &str| std::env::temp_dir().join(name);
    let of_the_account = absolute("ana").join(".local/state/signing-counts");
    for of_the_system in ["", ".", "state", "../state"] {
        let counts = key_folder::counts_in(Some(of_the_system.into()), Some(absolute("ana")));
        assert_eq!(counts, Ok(of_the_account.clone()), "{of_the_system:?}");
    }
    let chosen = key_folder::counts_in(Some(absolute("chosen")), Some(absolute("ana")));
    assert_eq!(chosen, Ok(absolute("chosen").join("signing-counts")));
    let nowhere = "this account has no folder of its own to keep the counts in".to_owned();
    for home in [None, Some(PathBuf::new()), Some("ana".into())] {
        assert_eq!(key_folder::counts_in(None, home), Err(nowhere.clone()));
    }
}

/// Two places of a computer: one where every account may make a folder, and one of this account alone.
struct Places(PathBuf);

impl Places {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("folder-apart-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join("of-all")).unwrap();
        Self(root)
    }

    fn of_all(&self, name: &str) -> PathBuf {
        self.0.join("of-all").join(name)
    }

    fn folder(&self) -> PathBuf {
        let own = self.0.join("of-ana");
        crate::held_file::folder_apart(&self.0.join("of-all"), &own, "ana").unwrap()
    }
}

impl Drop for Places {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// On Windows, the counts are out of the folder of the account, in a place where each account may write.
#[test]
fn passing_the_folder_apart_is_the_same_each_time_and_closed_to_the_others() {
    let places = Places::new("passing");
    let folder = places.folder();
    assert_eq!(folder, places.of_all("ana"));
    fs::write(folder.join("count"), "7").unwrap();
    assert_eq!(places.folder(), folder);
    assert_eq!(fs::read(folder.join("count")).unwrap(), b"7");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(folder).unwrap().permissions().mode() & 0o777, 0o700);
    }
}

/// Another account made it first: it could take our counts back, and a number of the key would sign twice.
#[test]
fn breaking_a_folder_that_somebody_else_made_under_our_name_is_not_ours() {
    let places = Places::new("before-us");
    fs::create_dir(places.of_all("ana")).unwrap();
    fs::write(places.of_all("ana-2"), "a file").unwrap();
    assert_eq!(places.folder(), places.of_all("ana-3"));
    assert_eq!(places.folder(), places.of_all("ana-3"));
}

/// We erased ours, as the page says, and somebody took its name.
#[test]
fn breaking_a_folder_that_took_the_name_of_ours_is_not_ours() {
    let places = Places::new("after-us");
    let ours = places.folder();
    for mark in [None, Some(""), Some("0123456789abcdef0123456789abcdef")] {
        fs::remove_dir_all(places.folder()).unwrap();
        fs::create_dir_all(&ours).unwrap();
        if let Some(mark) = mark {
            fs::write(ours.join("made-by"), mark).unwrap();
        }
        assert_eq!(places.folder(), places.of_all("ana-2"), "{mark:?}");
    }
}

/// A disk changed what we noted, or somebody removed it: the folder of before stays as it is, and another one is made.
#[test]
fn neutral_a_note_that_is_lost_touches_nothing_of_the_folder_before() {
    let places = Places::new("lost-note");
    let before = places.folder();
    fs::write(before.join("count"), "7").unwrap();
    let note = places.0.join("of-ana/ana.apart");
    for (number, content) in [(2, None), (3, Some("no line")), (4, Some("a mark\nana"))] {
        fs::remove_file(&note).unwrap();
        if let Some(content) = content {
            fs::write(&note, content).unwrap();
        }
        assert_eq!(places.folder(), places.of_all(&format!("ana-{number}")), "{content:?}");
    }
    assert_eq!(fs::read(before.join("count")).unwrap(), b"7");
}

/// What a backup puts back is the account, and this folder is not in it.
#[test]
fn inverse_the_folder_apart_stays_as_it_is_when_the_account_goes_back() {
    let places = Places::new("goes-back");
    let folder = places.folder();
    let note = places.0.join("of-ana/ana.apart");
    let of_yesterday = fs::read(&note).unwrap();
    fs::write(folder.join("count"), "8").unwrap();
    fs::remove_dir_all(places.0.join("of-ana")).unwrap();
    fs::create_dir(places.0.join("of-ana")).unwrap();
    fs::write(note, of_yesterday).unwrap();
    assert_eq!(fs::read(places.folder().join("count")).unwrap(), b"8");
}

/// With two folders, each would have its own counts.
#[test]
fn derived_programs_that_start_together_have_one_folder() {
    let places = Places::new("together");
    let found: Vec<PathBuf> = std::thread::scope(|scope| {
        let programs: Vec<_> = (0..8).map(|_| scope.spawn(|| places.folder())).collect();
        programs.into_iter().map(|program| program.join().unwrap()).collect()
    });
    assert_eq!(found, vec![places.of_all("ana"); 8]);
}

/// The programs that close the folder are those of Windows, whatever a variable says.
#[cfg(windows)]
#[test]
fn breaking_a_folder_of_windows_that_is_on_no_disk_starts_nothing() {
    let programs = |root: Option<&str>| {
        crate::held_file::programs_of_windows(root.map(Into::into))
            .map_err(|error| error.to_string())
    };
    assert_eq!(programs(Some("C:\\Windows")), Ok(PathBuf::from("C:\\Windows\\System32")));
    let refusal = Err("SystemRoot does not name the folder of Windows".to_owned());
    for root in [
        None,
        Some(""),
        Some("."),
        Some("Windows"),
        Some("C:Windows"),
        Some("\\Windows"),
        Some("\\\\server\\share"),
    ] {
        assert_eq!(programs(root), refusal, "{root:?}");
    }
}

/// A service without a folder of its own read "Read-only file system", and not what to do.
#[cfg(unix)]
#[test]
fn breaking_an_account_that_cannot_keep_its_counts_is_told_where_to_put_them() {
    let key = TestKey::new("nowhere");
    let a_file = key.at(SECRET_KEY);
    let error = KeyFolder::create(&key.at("other"), &a_file.join("counts"), key.structure());
    let words = error.unwrap_err().to_string();
    let advice =
        "This account keeps its counts there: for a service, give another folder in XDG_STATE_HOME";
    assert_eq!(
        words,
        format!("{}/counts: Not a directory (os error 20). {advice}", a_file.display())
    );
}

/// A shop that sells all day keeps its folder open: the tree of the key is made once, and the signatures are those that the crate gives without it.
#[test]
fn derived_a_folder_that_stays_open_signs_as_one_that_is_opened_each_time() {
    let key = TestKey::new("stays-open");
    let secret_key = read_secret_key(&key.at(SECRET_KEY), key.structure()).unwrap();
    let mut expected = StateRecord::new(&secret_key).unwrap();
    let mut open = KeyFolder::open(&key.0, &key.counts(), key.structure(), Duration::ZERO).unwrap();
    for number in 0..5_u64 {
        let message = format!("certificate {number}");
        let (signature, kind) = open.sign(message.as_bytes(), CONTEXT).unwrap();
        assert_eq!(kind, Kind::Short { left: 255 - number });
        let place = expected.reserve(&secret_key).unwrap();
        let alone = sign_stateful(message.as_bytes(), CONTEXT, &secret_key, place).unwrap();
        assert_eq!(signature, alone.as_bytes());
    }
    drop(open);
    // The next one, after a new start, goes on from there.
    let (_, kind) = key.sign_and_tell(b"certificate 5").unwrap();
    assert_eq!(kind, Kind::Short { left: 250 });
}

/// Asking how to call it, or checking what somebody signed, made a folder for the counts of this account on Windows.
#[test]
fn neutral_only_a_key_that_signs_asks_where_its_counts_are() {
    let key = TestKey::new("nobody-counts");
    let [file, signature] = ["file", "signature"].map(|name| key.at(name));
    fs::write(&file, "a certificate").unwrap();
    let command = |verb: &str, paths: [&Path; 3]| {
        let paths = paths.map(|path| path.as_os_str().to_owned());
        [OsString::from(verb)].into_iter().chain(paths).collect::<Vec<_>>()
    };
    run(&command("sign", [&key.0, &file, &signature]), || Ok(key.counts())).unwrap();
    let nobody_counts = || Err("nothing is counted here".to_owned());
    let verified = run(&command("verify", [&key.at(PUBLIC_KEY), &file, &signature]), nobody_counts);
    assert!(verified.unwrap().ends_with(": a good signature, made with a state"));
    assert_eq!(run(&["--help".into()], nobody_counts).unwrap_err().to_string(), USAGE);
}
