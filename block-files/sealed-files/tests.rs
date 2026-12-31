use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use bitcoin2050_block_files::BlockHash;
use bitcoin2050_primitives::Sha256;

use super::*;

#[path = "../../primitives/shared/python.rs"]
mod python;

/// A register and some files, removed at the end.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("sealed-files-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (file, content) in [("contract.txt", "ten thousand"), ("photo.raw", "a door")] {
            fs::write(folder.join(file), content).unwrap();
        }
        Self(folder)
    }

    fn register(&self) -> PathBuf {
        self.0.join("register")
    }

    fn add(&self, name: &str, now: u32) -> BlockHash {
        let mut register = Register::open(&self.register()).unwrap();
        let entry = register.entry_of(self.0.join(name)).unwrap();
        register.add(entry, now).unwrap();
        register.keep().unwrap().pop().unwrap().seal
    }

    /// Adds both files, and gives the last seal.
    fn seal_both(&self) -> BlockHash {
        self.add("contract.txt", 1_000);
        self.add("photo.raw", 2_000)
    }

    /// The lines that the program shows, or its refusal.
    fn check(&self, seal: &BlockHash) -> Result<Vec<String>, String> {
        let mut lines = Vec::new();
        let outcome = check(&self.register(), seal, |checked| {
            lines.push(line_of(&checked));
            Ok(())
        });
        outcome.map(|_| lines).map_err(|error| error.to_string())
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Whoever must believe a register in twenty years does without this program: the page says what each byte is, and gives twenty lines of Python.
#[test]
fn inverse_a_program_in_python_reads_the_same_register() {
    let Some(python) = python::python() else { return };
    let folder = TestFolder::new("python");
    let seal = folder.seal_both();
    let program = concat!(env!("CARGO_MANIFEST_DIR"), "/sealed-files/read_register.py");
    let read = || {
        let mut command = std::process::Command::new(python);
        command.arg(program).arg(folder.register()).arg(seal.to_string());
        let ended = command.env("PYTHONIOENCODING", "utf-8").output().unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
        (text(ended.stdout), text(ended.stderr))
    };
    let listed: Vec<String> =
        list(&folder.register()).unwrap().pages.iter().map(line_of_page).collect();
    assert_eq!(read(), (listed.join("\n") + "\n", String::new()));

    // One byte of the fingerprint of the first file.
    let mut bytes = fs::read(folder.register()).unwrap();
    bytes[8 + 80] ^= 1;
    fs::write(folder.register(), bytes).unwrap();
    let words = "the page at byte 0 was changed, or one before it\n";
    assert_eq!(read(), (String::new(), words.to_owned()));
}

/// Each name takes one line in Python too, and says all that it has: one that holds a line end wrote a line of its own there, of a file that is not in the
/// register. The narrow space is in the name of every picture of the screen on a Mac: it is shown as it is.
#[cfg(unix)]
#[test]
fn breaking_a_name_adds_no_line_to_the_list_of_the_program_in_python() {
    let Some(python) = python::python() else { return };
    let folder = TestFolder::new("python-names");
    let names = [
        "a\n2020-01-01T00:00Z will.pdf",
        "Screenshot at 8.15.02\u{202f}PM.png",
        "\u{202e}gpj.exe",
        "\u{1b}[2Jgone",
        "tab\there",
    ];
    for (minutes, name) in (1..).zip(names) {
        fs::write(folder.0.join(name), "a picture").unwrap();
        folder.add(name, minutes * 60);
    }
    let program = concat!(env!("CARGO_MANIFEST_DIR"), "/sealed-files/read_register.py");
    let mut command = std::process::Command::new(python);
    let ended =
        command.arg(program).arg(folder.register()).env("PYTHONIOENCODING", "utf-8").output();
    let listed: Vec<String> =
        list(&folder.register()).unwrap().pages.iter().map(line_of_page).collect();
    assert_eq!(listed.len(), names.len());
    let printed = String::from_utf8(ended.unwrap().stdout).unwrap();
    assert_eq!(printed.lines().collect::<Vec<_>>(), listed);
}

const NO_PAGE: &str = "no page has this seal: the register was rewritten, or it is another one";

#[test]
fn passing_files_left_alone_are_unchanged() {
    let folder = TestFolder::new("passing");
    let seal = folder.seal_both();
    let expected =
        ["1970-01-01T00:16Z contract.txt: unchanged", "1970-01-01T00:33Z photo.raw: unchanged"];
    assert_eq!(folder.check(&seal).unwrap(), expected);
}

/// A seal that you gave away in January answers for January, whatever was added since.
#[test]
fn passing_an_older_seal_answers_for_the_files_before_it() {
    let folder = TestFolder::new("older");
    let january = folder.add("contract.txt", 1_000);
    folder.add("photo.raw", 90_000);
    let expected = [
        "1970-01-01T00:16Z contract.txt: unchanged",
        "1970-01-02T01:00Z photo.raw: unchanged (added after this seal)",
    ];
    assert_eq!(folder.check(&january).unwrap(), expected);
}

#[test]
fn breaking_a_file_changed_and_a_file_gone_are_named() {
    let folder = TestFolder::new("breaking");
    let seal = folder.seal_both();
    fs::write(folder.0.join("contract.txt"), "one thousand").unwrap();
    fs::remove_file(folder.0.join("photo.raw")).unwrap();
    let expected = [
        "1970-01-01T00:16Z contract.txt: CHANGED",
        "1970-01-01T00:33Z photo.raw: CANNOT BE READ, entity not found",
    ];
    assert_eq!(folder.check(&seal).unwrap(), expected);
    let refusal = check_all(&folder.register(), &seal.to_string()).unwrap_err().to_string();
    assert_eq!(refusal, "files that changed, or that cannot be read: 2");
}

/// Any bit of the register: the seal that you kept is of no page any more, or a page says that it changed.
#[test]
fn breaking_a_register_that_somebody_rewrote_is_refused() {
    let folder = TestFolder::new("rewritten");
    let seal = folder.seal_both();
    let whole = fs::read(folder.register()).unwrap();
    for position in 0..whole.len() {
        let mut changed = whole.clone();
        changed[position] ^= 1;
        fs::write(folder.register(), changed).unwrap();
        let refusal = folder.check(&seal).unwrap_err();
        let is_about_a_page = refusal.starts_with("page 1 ") || refusal.starts_with("page 2 ");
        assert!(refusal == NO_PAGE || is_about_a_page, "{refusal}");
    }
}

#[test]
fn breaking_another_seal_is_refused() {
    let folder = TestFolder::new("seal");
    folder.seal_both();
    assert_eq!(folder.check(&BlockHash::default()).unwrap_err(), NO_PAGE);
    let refusal = check_all(&folder.register(), "abc").unwrap_err().to_string();
    assert_eq!(refusal, "abc: a hash has 64 hexadecimal digits, not 3");
}

/// The size that the first page gives covers those after it: nothing is cut away, and it is said.
#[test]
fn breaking_a_false_size_in_the_middle_does_not_cost_the_pages_after_it() {
    let folder = TestFolder::new("size");
    folder.seal_both();
    let mut pages = fs::read(folder.register()).unwrap();
    pages[5] = 0xff;
    fs::write(folder.register(), &pages).unwrap();
    let refusal = Register::open(&folder.register()).err().unwrap().to_string();
    assert_eq!(refusal, "page 1 of the register was changed");
    assert_eq!(fs::read(folder.register()).unwrap(), pages);
}

#[test]
fn neutral_a_file_that_cannot_be_read_adds_no_page() {
    let folder = TestFolder::new("neutral");
    let seal = folder.seal_both();
    let missing = folder.0.join("missing").to_str().unwrap().to_owned();
    let refusal = Register::open(&folder.register()).unwrap().entry_of(&missing).unwrap_err();
    assert!(refusal.to_string().starts_with(&format!("{missing}: ")), "{refusal}");
    assert_eq!(folder.check(&seal).unwrap().len(), 2);
}

/// The line of the evening is given again, after a file that could not be read was put right: nothing is there twice.
#[test]
fn neutral_a_file_added_already_is_known_as_long_as_it_is_the_same() {
    let folder = TestFolder::new("again");
    folder.add("contract.txt", 1_000);
    let is_held = |name: &str| {
        let register = Register::open(&folder.register()).unwrap();
        let entry = register.entry_of(folder.0.join(name)).unwrap();
        register.holds(&entry)
    };
    assert!(is_held("contract.txt") && !is_held("photo.raw"));
    fs::write(folder.0.join("contract.txt"), "twenty thousand").unwrap();
    assert!(!is_held("contract.txt"));
    fs::copy(folder.0.join("photo.raw"), folder.0.join("contract.txt")).unwrap();
    folder.add("photo.raw", 2_000);
    assert!(!is_held("contract.txt"));
}

/// `add *` in the folder of the register gives it its own name. It would change with each page, and be called changed for ever.
#[test]
fn breaking_the_register_does_not_hold_itself() {
    let folder = TestFolder::new("itself");
    let seal = folder.seal_both();
    let itself = folder.register().to_str().unwrap().to_owned();
    let refusal = Register::open(&folder.register()).unwrap().entry_of(&itself).unwrap_err();
    let words = format!("{itself}: the register cannot hold itself, each page changes it");
    assert_eq!(refusal.to_string(), words);
    assert_eq!(folder.check(&seal).unwrap().len(), 2);
}

/// The power fails while a page is written: at any byte of it, or with zeros in its place.
#[test]
fn inverse_a_page_cut_short_is_put_apart_and_the_register_goes_on() {
    let folder = TestFolder::new("cut");
    let first = folder.add("contract.txt", 1_000);
    let one_page = fs::read(folder.register()).unwrap();
    let second = folder.add("photo.raw", 2_000);
    let two_pages = fs::read(folder.register()).unwrap();
    let cuts = (one_page.len() + 1..two_pages.len()).map(|end| two_pages[..end].to_vec());
    let zeros = [one_page.clone(), vec![0; 500]].concat();
    for cut in cuts.chain([zeros]) {
        fs::write(folder.register(), &cut).unwrap();
        assert_eq!(folder.check(&first).unwrap().len(), 1);
        assert_eq!(folder.add("photo.raw", 2_000), second);
        assert_eq!(fs::read(folder.register()).unwrap(), two_pages);
        let apart = folder.0.join(format!("register.cut-at-{}", one_page.len()));
        assert_eq!(fs::read(&apart).unwrap(), cut[one_page.len()..]);
        fs::remove_file(apart).unwrap();
    }
}

/// The register is in the folder of the photos. The half page that a cut left was put beside it, then sealed at once as one of them.
#[test]
fn neutral_what_was_put_apart_is_no_file_of_the_folder() {
    let folder = TestFolder::new("apart");
    folder.seal_both();
    let whole = fs::read(folder.register()).unwrap();
    fs::write(folder.register(), [&whole, &b"SEAL"[..]].concat()).unwrap();
    let register = Register::open(&folder.register()).unwrap();
    let apart = register.put_apart.as_ref().unwrap().file.clone();
    let elsewhere = folder.0.join("letters");
    fs::create_dir(&elsewhere).unwrap();
    let of_a_client = elsewhere.join(apart.file_name().unwrap());
    fs::write(&of_a_client, "a file of this name, from somebody else").unwrap();
    let found: Vec<_> = register.files_in(&folder.0).map(Result::unwrap).collect();
    assert!(!found.contains(&apart), "{found:?}");
    assert!(found.contains(&of_a_client), "{found:?}");
    // Asked for by its name, it is sealed as any other.
    let asked: Vec<_> = register.files_in(&apart).map(Result::unwrap).collect();
    assert_eq!(asked, [apart]);
}

/// The power fails twice at the same page. The second half took the place of the first one, and followed a link that somebody put there.
#[test]
fn breaking_what_was_put_apart_is_never_written_over() {
    let folder = TestFolder::new("twice");
    folder.seal_both();
    let whole = fs::read(folder.register()).unwrap();
    let mut apart = Vec::new();
    for half in [&b"SEAL\x20\0"[..], b"SEAL\x20\0\0\0\x01"] {
        fs::write(folder.register(), [&whole, half].concat()).unwrap();
        apart.push((Register::open(&folder.register()).unwrap().put_apart.unwrap().file, half));
    }
    let name = |number: &str| folder.0.join(format!("register.cut-at-{}{number}", whole.len()));
    assert_eq!([&apart[0].0, &apart[1].0], [&name(""), &name(".2")]);
    for (file, half) in apart {
        assert_eq!(fs::read(file).unwrap(), half);
    }
    #[cfg(unix)]
    {
        let thesis = folder.0.join("thesis");
        fs::write(&thesis, "years of work").unwrap();
        std::os::unix::fs::symlink(&thesis, name(".3")).unwrap();
        fs::write(folder.register(), [&whole, &b"SEAL"[..]].concat()).unwrap();
        let file = Register::open(&folder.register()).unwrap().put_apart.unwrap().file;
        assert_eq!(file, name(".4"));
        assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    }
}

/// `sealed-files thesis.txt add …`, two words in the wrong order, or a link in the place of the register: the first page took the place of the thesis.
#[test]
fn breaking_a_file_that_is_no_register_stays_as_it_is() {
    let folder = TestFolder::new("not-ours");
    let film = [&[0, 0, 0, 0x20][..], b"ftypisom", &vec![7; 200_000]].concat();
    for content in [&b"years of work"[..], b"\n", &film, &vec![0; 200_000]] {
        fs::write(folder.register(), content).unwrap();
        let refusal = Register::open(&folder.register()).err().unwrap().to_string();
        let words = "this is not a register, and stays as it is";
        assert_eq!(refusal, format!("{}: {words}", folder.register().display()));
        assert!(fs::read(folder.register()).unwrap() == content);
    }
    // The very first page, cut: nobody has its seal.
    for cut in [&b"SE"[..], b"SEAL", &[0; 300]] {
        fs::write(folder.register(), cut).unwrap();
        assert!(Register::open(&folder.register()).unwrap().put_apart.unwrap().is_half_a_page);
        assert_eq!(fs::read(folder.register()).unwrap(), b"");
    }
}

/// A lock that is a link would make a file where somebody else wants one, `/etc/nologin` for example.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_file_is_not_followed() {
    let folder = TestFolder::new("lock-link");
    let elsewhere = folder.0.join("elsewhere");
    for name in ["register.lock", "register"] {
        let ours = folder.0.join(name);
        let _ = fs::remove_file(&ours);
        std::os::unix::fs::symlink(&elsewhere, &ours).unwrap();
        let refusal = Register::open(&folder.register()).err().unwrap().to_string();
        let words = "a link is in the place of this file";
        assert_eq!(refusal, format!("{}: {words}", folder.register().display()));
        assert!(!elsewhere.exists());
        fs::remove_file(ours).unwrap();
    }
}

