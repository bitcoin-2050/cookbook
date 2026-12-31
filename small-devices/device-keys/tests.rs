use super::*;
use key_files::{KeptFile, rename_alone};
use sealed::{Kept, KeyBytes, Refusal};

struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("device-keys-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn run(&self, command: &str, devices: &[&str]) -> Result<String, String> {
        let folder = self.0.to_str().unwrap();
        let told = run(&[&[command, folder], devices].concat());
        told.map(|lines| lines.join("\n")).map_err(|error| error.to_string())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_each_device_has_a_key_of_its_own() {
    let folder = TestFolder::new("passing");
    folder.run("new", &["drone-2"]).unwrap();
    folder.run("new", &["drone-1"]).unwrap();
    assert_eq!(folder.run("list", &[]).unwrap(), "drone-1\ndrone-2");
    let keys = ["drone-1.key", "drone-2.key"].map(|name| fs::read(folder.path(name)).unwrap());
    assert!(keys.iter().all(|key| key.len() == 32 + 4) && keys[0] != keys[1]); // and a check
}

#[test]
fn breaking_a_key_is_never_written_over() {
    let folder = TestFolder::new("over");
    folder.run("new", &["drone-1"]).unwrap();
    let key = fs::read(folder.path("drone-1.key")).unwrap();
    let error = folder.run("new", &["drone-1"]).unwrap_err();
    let path = folder.path("drone-1.key");
    let expected = "there is a key already, and it is never written over";
    assert_eq!(error, format!("{}: {expected}", path.display()));
    assert_eq!(fs::read(folder.path("drone-1.key")).unwrap(), key);
}

/// A key has its name once it is whole. What a program that was stopped had written of it waits under another name, and goes with the next one, or with the
/// device: it may be a second name of the key.
#[test]
fn inverse_what_a_stopped_program_left_of_a_key_goes_with_it() {
    let folder = TestFolder::new("stopped");
    let left = "drone-1.key.0f3c5a7e9b1d2468.unfinished";
    let of_others = ["drone-10.key.0f3c5a7e9b1d2468.unfinished", "drone-1.key.saved"];
    for name in [&of_others[..], &[left]].concat() {
        fs::write(folder.path(name), [7; 20]).unwrap();
    }
    assert!(folder.run("list", &[]).unwrap().ends_with(": no device"));
    folder.run("new", &["drone-1"]).unwrap();
    assert_eq!(files(&folder), ["drone-1.key", "drone-1.key.saved", of_others[0]]);
    fs::hard_link(folder.path("drone-1.key"), folder.path(left)).unwrap();
    folder.run("forget", &["drone-1"]).unwrap();
    assert_eq!(files(&folder), ["drone-1.key.saved", of_others[0]]);
}

/// `cp` or a copy of the folder opened a key to every account of the computer: any of them could speak as the device.
#[cfg(unix)]
#[test]
fn breaking_a_key_that_others_can_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;

    let folder = TestFolder::new("others");
    folder.run("new", &["drone-1"]).unwrap();
    let path = folder.path("drone-1.key");
    let expected = format!("{0}: others can read this key: chmod 600 {0}", path.display());
    for (mode, refusal) in [(0o644, Some(&expected)), (0o640, Some(&expected)), (0o600, None)] {
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(folder.run("list", &[]).err().as_ref(), refusal, "{mode:o}");
    }
}

/// Most USB sticks know no second name for a file: the other way to give a name does not write over a key either.
#[test]
fn neutral_a_name_is_given_on_every_disk_and_never_taken_from_another() {
    let folder = TestFolder::new("stick");
    let (unfinished, key) = (folder.path("unfinished"), folder.path("drone-1.key"));
    fs::write(&unfinished, "the first").unwrap();
    rename_alone(&unfinished, &key).unwrap();
    fs::write(&unfinished, "the second").unwrap();
    let refusal = rename_alone(&unfinished, &key).unwrap_err();
    assert_eq!(refusal.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&key).unwrap(), "the first");
}

/// `device-keys new drones -h` made a key for a device called `-h`.
#[test]
fn breaking_an_option_is_no_name_for_a_device() {
    let folder = TestFolder::new("options");
    for name in ["-h", "--help", "-"] {
        let error = folder.run("new", &[name]).unwrap_err();
        assert_eq!(error, format!("{name:?}: a name starts with a letter, a digit or _"));
    }
    assert!(!folder.path("-h.key").exists());
    folder.run("new", &["gate-2"]).unwrap();
}