/// Four programs add files at the same time: each page follows the one before, and the last seal answers for all.
#[test]
fn derived_files_added_at_the_same_time_are_all_in_the_register() {
    let folder = TestFolder::new("together");
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| (0..20).for_each(|now| _ = folder.add("photo.raw", now)));
        }
    });
    let last = folder.add("contract.txt", 2_000);
    let lines = folder.check(&last).unwrap();
    assert_eq!(lines.len(), 81);
    assert!(lines.iter().all(|line| line.ends_with(": unchanged")), "{lines:?}");
}

/// A file whose name holds an end of line would write a verdict of its own.
#[test]
fn breaking_a_name_never_writes_a_line_of_its_own() {
    let shown = on_one_line("x\ncontract.txt: unchanged");
    assert_eq!(shown, r"x\ncontract.txt: unchanged");
    assert_eq!(on_one_line("offer\u{202e}fdp.exe"), r"offer\u{202e}fdp.exe");
    assert_eq!(on_one_line("l'été, \"plan\" 2.pdf"), "l'été, \"plan\" 2.pdf");
}

/// The register is there, and the mail with its last seal is lost: the list gives them all.
#[test]
fn passing_the_list_gives_each_file_with_its_seal() {
    let folder = TestFolder::new("list");
    let seals = [folder.add("contract.txt", 1_000), folder.add("photo.raw", 90_000)];
    let pages = list(&folder.register()).unwrap().pages;
    let shown: Vec<_> = pages.iter().map(|page| (page.time, page.file(), page.seal)).collect();
    assert_eq!(shown, [(1_000, "contract.txt", seals[0]), (90_000, "photo.raw", seals[1])]);
}

/// Whoever adds a file after a cut learns that the last one is not there.
#[test]
fn derived_a_page_put_apart_is_named() {
    let folder = TestFolder::new("named");
    folder.seal_both();
    let whole = fs::read(folder.register()).unwrap();
    assert!(Register::open(&folder.register()).unwrap().put_apart.is_none());
    fs::write(folder.register(), &whole[..whole.len() - 1]).unwrap();
    let apart = Register::open(&folder.register()).unwrap().put_apart.unwrap();
    assert!(apart.is_half_a_page);
    assert!(whole.ends_with(&[fs::read(apart.file).unwrap().as_slice(), b"w"].concat()));

    // The disk had no time for the first bytes of the page.
    let start = whole.windows(4).rposition(|mark| mark == b"SEAL").unwrap();
    let mut zeros = whole.clone();
    zeros[start..start + 4].fill(0);
    fs::write(folder.register(), zeros).unwrap();
    assert!(Register::open(&folder.register()).unwrap().put_apart.unwrap().is_half_a_page);
}

/// Somebody opens the register in a text editor, which adds an end of line, or notes something at its end. No page is missing, and nothing has
/// to be added again.
#[test]
fn neutral_bytes_that_are_no_page_cost_no_file() {
    let folder = TestFolder::new("foreign");
    let seal = folder.seal_both();
    let whole = fs::read(folder.register()).unwrap();
    for added in
        [&b"\n"[..], b"\r\n", b"# checked with the client, all is well: SEAL kept\n", &[7; 300]]
    {
        fs::write(folder.register(), [&whole, added].concat()).unwrap();
        assert_eq!(folder.check(&seal).unwrap().len(), 2);
        let apart = Register::open(&folder.register()).unwrap().put_apart.unwrap();
        assert!(!apart.is_half_a_page, "{added:?}");
        assert_eq!(fs::read(apart.file).unwrap(), added);
        assert_eq!(fs::read(folder.register()).unwrap(), whole);
    }
}