#[test]
fn breaking_a_name_that_leaves_the_folder_is_refused() {
    let folder = TestFolder::new("names");
    for name in ["../drone", "", "a/b", ".hidden", "drone 1"] {
        let error = folder.run("new", &[name]).unwrap_err();
        assert_eq!(error, format!("{name:?}: a name takes letters, digits, - and _"));
        assert_eq!(folder.run("forget", &[name]).unwrap_err(), error);
    }
    assert_eq!(folder.run("list", &[]).unwrap(), format!("{}: no device", folder.0.display()));
}

#[test]
fn breaking_a_file_that_is_no_key_is_said() {
    let folder = TestFolder::new("no-key");
    for bytes in [&b"short"[..], &[0xFF; 32]] {
        fs::write(folder.path("drone-1.key"), bytes).unwrap();
        let error = folder.run("list", &[]).unwrap_err();
        let path = folder.path("drone-1.key");
        assert_eq!(error, format!("{}: this is no key of 32 bytes", path.display()));
    }
}

/// A file that a cut of power left empty: the devices beside it are still there.
#[test]
fn breaking_a_file_that_is_no_key_does_not_hide_the_others() {
    let folder = TestFolder::new("hides");
    for device in ["drone-1", "drone-3"] {
        folder.run("new", &[device]).unwrap();
    }
    fs::write(folder.path("drone-2.key"), b"").unwrap();
    let Listed { devices, faults } = devices(folder.0.to_str().unwrap()).unwrap();
    assert_eq!(devices, ["drone-1", "drone-3"]);
    let path = folder.path("drone-2.key");
    assert_eq!(faults, [format!("{}: this is no key of 32 bytes", path.display())]);
    assert_eq!(folder.run("list", &[]).unwrap_err(), faults[0]);
}

#[test]
fn neutral_forgetting_one_device_leaves_the_others() {
    let folder = TestFolder::new("neutral");
    for device in ["drone-1", "drone-2"] {
        folder.run("new", &[device]).unwrap();
    }
    let key = fs::read(folder.path("drone-2.key")).unwrap();
    folder.run("forget", &["drone-1"]).unwrap();
    assert_eq!(folder.run("list", &[]).unwrap(), "drone-2");
    assert_eq!(fs::read(folder.path("drone-2.key")).unwrap(), key);
    assert!(folder.run("forget", &["drone-1"]).is_err());
}

/// What the device `gate` says, from its pairing key on.
fn device(folder: &TestFolder) -> Sealer<Nowhere> {
    let key = read_key(&folder.path("gate.key")).unwrap();
    Sealer::new(first_key(&key).unwrap(), Nowhere)
}

/// The program at home starts: what it knows of `gate` is in the folder.
fn home(folder: &TestFolder) -> Home {
    Home::start(&folder.path("gate.key")).unwrap()
}

fn take(home: &mut Home, message: &[u8]) -> Result<Vec<u8>, Refusal> {
    home.take(message).map_err(|error| *error.downcast().unwrap())
}

/// The copy of a file of ours, that its owner alone reads, as it was.
fn put_back(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
    #[cfg(unix)]
    fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
}