/// The folder of the files moves to another disk, with its register.
#[test]
fn neutral_a_register_that_moves_with_its_files_still_finds_them() {
    let folder = TestFolder::new("moved");
    let seal = folder.seal_both();
    let other_disk = TestFolder::new("other-disk");
    for file in ["register", "contract.txt", "photo.raw"] {
        fs::rename(folder.0.join(file), other_disk.0.join(file)).unwrap();
    }
    assert_eq!(other_disk.check(&seal).unwrap()[1], "1970-01-01T00:33Z photo.raw: unchanged");
}

/// The pages hold one another: the same file, the same day, after another page, has another seal.
#[test]
fn derived_each_seal_answers_for_the_pages_before_it() {
    let (folder, other) = (TestFolder::new("derived"), TestFolder::new("derived-too"));
    folder.add("contract.txt", 1_000);
    other.add("contract.txt", 1_001);
    assert_ne!(folder.add("photo.raw", 2_000), other.add("photo.raw", 2_000));
    let mut pages = OpenOptions::new().append(true).open(folder.register()).unwrap();
    std::io::copy(&mut File::open(other.register()).unwrap(), &mut pages).unwrap();
    let refusal = Register::open(&folder.register()).err().unwrap().to_string();
    assert_eq!(refusal, "page 3 of the register does not follow the last one");
}

/// A contract may be called `SEALED offer.pdf`, and a page starts with these four letters too. The power fails at any byte of its page.
#[test]
fn inverse_a_page_cut_short_is_no_forgery_whatever_the_name_of_its_file() {
    let folder = TestFolder::new("mark");
    let name = "SEALED offer, SEAL included.pdf";
    fs::write(folder.0.join(name), "ten thousand").unwrap();
    let first = folder.add("contract.txt", 1_000);
    let one_page = fs::read(folder.register()).unwrap();
    let second = folder.add(name, 2_000);
    let two_pages = fs::read(folder.register()).unwrap();
    for end in one_page.len() + 1..two_pages.len() {
        fs::write(folder.register(), &two_pages[..end]).unwrap();
        assert_eq!(folder.check(&first).unwrap().len(), 1, "cut at byte {end}");
        assert_eq!(folder.add(name, 2_000), second, "cut at byte {end}");
    }
}

/// The disk writes 512 bytes at a time, in no order: when the power fails, zeros stay where it had no time.
#[test]
fn inverse_zeros_left_in_the_last_page_are_no_forgery() {
    const SECTOR_BYTES: usize = 512;
    let folder = TestFolder::new("zeros");
    let long_name = "a".repeat(200);
    let long_folder = folder.0.join(&long_name).join(&long_name).join(&long_name);
    fs::create_dir_all(&long_folder).unwrap();
    fs::write(long_folder.join("photo.raw"), "a door").unwrap();
    let long_file = format!("{long_name}/{long_name}/{long_name}/photo.raw");

    let mut first = folder.add("contract.txt", 1_000);
    for count in 1.. {
        let before = fs::read(folder.register()).unwrap();
        if before.len() > 6 * SECTOR_BYTES {
            break;
        }
        let file = if count % 3 == 0 { long_file.as_str() } else { "photo.raw" };
        let last = folder.add(file, 2_000);
        let whole = fs::read(folder.register()).unwrap();
        for sector in before.len() / SECTOR_BYTES..=(whole.len() - 1) / SECTOR_BYTES {
            let mut cut = whole.clone();
            let end = whole.len().min((sector + 1) * SECTOR_BYTES);
            cut[before.len().max(sector * SECTOR_BYTES)..end].fill(0);
            fs::write(folder.register(), &cut).unwrap();
            assert_eq!(folder.check(&first).unwrap().len(), count, "sector {sector}");
            assert_eq!(folder.add(file, 2_000), last, "sector {sector}");
        }
        first = last;
    }
}

/// Adds what `given` holds, and gives the names that the register has then, and why the others were left out.
fn add_all_of(folder: &TestFolder, given: &Path) -> (Vec<String>, Vec<String>) {
    let mut register = Register::open(&folder.register()).unwrap();
    let mut left_out = Vec::new();
    for file in register.files_in(given) {
        match file.map_err(Into::into).and_then(|file| register.entry_of(file)) {
            Ok(entry) => register.add(entry, 1_000).unwrap(),
            Err(error) => left_out.push(error.to_string()),
        }
    }
    let names = register.keep().unwrap().iter().map(|page| page.file().to_owned()).collect();
    (names, left_out)
}

/// The register is on the disk of somebody else, who shows the page of the true photo to whoever checks the links, then the page of the false one. It
/// is read once: there is no second time.
#[test]
fn breaking_a_register_that_changes_while_it_is_read_deceives_nobody() {
    const HASH_AFTER_ROOT_BYTES: usize = 44;
    let folder = TestFolder::new("two-faces");
    let mut register = Register::open(&folder.register()).unwrap();
    let entry_of = |name: &str| register.entry_of(folder.0.join(name)).unwrap();
    let (contract, true_photo) = (entry_of("contract.txt"), entry_of("photo.raw"));
    fs::write(folder.0.join("photo.raw"), "another door").unwrap();
    let false_photo = entry_of("photo.raw");
    let pages = [vec![contract.clone(); 400], vec![true_photo], vec![contract; 400]].concat();
    for entry in pages {
        register.add(entry, 1_000).unwrap();
    }
    let seal = register.keep().unwrap().pop().unwrap().seal;

    // The page of the photo, from the hash in its header to that of the photo itself.
    let whole = fs::read(folder.register()).unwrap();
    let name_at = whole.windows(9).position(|name| name == b"photo.raw").unwrap();
    let start = name_at - 32 - HASH_AFTER_ROOT_BYTES;
    let true_part = &whole[start..name_at];
    let mut false_part = true_part.to_vec();
    false_part[HASH_AFTER_ROOT_BYTES..].copy_from_slice(&false_photo.content_hash);
    let root = Sha256::digest(&[&false_part[HASH_AFTER_ROOT_BYTES..], b"photo.raw"].concat());
    false_part[..32].copy_from_slice(&root);

    let is_over = AtomicBool::new(false);
    let told: Vec<String> = thread::scope(|scope| {
        scope.spawn(|| {
            let mut file = OpenOptions::new().write(true).open(folder.register()).unwrap();
            while !is_over.load(Ordering::Relaxed) {
                for part in [&false_part, true_part] {
                    file.seek(SeekFrom::Start(start as u64)).unwrap();
                    file.write_all(part).unwrap();
                }
            }
        });
        let told = (0..60)
            .map(|_| folder.check(&seal).map_or_else(|error| error, |lines| lines[400].clone()));
        let told = told.collect();
        is_over.store(true, Ordering::Relaxed);
        told
    });
    let is_deceived = |told: &&String| told.ends_with(": unchanged");
    assert_eq!(told.iter().find(is_deceived), None);
}

/// The copy of a Unix disk has pipes, and `add` waited for ever for somebody to write in one, with all the others behind it.
#[cfg(unix)]
#[test]
fn breaking_what_is_no_file_is_named_and_the_others_are_added() {
    let folder = TestFolder::new("pipe");
    let copy = folder.0.join("copy");
    fs::create_dir(&copy).unwrap();
    fs::write(copy.join("a"), "a").unwrap();
    make_a_pipe(&copy.join("b"));
    let _socket = std::os::unix::net::UnixListener::bind(copy.join("c")).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", copy.join("d")).unwrap();
    fs::write(copy.join("e"), "e").unwrap();

    let (names, left_out) = add_all_of(&folder, &copy);
    assert_eq!(names, ["copy/a", "copy/e"]);
    let refusal = |name: &str, words: &str| format!("{}: {words}", copy.join(name).display());
    let no_file = "this is no file: a pipe, a socket or a device";
    let link = "a link is not followed: give what it leads to";
    assert_eq!(left_out, [refusal("b", no_file), refusal("c", no_file), refusal("d", link)]);
    let refused = Register::open(&folder.register()).unwrap().entry_of("/dev/zero").unwrap_err();
    assert_eq!(refused.to_string(), format!("/dev/zero: {no_file}"));
}