/// The names of what is in the folder.
fn files(folder: &TestFolder) -> Vec<String> {
    let entries = fs::read_dir(&folder.0).unwrap();
    let mut names: Vec<String> =
        entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// The present key of a line goes through a restart, and a cut of power leaves a whole one.
#[test]
fn inverse_the_key_of_a_line_is_read_back_from_its_file() {
    let folder = TestFolder::new("line");
    folder.run("new", &["gate"]).unwrap();
    let mut gate = device(&folder);
    let messages: Vec<Vec<u8>> = (0..3).map(|_| gate.seal(b"a").unwrap()).collect();
    for message in &messages[..2] {
        fs::write(folder.path("gate.key.from-device.unfinished"), b"half a").unwrap();
        assert_eq!(take(&mut home(&folder), message), Ok(b"a".to_vec()));
        assert_eq!(take(&mut home(&folder), message), Err(Refusal::AlreadySeen));
    }
    assert_eq!(take(&mut home(&folder), &messages[2]), Ok(b"a".to_vec()));
    assert_eq!(files(&folder), ["gate.key", "gate.key.from-device", "gate.key.from-device.lock"]);
    assert_eq!(folder.run("list", &[]).unwrap(), "gate");

    let Home { opener, mut kept } = home(&folder);
    fs::remove_dir_all(&folder.0).unwrap();
    assert!(kept.write(opener.saved()).is_err());
}

/// The file that is all of a line: `beside` does not need it, and another page of the book does.
#[test]
fn inverse_a_line_alone_is_read_back_from_its_file() {
    let folder = TestFolder::new("alone");
    let key = key_files::new_key(&folder.path("gate.key")).unwrap();
    let first = key.start(Direction::FromDevice, 1).unwrap();
    let mut gate = Sealer::new(first.clone(), Nowhere);
    let line = || KeptFile(folder.path("gate.line"));
    assert!(line().saved().unwrap().is_none());
    let mut opener = Opener::at_home(first);
    for _ in 0..2 {
        fs::write(folder.path("gate.line.unfinished"), b"half a").unwrap();
        let message = gate.seal(b"a").unwrap();
        opener.open(&message).unwrap();
        opener.answer(b"", &mut line()).unwrap();
        opener = Opener::at_home(line().saved().unwrap().unwrap());
        assert_eq!(opener.open(&message), Err(Refusal::AlreadySeen));
    }
    assert_eq!(files(&folder), ["gate.key", "gate.line"]);

    fs::write(folder.path("gate.line"), b"something else").unwrap();
    let error = line().saved().err().unwrap().to_string();
    assert_eq!(error, format!("{}: this is no key of a line", folder.path("gate.line").display()));
}

/// The thief has the key that `gate` had, and the program at home had heard it.
#[test]
fn breaking_a_stolen_device_does_not_pass_for_the_new_one_of_its_name() {
    /// What stays of the old `gate` when the new one is paired, whatever stopped in between.
    type Left = fn(&TestFolder, &mut Home);
    let whole: Left = |folder, _| {
        folder.run("forget", &["gate"]).unwrap();
        folder.run("new", &["gate"]).unwrap();
    };
    let forget_was_stopped: Left = |folder, _| {
        fs::remove_file(folder.path("gate.key")).unwrap();
        folder.run("new", &["gate"]).unwrap();
    };
    let new_was_stopped: Left = |folder, _| {
        let line = fs::read(folder.path("gate.key.from-device")).unwrap();
        folder.run("forget", &["gate"]).unwrap();
        folder.run("new", &["gate"]).unwrap();
        put_back(&folder.path("gate.key.from-device"), &line);
    };
    // The program at home was not told, and writes what it knows once more.
    let home_still_runs: Left = |folder, home| {
        folder.run("forget", &["gate"]).unwrap();
        folder.run("new", &["gate"]).unwrap();
        home.kept.write(home.opener.saved()).unwrap();
    };
    for left in [whole, forget_was_stopped, new_was_stopped, home_still_runs] {
        let folder = TestFolder::new("stolen");
        folder.run("new", &["gate"]).unwrap();
        let mut stolen = device(&folder);
        let mut before = home(&folder);
        for _ in 0..3 {
            assert_eq!(take(&mut before, &stolen.seal(b"a").unwrap()), Ok(b"a".to_vec()));
        }
        left(&folder, &mut before);
        let mut again = device(&folder);
        let mut home = home(&folder);
        assert_eq!(take(&mut home, &stolen.seal(b"open").unwrap()), Err(Refusal::WrongSeal));
        assert_eq!(take(&mut home, &again.seal(b"here").unwrap()), Ok(b"here".to_vec()));
    }
}

#[test]
fn passing_the_story_of_the_gate_ends_well_twice() {
    let folder = TestFolder::new("story");
    for _ in 0..2 {
        let told = folder.run("try", &[]).unwrap();
        assert!(told.ends_with(
            "the thief says: refused, changed on the way, or not from the other end\nthe new gate says: closed"
        ));
        assert!(files(&folder).is_empty());
    }
}

/// Stopped between the key and its line, `forget` is called again, and ends its work.
#[test]
fn inverse_forgetting_leaves_nothing_of_the_device() {
    for stopped in [false, true] {
        let folder = TestFolder::new("leaves");
        folder.run("new", &["gate"]).unwrap();
        take(&mut home(&folder), &device(&folder).seal(b"a").unwrap()).unwrap();
        fs::write(folder.path("gate.key.to-device"), b"half").unwrap();
        fs::write(folder.path("gate.key.from-device.unfinished"), b"half").unwrap();
        fs::write(folder.path("gate.csv"), b"the readings").unwrap();
        if stopped {
            fs::remove_file(folder.path("gate.key")).unwrap();
        }
        folder.run("forget", &["gate"]).unwrap();
        assert_eq!(files(&folder), ["gate.csv"]);
        let path = folder.path("gate.key");
        let error = folder.run("forget", &["gate"]).unwrap_err();
        assert_eq!(error, format!("{}: there is no such key", path.display()));
    }
}

#[test]
fn breaking_a_line_that_is_cut_is_not_begun_again() {
    let folder = TestFolder::new("cut-line");
    folder.run("new", &["gate"]).unwrap();
    take(&mut home(&folder), &device(&folder).seal(b"a").unwrap()).unwrap();
    let path = folder.path("gate.key.from-device");
    let line = fs::read(&path).unwrap();
    for length in [0, 20, 32, 100, 200] {
        fs::write(&path, &line[..length]).unwrap();
        let begun = KeptLine::beside(&folder.path("gate.key"), Direction::FromDevice, 1);
        let error = begun.err().unwrap().to_string();
        assert_eq!(error, format!("{}: this is no key of a line", path.display()));
    }
}

/// One bit turned on the disk of the ground. The key was another one, and each message of the drone passed for that of a stranger. In the file of a line, it
/// was worse: the line began again, and took the messages of last week a second time.
#[test]
fn breaking_a_key_or_a_line_with_one_wrong_bit_is_told() {
    let folder = TestFolder::new("wrong-bit");
    folder.run("new", &["gate"]).unwrap();
    let mut gate = device(&folder);
    let message = gate.seal(b"a").unwrap();
    assert_eq!(take(&mut home(&folder), &message), Ok(b"a".to_vec()));
    let (key, line) = (folder.path("gate.key"), folder.path("gate.key.from-device"));
    let changed = "this key was changed on the disk: take the copy that you saved";
    for (path, refused) in [
        (&key, format!("{}: {changed}", key.display())),
        (&line, format!("{}: this is no key of a line", line.display())),
    ] {
        let whole = fs::read(path).unwrap();
        for place in 0..whole.len() {
            let mut damaged = whole.clone();
            damaged[place] ^= 1 << (place % 8);
            fs::write(path, damaged).unwrap();
            let start = Home::start(&key).err().map(|error| error.to_string());
            assert_eq!(start.as_deref(), Some(refused.as_str()), "byte {place}");
        }
        fs::write(path, whole).unwrap();
    }
    assert_eq!(take(&mut home(&folder), &message), Err(Refusal::AlreadySeen));
}

/// What `start` says of the line of the gate, when it refuses it.
fn refusal_of(folder: &TestFolder) -> Option<String> {
    Home::start(&folder.path("gate.key")).err().map(|error| error.to_string())
}

/// The one file where this account counts what the gate said: a test has its folder for itself, and all of them have one account.
fn count_named_in(refusal: &str) -> PathBuf {
    let (_, path) = refusal.split_once("by its number, remove ").unwrap();
    PathBuf::from(path.split_once(": the line goes on").unwrap().0)
}

/// The folder is put back as it was yesterday, and somebody who recorded the "open" of today says it again.
#[test]
fn breaking_an_old_copy_of_a_line_is_refused() {
    let folder = TestFolder::new("old-copy");
    folder.run("new", &["gate"]).unwrap();
    let mut gate = device(&folder);
    let [first, late, open] = [b"a", b"b", b"c"].map(|said| gate.seal(said).unwrap());
    take(&mut home(&folder), &first).unwrap();
    let line = folder.path("gate.key.from-device");
    let yesterday = fs::read(&line).unwrap();
    take(&mut home(&folder), &open).unwrap();
    let before_the_late_one = fs::read(&line).unwrap();
    take(&mut home(&folder), &late).unwrap();
    let today = fs::read(&line).unwrap();

    for old_copy in [Some(yesterday), Some(before_the_late_one), None] {
        match old_copy {
            Some(old_copy) => put_back(&line, &old_copy),
            None => fs::remove_file(&line).unwrap(), // the copy of the day of the pairing
        }
        let refusal = refusal_of(&folder).unwrap();
        let why =
            "this is an old copy of the line, and what came since would be taken a second time";
        let expected =
            format!("{}: {why}. Give this device a new key. If this end", line.display());
        assert!(refusal.starts_with(&expected), "{refusal}");
        assert!(!count_named_in(&refusal).starts_with(folder.path("")), "{refusal}");
    }
    put_back(&line, &today);
    assert_eq!(refusal_of(&folder), None);
    assert_eq!(take(&mut home(&folder), &open), Err(Refusal::AlreadySeen));
}

/// A server whose table has each message under its number loses nothing with an old copy: what comes twice counts once.
#[test]
fn inverse_whoever_removes_the_count_goes_on_from_the_copy() {
    let folder = TestFolder::new("goes-on");
    folder.run("new", &["gate"]).unwrap();
    let mut gate = device(&folder);
    take(&mut home(&folder), &gate.seal(b"a").unwrap()).unwrap();
    let line = folder.path("gate.key.from-device");
    let yesterday = fs::read(&line).unwrap();
    let message = gate.seal(b"b").unwrap();
    take(&mut home(&folder), &message).unwrap();
    fs::write(&line, yesterday).unwrap();
    fs::remove_file(count_named_in(&refusal_of(&folder).unwrap())).unwrap();
    assert_eq!(take(&mut home(&folder), &message), Ok(b"b".to_vec()));
}

/// The gate and the house play on one computer: each has its folder, its line and its count. A folder that is moved goes on.
#[test]
fn neutral_a_line_in_another_folder_has_a_count_of_its_own() {
    let [house, gate] = ["count-of-the-house", "count-of-the-gate"].map(TestFolder::new);
    house.run("new", &["gate"]).unwrap();
    fs::copy(house.path("gate.key"), gate.path("gate.key")).unwrap();
    let start = || KeptLine::beside(&gate.path("gate.key"), Direction::FromDevice, 1).unwrap();
    for number in 0..3 {
        let (saved, kept) = start();
        // The gate writes a number that is further than its last message: the house is behind, and that is no old copy.
        let message = Sealer::new(saved, kept).seal(&[number]).unwrap();
        assert_eq!(take(&mut home(&house), &message), Ok(vec![number]));
    }
    let moved = TestFolder::new("count-moved");
    for name in ["gate.key", "gate.key.from-device"] {
        fs::rename(house.path(name), moved.path(name)).unwrap();
    }
    assert_eq!(refusal_of(&moved), None);
}

/// A cut of power between the line and its count leaves the count behind, by one. One of its two numbers may be cut too.
#[test]
fn passing_a_cut_of_power_near_the_count_stops_nobody() {
    let folder = TestFolder::new("cut-count");
    folder.run("new", &["gate"]).unwrap();
    let mut gate = device(&folder);
    let line = folder.path("gate.key.from-device");
    take(&mut home(&folder), &gate.seal(b"a").unwrap()).unwrap();
    let yesterday = fs::read(&line).unwrap();
    take(&mut home(&folder), &gate.seal(b"b").unwrap()).unwrap();
    let today = fs::read(&line).unwrap();
    fs::write(&line, yesterday).unwrap();
    let count = count_named_in(&refusal_of(&folder).unwrap());
    fs::write(&line, &today).unwrap();
    let whole = fs::read(&count).unwrap();
    for length in [0, 20, 36, 44] {
        fs::write(&count, &whole[..length]).unwrap();
        assert_eq!(refusal_of(&folder), None, "{length} bytes");
    }
    // The mark of the pairing and its check, then the two numbers and theirs.
    for (place, is_told) in [(5, true), (38, false), (46, false)] {
        let mut damaged = whole.clone();
        damaged[place] ^= 4;
        fs::write(&count, damaged).unwrap();
        let changed = "this count was changed on the disk. Give this device a new key";
        let expected = is_told.then(|| format!("{}: {changed}", count.display()));
        assert_eq!(refusal_of(&folder), expected, "byte {place}");
    }
}

/// A folder of the account that is not whole, or that starts from here, would put the counts beside the keys.
#[test]
fn derived_the_counts_are_apart_from_the_keys_and_go_with_them() {
    let root = std::env::temp_dir();
    let of_the_account = root.join(".local/state/line-counts");
    let counts = |system: &str, home: &Path| {
        key_files::counts_in(Some(PathBuf::from(system)), Some(home.to_path_buf()))
    };
    assert_eq!(counts(root.to_str().unwrap(), &root), Ok(root.join("line-counts")));
    assert_eq!(counts("", &root), Ok(of_the_account.clone()));
    assert_eq!(counts("state", &root), Ok(of_the_account));
    let nowhere = "this account has no folder of its own to keep the counts in";
    assert_eq!(counts("", Path::new("here")), Err(nowhere.to_owned()));

    let folder = TestFolder::new("count-forgotten");
    folder.run("new", &["gate"]).unwrap();
    let line = folder.path("gate.key.from-device");
    let mut gate = device(&folder);
    take(&mut home(&folder), &gate.seal(b"a").unwrap()).unwrap();
    fs::remove_file(line).unwrap();
    let count = count_named_in(&refusal_of(&folder).unwrap());
    assert!(count.exists());
    folder.run("forget", &["gate"]).unwrap();
    assert!(!count.exists());
}

/// Bytes that you drew yourself, as `head -c 32 /dev/urandom > gate.key` does, are a key too, once the file is closed to the others.
#[test]
fn neutral_a_key_of_yours_without_a_check_is_taken() {
    let folder = TestFolder::new("yours");
    let path = folder.path("gate.key");
    fs::write(&path, (0..32).collect::<Vec<u8>>()).unwrap();
    #[cfg(unix)]
    fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    assert_eq!(folder.run("list", &[]).unwrap(), "gate");
}

/// The present key of a line says as much as the key of the device: whoever reads it speaks as the device, or reads what it says.
#[cfg(unix)]
#[test]
fn breaking_a_line_that_others_can_read_is_refused() {
    let folder = TestFolder::new("open-line");
    folder.run("new", &["gate"]).unwrap();
    let mut gate = device(&folder);
    take(&mut home(&folder), &gate.seal(b"a").unwrap()).unwrap();
    let line = folder.path("gate.key.from-device");
    fs::set_permissions(&line, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
    let advice = format!("others can read this key: chmod 600 {}", line.display());
    assert!(refusal_of(&folder).unwrap().ends_with(&advice));
    put_back(&line, &fs::read(&line).unwrap());
    assert_eq!(take(&mut home(&folder), &gate.seal(b"b").unwrap()).unwrap(), b"b");
}

/// Two that seal with one line would give one number to two messages.
#[test]
fn breaking_a_second_program_does_not_take_the_same_line() {
    let folder = TestFolder::new("second");
    folder.run("new", &["gate"]).unwrap();
    let beside = |direction| KeptLine::beside(&folder.path("gate.key"), direction, 1);
    let refused = |direction| beside(direction).err().map(|error| error.to_string());
    let first = beside(Direction::FromDevice).unwrap();
    let path = folder.path("gate.key.from-device");
    let expected = format!("{}: another program is at work with this line", path.display());
    assert_eq!(refused(Direction::FromDevice), Some(expected));
    assert_eq!(refused(Direction::ToDevice), None);
    drop(first);
    assert_eq!(refused(Direction::FromDevice), None);
}

/// `john.doe` and `john.smith`, and the two directions of one device: four lines, four files.
#[test]
fn neutral_each_line_has_a_file_of_its_own() {
    let folder = TestFolder::new("names-of-lines");
    let mut lines: Vec<(Saved, KeptLine)> = Vec::new();
    for name in ["john.doe", "john.smith"] {
        key_files::new_key(&folder.path(name)).unwrap();
        for direction in [Direction::FromDevice, Direction::ToDevice] {
            lines.push(KeptLine::beside(&folder.path(name), direction, 1).unwrap());
        }
    }
    for (saved, kept) in &mut lines {
        kept.write(saved).unwrap();
    }
    assert_eq!(files(&folder).len(), 2 + 2 * 4);
}

/// Who finds a line finds the mark of its pairing too: it is no key of this pairing.
#[test]
fn derived_a_mark_names_a_pairing_and_opens_nothing() {
    let key = |byte: u8| PairingKey::new(&[[byte; 16], [2; 16]].concat()).unwrap();
    let mark = key(1).mark().unwrap();
    assert_eq!(key(1).mark().unwrap(), mark);
    assert_ne!(key(3).mark().unwrap(), mark);
    let from_the_mark = PairingKey::new(&mark).unwrap();
    for direction in [Direction::FromDevice, Direction::ToDevice] {
        let message = Sealer::new(key(1).start(direction, 1).unwrap(), Nowhere).seal(b"a").unwrap();
        let as_a_key = Saved::new(&KeyBytes::copied_from(&mark), direction, 1);
        for start in [from_the_mark.start(direction, 1), as_a_key] {
            assert_eq!(Opener::new(start.unwrap()).open(&message), Err(Refusal::WrongSeal));
        }
    }
}

#[test]
fn inverse_a_device_that_comes_back_gets_another_key() {
    let folder = TestFolder::new("inverse");
    folder.run("new", &["drone-1"]).unwrap();
    let key = fs::read(folder.path("drone-1.key")).unwrap();
    folder.run("forget", &["drone-1"]).unwrap();
    folder.run("new", &["drone-1"]).unwrap();
    assert_ne!(fs::read(folder.path("drone-1.key")).unwrap(), key);
}

#[test]
#[cfg(unix)]
fn derived_nobody_else_on_the_computer_reads_a_key() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("derived");
    folder.run("new", &["gate"]).unwrap();
    take(&mut home(&folder), &device(&folder).seal(b"a").unwrap()).unwrap();
    for name in files(&folder) {
        let permissions = fs::metadata(folder.path(&name)).unwrap().permissions();
        assert_eq!(permissions.mode() & 0o777, 0o600, "{name}");
    }

    // Nor the list of the devices, in a folder that the program makes.
    let fleet = folder.path("fleet");
    run(&["new", fleet.to_str().unwrap(), "gate"]).unwrap();
    assert_eq!(fs::metadata(&fleet).unwrap().permissions().mode() & 0o777, 0o700);
}

/// Somebody who may write in this folder knows the names that come next, and puts links there: forgetting a device wrote noise over the file that a
/// link shows, and a link to nothing refused each message.
#[cfg(unix)]
#[test]
fn breaking_a_link_leads_nobody_to_another_file() {
    let folder = TestFolder::new("links");
    let (mine, key) = (folder.path("mine"), folder.path("gate.key"));
    fs::write(&mine, "what I wrote for a year").unwrap();
    let link = |name: &str, to: &Path| std::os::unix::fs::symlink(to, folder.path(name)).unwrap();
    let lines = ["gate.key.from-device", "gate.key.to-device"];
    let names = lines.map(|line| ["", ".unfinished", ".lock"].map(|end| format!("{line}{end}")));
    for to in [mine.as_path(), &folder.path("nothing")] {
        // A new device, then what it says, with the links there before.
        names.iter().flatten().for_each(|name| link(name, to));
        folder.run("new", &["gate"]).unwrap();
        assert_eq!(fs::read_to_string(&mine).unwrap(), "what I wrote for a year");
        link(&names[0][1], to);
        let mut gate = device(&folder);
        take(&mut home(&folder), &gate.seal(b"closed").unwrap()).unwrap();
        for name in names.iter().flatten().filter(|name| !folder.path(name).exists()) {
            fs::remove_file(folder.path(name)).ok();
            link(name, to);
        }
        folder.run("forget", &["gate"]).unwrap();
        assert_eq!(files(&folder), ["mine"]);
        assert_eq!(fs::read_to_string(&mine).unwrap(), "what I wrote for a year");
    }
    // The key itself: the one that the link shows would stay, and the thief with it.
    fs::rename(&mine, folder.path("elsewhere")).unwrap();
    link("gate.key", &folder.path("elsewhere"));
    let refusal = folder.run("forget", &["gate"]).unwrap_err();
    assert_eq!(refusal, format!("{}: this is a link: forget the key that it shows", key.display()));
    let left = fs::read_to_string(folder.path("elsewhere")).unwrap();
    assert_eq!(left, "what I wrote for a year");
}