#[cfg(unix)]
fn make_a_pipe(path: &Path) {
    assert!(std::process::Command::new("mkfifo").arg(path).status().unwrap().success());
}

/// A photo gave its place to a pipe, or the register did. Whoever checks is told, and does not wait.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_in_the_place_of_a_file_is_told() {
    let folder = TestFolder::new("in-place");
    let seal = folder.seal_both();
    fs::remove_file(folder.0.join("photo.raw")).unwrap();
    make_a_pipe(&folder.0.join("photo.raw"));
    let no_file = "this is no file: a pipe, a socket or a device";
    let expected = format!("1970-01-01T00:33Z photo.raw: CANNOT BE READ, {no_file}");
    assert_eq!(folder.check(&seal).unwrap()[1], expected);

    fs::remove_file(folder.register()).unwrap();
    make_a_pipe(&folder.register());
    let refusal = format!("{}: {no_file}", folder.register().display());
    assert_eq!(folder.check(&seal).unwrap_err(), refusal);
    assert_eq!(Register::open(&folder.register()).err().unwrap().to_string(), refusal);
}

/// `sealed-files house/register add house`: the register is in this folder, with its lock, and changes with each page.
#[test]
fn neutral_a_folder_that_holds_the_register_is_added_without_it() {
    let folder = TestFolder::new("whole-folder");
    fs::create_dir_all(folder.0.join("may/walls")).unwrap();
    for name in ["may/walls/north.jpg", "may/roof.jpg", "april.jpg", "may/register"] {
        fs::write(folder.0.join(name), name).unwrap();
    }
    let (names, left_out) = add_all_of(&folder, &folder.0);
    let expected = [
        "april.jpg",
        "contract.txt",
        "may/register",
        "may/roof.jpg",
        "may/walls/north.jpg", // with this `/` on Windows too: the register may be read elsewhere
        "photo.raw",
    ];
    assert_eq!(names, expected);
    assert_eq!(left_out, [""; 0]);
    assert_eq!(add_all_of(&folder, &folder.0).0, expected);
}

/// The name is the one that you gave, from the folder of the register if it is there, by whatever road.
#[cfg(unix)]
#[test]
fn inverse_a_link_that_you_give_keeps_its_own_name() {
    let folder = TestFolder::new("links");
    let elsewhere = TestFolder::new("links-elsewhere");
    std::os::unix::fs::symlink(elsewhere.0.join("photo.raw"), folder.0.join("door.raw")).unwrap();
    std::os::unix::fs::symlink(&folder.0, elsewhere.0.join("house")).unwrap();
    fs::create_dir(folder.0.join("may")).unwrap();
    let register = Register::open(&folder.register()).unwrap();
    let name_of = |file: PathBuf| register.entry_of(file).unwrap().file;
    assert_eq!(name_of(folder.0.join("door.raw")), "door.raw");
    assert_eq!(name_of(elsewhere.0.join("house/door.raw")), "door.raw");
    assert_eq!(name_of(folder.0.join("may/../contract.txt")), "contract.txt");
    let outside = elsewhere.0.join("contract.txt");
    assert_eq!(name_of(outside.clone()), outside.to_str().unwrap());
}

/// A thousand files cost one wait for the disk. Until then the register has none of them, and whoever stops the program loses nothing that was there.
#[test]
fn passing_many_files_are_written_at_once() {
    let folder = TestFolder::new("at-once");
    let first = folder.add("contract.txt", 1_000);
    let before = fs::read(folder.register()).unwrap();
    let mut register = Register::open(&folder.register()).unwrap();
    for number in 0..1_000 {
        let name = folder.0.join(format!("photo-{number:03}"));
        fs::write(&name, number.to_string()).unwrap();
        let entry = register.entry_of(name).unwrap();
        register.add(entry, 2_000).unwrap();
    }
    assert_eq!(fs::read(folder.register()).unwrap(), before);
    let pages = register.keep().unwrap();
    assert_eq!(pages.len(), 1_000);
    assert_eq!(register.keep().unwrap(), []); // each seal is given once
    let lines = folder.check(&pages[999].seal).unwrap();
    assert_eq!(lines.len(), 1_001);
    assert!(lines.iter().all(|line| line.ends_with(": unchanged")), "{lines:?}");
    assert!(folder.check(&first).unwrap()[1].ends_with("unchanged (added after this seal)"));
}

/// The power failed while the register was written: it is as it was, and what is beside it goes away.
#[test]
fn neutral_a_register_that_was_not_whole_yet_leaves_the_one_before() {
    let folder = TestFolder::new("not-whole");
    let seal = folder.seal_both();
    let whole = fs::read(folder.register()).unwrap();
    let unfinished = folder.0.join("register.0123456789abcdef.unfinished");
    fs::write(&unfinished, &whole[..100]).unwrap();
    assert!(Register::open(&folder.register()).unwrap().put_apart.is_none());
    assert!(!unfinished.exists());
    assert_eq!(folder.check(&seal).unwrap().len(), 2);
}

/// Half a page at the end was said by `add` alone. Whoever only reads the register did not know that files were missing.
#[test]
fn breaking_a_register_that_is_cut_is_told_to_whoever_reads_it() {
    let folder = TestFolder::new("cut-and-read");
    let first = folder.add("contract.txt", 1_000);
    folder.add("photo.raw", 2_000);
    let whole = fs::read(folder.register()).unwrap();
    let rest = || {
        let checked = check(&folder.register(), &first, |_| Ok(())).unwrap();
        assert_eq!(list(&folder.register()).unwrap().rest, checked);
        checked
    };
    assert_eq!(rest(), Rest::Nothing);
    fs::write(folder.register(), &whole[..whole.len() - 1]).unwrap();
    assert_eq!(rest(), Rest::HalfAPage);
    let refusal = check_all(&folder.register(), &first.to_string()).unwrap_err().to_string();
    let expected = "the register is cut in the middle of the next page: this copy is not whole";
    assert_eq!(refusal, expected);
    // A file has changed as well: the cut was not said any more.
    let sealed = fs::read(folder.0.join("contract.txt")).unwrap();
    fs::write(folder.0.join("contract.txt"), "eleven thousand").unwrap();
    let both = check_all(&folder.register(), &first.to_string()).unwrap_err().to_string();
    assert_eq!(both, format!("files that changed, or that cannot be read: 1; {expected}"));
    fs::write(folder.0.join("contract.txt"), sealed).unwrap();
    fs::write(folder.register(), [&whole, &b"\n"[..]].concat()).unwrap();
    assert_eq!(rest(), Rest::SomethingElse);
    assert!(check_all(&folder.register(), &first.to_string()).is_ok());
}

/// The architect sends a better plan: the register holds both, and says so. Whoever has the seal of before sees that the file is no longer the same.
#[test]
fn passing_a_file_replaced_and_added_again_is_no_fault() {
    let folder = TestFolder::new("replaced");
    let before = folder.seal_both();
    fs::write(folder.0.join("contract.txt"), "eleven thousand").unwrap();
    let after = folder.add("contract.txt", 90_000);
    let expected = [
        "1970-01-01T00:16Z contract.txt: replaced on 1970-01-02T01:00Z",
        "1970-01-01T00:33Z photo.raw: unchanged",
        "1970-01-02T01:00Z contract.txt: unchanged",
    ];
    assert_eq!(folder.check(&after).unwrap(), expected);
    assert!(check_all(&folder.register(), &after.to_string()).is_ok());
    assert_eq!(folder.check(&before).unwrap()[0], "1970-01-01T00:16Z contract.txt: CHANGED");
    assert!(check_all(&folder.register(), &before.to_string()).is_err());

    // The first one comes back: its page is no longer the last one of this file.
    fs::write(folder.0.join("contract.txt"), "ten thousand").unwrap();
    let register = Register::open(&folder.register()).unwrap();
    assert!(!register.holds(&register.entry_of(folder.0.join("contract.txt")).unwrap()));
    drop(register);
    let last = folder.add("contract.txt", 180_000);
    assert!(check_all(&folder.register(), &last.to_string()).is_ok());
}

/// Its owner made it read only. A new one in its place would have been written all the same.
#[cfg(unix)]
#[test]
fn breaking_a_register_that_is_only_for_reading_stays_as_it_is() {
    let folder = TestFolder::new("read-only");
    folder.seal_both();
    let mut rights = fs::metadata(folder.register()).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(folder.register(), rights).unwrap();
    if OpenOptions::new().append(true).open(folder.register()).is_ok() {
        return; // the administrator may write everywhere
    }
    let refusal = Register::open(&folder.register()).err().unwrap().to_string();
    let words = "Permission denied (os error 13)";
    assert_eq!(refusal, format!("{}: {words}", folder.register().display()));
}

/// `add photos`, every evening: a photo of last month that somebody changed would have had a new page, and the seal of this evening would have
/// answered for it.
#[test]
fn breaking_a_file_that_changed_is_not_added_as_if_it_were_new() {
    let folder = TestFolder::new("changed");
    let seal = folder.seal_both();
    fs::write(folder.0.join("contract.txt"), "one thousand").unwrap();
    fs::write(folder.0.join("roof.raw"), "a roof").unwrap();
    let given = folder.0.to_str().unwrap();
    let refusal = add_all(&folder.register(), &[given], AnotherVersion::IsAFault).unwrap_err();
    assert_eq!(refusal.to_string(), "files that could not be added: 1");
    let names = |pages: Vec<Page>| pages.iter().map(|page| page.file().to_owned()).collect();
    let held: Vec<String> = names(list(&folder.register()).unwrap().pages);
    assert_eq!(held, ["contract.txt", "photo.raw", "roof.raw"]);
    assert_eq!(folder.check(&seal).unwrap()[0], "1970-01-01T00:16Z contract.txt: CHANGED");

    // Whoever wants it says so.
    let contract = folder.0.join("contract.txt");
    let given = contract.to_str().unwrap();
    add_all(&folder.register(), &[given], AnotherVersion::IsWanted).unwrap();
    let pages = list(&folder.register()).unwrap().pages;
    assert_eq!(pages.len(), 4);
    let last = pages[3].seal;
    assert!(check_all(&folder.register(), &last.to_string()).is_ok());
}

/// In Los Angeles, the photos of a Monday evening were in the register under the day of Tuesday, and nothing said why.
#[test]
fn derived_the_time_of_a_page_says_where_it_is_that_time() {
    let folder = TestFolder::new("time");
    let monday_at_eight_in_los_angeles = 1_798_516_800;
    let seal = folder.add("photo.raw", monday_at_eight_in_los_angeles);
    assert_eq!(folder.check(&seal).unwrap(), ["2026-12-29T04:00Z photo.raw: unchanged"]);
    let page = &list(&folder.register()).unwrap().pages[0];
    assert_eq!(line_of_page(page), format!("2026-12-29T04:00Z {seal} photo.raw"));
}

/// `list` answered that the next `add` would put these words in a file beside. It would not: `add` refuses such a file, and leaves it as it is.
#[test]
fn breaking_a_text_in_the_place_of_the_register_is_told_to_whoever_reads_it() {
    let folder = TestFolder::new("text-read");
    fs::write(folder.register(), "notes of the week\n").unwrap();
    let why = "this is not a register, and stays as it is";
    let refused = format!("{}: {why}", folder.register().display());
    assert_eq!(list(&folder.register()).unwrap_err().to_string(), refused);
    let any_seal = BlockHash::default();
    assert_eq!(folder.check(&any_seal), Err(refused.clone()));
    assert_eq!(Register::open(&folder.register()).err().unwrap().to_string(), refused);
    assert_eq!(fs::read(folder.register()).unwrap(), b"notes of the week\n");
}

/// The script of the page, with programs that do as the true ones: `sign-files` never writes over a signature.
#[cfg(unix)]
mod seal_the_evening {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;

    use super::TestFolder;

    const SCRIPT: &str = include_str!("seal-the-evening.sh");
    const REGISTER: &str = "#!/bin/sh\n[ \"$2\" = list ] && exec cat last-seal\nexit $(cat code)\n";
    const SIGNER: &str = "#!/bin/sh\n[ -e \"$4\" ] && exit 1\ncp \"$3\" \"$4\"\n";

    fn play(home: &Path) -> Option<i32> {
        let script = SCRIPT
            .replace("/home/me/site", &format!("'{}'", home.display()))
            .replace("/usr/local/bin/", &format!("{}/", home.display()))
            .replace("$(date +%F-%H%M%S)", "same-second")
            .replace("$(date +%F)", "today");
        Command::new("sh").arg("-c").arg(script).output().unwrap().status.code()
    }

    fn home_of(folder: &TestFolder, last_seal: &str, code: &str) {
        fs::create_dir_all(folder.0.join("seals")).unwrap();
        fs::create_dir_all(folder.0.join("photos/today")).unwrap();
        for (name, content) in [("sealed-files", REGISTER), ("sign-files", SIGNER)] {
            fs::write(folder.0.join(name), content).unwrap();
            fs::set_permissions(folder.0.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(folder.0.join("last-seal"), last_seal).unwrap();
        fs::write(folder.0.join("code"), code).unwrap();
    }

    fn signed(folder: &TestFolder) -> [Option<String>; 2] {
        ["txt", "sig"]
            .map(|end| fs::read_to_string(folder.0.join(format!("seals/same-second.{end}"))).ok())
    }

    /// Started twice in one second, it put the second seal in the place of the first, whose signature was then for nothing.
    #[test]
    fn breaking_a_seal_that_is_signed_is_never_written_over() {
        let folder = TestFolder::new("evening-twice");
        home_of(&folder, "first seal\n", "0");
        assert_eq!(play(&folder.0), Some(0));
        fs::write(folder.0.join("last-seal"), "second seal\n").unwrap();
        assert_ne!(play(&folder.0), Some(0));
        assert_eq!(signed(&folder), ["first seal\n", "first seal\n"].map(|seal| Some(seal.into())));
    }

    /// A photo of the day has changed: the others are sealed and signed, and whoever started the script hears of it.
    #[test]
    fn derived_what_was_added_is_signed_and_the_failure_is_told() {
        let folder = TestFolder::new("evening-changed");
        home_of(&folder, "seal\n", "1");
        assert_eq!(play(&folder.0), Some(1));
        assert_eq!(signed(&folder), ["seal\n", "seal\n"].map(|seal| Some(seal.into())));

        // A day without a photo is a day like the others: its evening has a seal, and nothing failed.
        let no_photo = TestFolder::new("evening-no-photo");
        home_of(&no_photo, "seal\n", "1");
        fs::remove_dir(no_photo.0.join("photos/today")).unwrap();
        assert_eq!(play(&no_photo.0), Some(0));
        assert_eq!(signed(&no_photo), ["seal\n", "seal\n"].map(|seal| Some(seal.into())));

        let nothing = TestFolder::new("evening-nothing");
        home_of(&nothing, "", "1");
        assert_eq!(play(&nothing.0), Some(1));
        assert_eq!(signed(&nothing), [None, None]);
    }
}
