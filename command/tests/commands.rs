//! The command as somebody types it, in a project of theirs. Cargo reads the crates that are on this computer, and downloads nothing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct TestFolder(PathBuf);

impl TestFolder {
    fn new(test: &str) -> Self {
        let folder = whole(&std::env::temp_dir())
            .join(format!("cookbook-typed-{}-{test}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    /// A project as `cargo new shop` makes it.
    fn with_a_project(test: &str) -> Self {
        let folder = Self::new(test);
        fs::create_dir(folder.0.join("src")).unwrap();
        fs::write(folder.0.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(folder.0.join("Cargo.toml"), MANIFEST).unwrap();
        folder
    }

    /// A folder where cargo builds several programs together.
    fn with_a_group(test: &str) -> Self {
        let folder = Self::new(test);
        fs::write(folder.0.join("Cargo.toml"), "[workspace]\nmembers = [\"till\"]\n").unwrap();
        folder
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

const MANIFEST: &str =
    "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n";

/// On Windows, where nobody types it.
const START_OF_A_WHOLE_PATH: &str = r"\\?\";

fn cookbook(folder: &Path, words: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cookbook"));
    command.args(words).current_dir(folder).env("CARGO_NET_OFFLINE", "true").output().unwrap()
}

/// The whole name of a folder. The temporary one may come with another: a short one on Windows, as `C:\Users\RUNNER~1`, or through a link on
/// macOS. The command tells the name that the system gives it, and that is not the same one everywhere.
fn whole(folder: &Path) -> PathBuf {
    let whole = fs::canonicalize(folder).unwrap().display().to_string();
    whole.trim_start_matches(START_OF_A_WHOLE_PATH).into()
}

fn said(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// An empty crate in the place of the one that `fee-of` needs: cargo finds it here, and asks nobody.
fn with_a_stand_in(manifest: &str, folder: &Path) -> String {
    let stand_in = folder.join("stand-in");
    fs::create_dir_all(stand_in.join("src")).unwrap();
    fs::write(stand_in.join("src/lib.rs"), "").unwrap();
    let package = MANIFEST.replace("shop", "bitcoin2050-primitives").replace("0.1.0", "1.0.0");
    fs::write(stand_in.join("Cargo.toml"), package).unwrap();
    let place = stand_in.display().to_string().replace('\\', "/");
    format!("{manifest}\n[patch.crates-io]\nbitcoin2050-primitives = {{ path = \"{place}\" }}\n")
}

#[test]
fn passing_a_program_is_added_to_the_project_where_somebody_is() {
    let shop = TestFolder::with_a_project("added");
    fs::write(shop.0.join("Cargo.toml"), with_a_stand_in(MANIFEST, &shop.0)).unwrap();
    // From a folder below, as from the first one, and twice: the second time finds it there, and says so.
    let mut told = vec![];
    for _ in 0..2 {
        let output = cookbook(&shop.0.join("src"), &["add", "fee-of"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output.stderr));
        assert!(said(&output.stdout).contains("\n\nuse ::fee_of::fee;\n\n"));
        told.push(said(&output.stdout).lines().next().unwrap_or_default().to_owned());
    }
    let place = fs::canonicalize(shop.0.join("fee-of")).unwrap().display().to_string();
    let place = place.trim_start_matches(r"\\?\"); // the start of a whole path on Windows, that nobody types
    let first = format!(
        "fee-of is in {place}, and in your Cargo.toml. At the top of the file that calls it:"
    );
    let second = format!(
        "fee-of was there already, in {place}, and nothing has changed. At the top of the file that calls it:"
    );
    assert_eq!(told, [first, second]);
    let manifest = fs::read_to_string(shop.0.join("Cargo.toml")).unwrap();
    assert_eq!(manifest.matches("path = \"fee-of\"").count(), 1, "{manifest}");
    assert!(shop.0.join("fee-of/src/lib.rs").is_file());
    assert!(!shop.0.join("src/fee-of").exists());
}

/// What the tests expect to read starts with this name.
#[test]
fn derived_the_folder_of_a_test_has_its_whole_name() {
    let folder = TestFolder::new("whole");
    assert_eq!(folder.0, whole(&folder.0));
}

/// The reader finds in the answer the name that their terminal shows, and not another one of the same folder.
#[cfg(windows)]
#[test]
fn neutral_a_folder_keeps_the_short_name_that_it_was_entered_by() {
    let shop = TestFolder::with_a_project("entered-by-a-short-name");
    fs::write(shop.0.join("Cargo.toml"), with_a_stand_in(MANIFEST, &shop.0)).unwrap();
    let mut shell = Command::new("cmd");
    shell.args(["/d", "/c", "for %I in (.) do @echo %~snxI"]).current_dir(&shop.0);
    let short_name = said(&shell.output().unwrap().stdout);
    let entered = shop.0.with_file_name(short_name.trim());

    let output = cookbook(&entered, &["add", "fee-of"]);

    let told = format!("fee-of is in {}, and", entered.join("fee-of").display());
    assert!(said(&output.stdout).starts_with(&told), "{told}: {output:?}");
    assert!(shop.0.join("fee-of/src/lib.rs").is_file());
}

/// The page has its reader write `use bitcoin2050_primitives::…`: a program does not see the crates of its library, so they are in its own
/// `Cargo.toml`, and what the reader had chosen stays.
#[test]
fn passing_the_crates_that_the_page_names_are_added_with_the_program() {
    let shop = TestFolder::with_a_project("crates");
    fs::write(shop.0.join("Cargo.toml"), with_a_stand_in(MANIFEST, &shop.0)).unwrap();
    let output = cookbook(&shop.0, &["add", "fee-of"]);
    let told = "Your Cargo.toml has what that code names too: `bitcoin2050-primitives`.";
    assert!(said(&output.stdout).contains(told), "{}", said(&output.stdout));
    let manifest = fs::read_to_string(shop.0.join("Cargo.toml")).unwrap();
    let (before, dependencies) = manifest.split_once("[dependencies]\n").unwrap();
    assert!(!before.contains("bitcoin2050"));
    assert!(
        dependencies.starts_with("bitcoin2050-primitives = \"1.0.0\"\nfee-of = "),
        "{manifest}"
    );
}

/// The attacker of a page is for the tests of its reader: it came in their program, with a crate that has a part in C, and cargo said at each build that it serves
/// for nothing.
#[test]
fn derived_what_a_page_gives_for_tests_is_no_part_of_the_program() {
    let shop = TestFolder::with_a_project("for-tests");
    let stand_ins = with_a_stand_in(MANIFEST, &shop.0).replace("primitives", "p2p");
    let crate_of_the_page = shop.0.join("stand-in/Cargo.toml");
    let its_manifest = fs::read_to_string(&crate_of_the_page).unwrap();
    fs::write(&crate_of_the_page, its_manifest.replace("primitives", "p2p")).unwrap();
    fs::write(shop.0.join("Cargo.toml"), stand_ins).unwrap();
    let output = cookbook(&shop.0, &["add", "attack-a-call"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output.stderr));
    let told = said(&output.stdout);
    assert!(told.contains(", for your tests alone."), "{told}");
    assert!(told.contains("\n\n#[cfg(test)]\nuse attack_a_call::attacker;\n\n"), "{told}");
    let manifest = fs::read_to_string(shop.0.join("Cargo.toml")).unwrap();
    let (program, tests) = manifest.split_once("[dev-dependencies]\n").unwrap();
    assert!(tests.contains("attack-a-call = ") && !program.contains("attack-a-call"), "{manifest}");
}

#[test]
fn neutral_a_crate_that_was_there_keeps_its_version() {
    let shop = TestFolder::with_a_project("chosen");
    let chosen = "bitcoin2050-primitives = { version = \"1\", default-features = false }\n";
    let manifest = with_a_stand_in(&[MANIFEST, chosen].concat(), &shop.0);
    fs::write(shop.0.join("Cargo.toml"), manifest).unwrap();
    let output = cookbook(&shop.0, &["add", "fee-of"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output.stderr));
    let manifest = fs::read_to_string(shop.0.join("Cargo.toml")).unwrap();
    assert!(manifest.contains(chosen), "{manifest}");
    assert_eq!(
        manifest.matches("\nbitcoin2050-primitives = {").count(),
        2,
        "one is the stand-in: {manifest}"
    );
}

/// Cargo refuses two packages of one name in a group: the program is there once, and each of the group may call it.
#[test]
fn passing_two_programs_of_a_group_call_the_same_one() {
    let group = TestFolder::new("shared");
    let members = "[workspace]\nresolver = \"3\"\nmembers = [\"till\", \"stock\"]\n";
    fs::write(group.0.join("Cargo.toml"), with_a_stand_in(members, &group.0)).unwrap();
    for name in ["till", "stock"] {
        fs::create_dir_all(group.0.join(name).join("src")).unwrap();
        fs::write(group.0.join(name).join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(group.0.join(name).join("Cargo.toml"), MANIFEST.replace("shop", name)).unwrap();
    }
    for name in ["till", "stock"] {
        let output = cookbook(&group.0.join(name), &["add", "fee-of"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output.stderr));
        let manifest = fs::read_to_string(group.0.join(name).join("Cargo.toml")).unwrap();
        assert!(manifest.contains("path = \"../fee-of\""), "{manifest}");
    }
    // Cargo warns, at each command, of a program that says how the others are built.
    let mut cargo = Command::new("cargo");
    cargo.args(["metadata", "--offline", "--format-version", "1"]).current_dir(&group.0);
    let read = cargo.output().unwrap();
    assert!(read.status.success() && !said(&read.stderr).contains("warning"), "{read:?}");
}

/// The crates of `fee-of` are nowhere here, and cargo may ask nobody.
#[test]
fn breaking_what_cargo_refuses_leaves_the_project_as_it_was() {
    let shop = TestFolder::with_a_project("refused");
    let mut command = Command::new(env!("CARGO_BIN_EXE_cookbook"));
    command.args(["add", "fee-of"]).current_dir(&shop.0).env("CARGO_NET_OFFLINE", "true");
    let output = command.env("CARGO_HOME", shop.0.join("empty-home")).output().unwrap();
    let words = "cargo did not take it, and says why above. Your project is as it was\n";
    assert!(said(&output.stderr).ends_with(words), "{}", said(&output.stderr));
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(fs::read_to_string(shop.0.join("Cargo.toml")).unwrap(), MANIFEST);
    assert!(!shop.0.join("fee-of").exists());
}

#[test]
fn breaking_two_projects_of_one_name_are_refused_before_anything_is_written() {
    let shop = TestFolder::with_a_project("same-name");
    fs::write(shop.0.join("Cargo.toml"), MANIFEST.replace("shop", "fee-of")).unwrap();
    let output = cookbook(&shop.0, &["add", "fee-of"]);
    let advice = "cargo cannot have both. Give yours another name in its Cargo.toml";
    assert_eq!(said(&output.stderr), format!("your project is named fee-of too, and {advice}\n"));
    assert!(!shop.0.join("fee-of").exists());
}

#[test]
fn breaking_there_is_no_project_to_add_to() {
    let folder = TestFolder::new("nowhere");
    let output = cookbook(&folder.0, &["add", "gift-cards"]);
    let advice = "`cargo new shop` makes one, and `cookbook take gift-cards` another";
    assert_eq!(said(&output.stderr), format!("there is no project of Rust here: {advice}\n"));
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn breaking_a_folder_of_yours_with_this_name_is_left_as_it_is() {
    let shop = TestFolder::with_a_project("yours");
    fs::create_dir(shop.0.join("gift-cards")).unwrap();
    fs::write(shop.0.join("gift-cards/mine.txt"), "a year of work").unwrap();
    let output = cookbook(&shop.0, &["add", "gift-cards"]);
    let advice = "give it another name, then `cookbook add gift-cards` again";
    let words = format!("gift-cards is yours, and not this program: {advice}\n");
    assert!(said(&output.stderr).ends_with(&words), "{}", said(&output.stderr));
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(fs::read_to_string(shop.0.join("Cargo.toml")).unwrap(), MANIFEST);
    assert_eq!(fs::read_dir(shop.0.join("gift-cards")).unwrap().count(), 1);
}

/// The bracket that closes was lost: it is no group of programs.
#[test]
fn breaking_a_damaged_manifest_is_named() {
    let folder = TestFolder::with_a_group("damaged");
    let manifest = folder.0.join("Cargo.toml");
    fs::write(&manifest, "[package\nname = \"shop\"\n").unwrap();

    let output = cookbook(&folder.0, &["add", "gift-cards"]);

    let words = "Cargo.toml has no line `[package]`, and cargo builds nothing without it\n";
    assert!(said(&output.stderr).ends_with(words), "{}", said(&output.stderr));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn breaking_a_group_of_programs_is_not_the_one_that_calls() {
    let group = TestFolder::with_a_group("group");
    let output = cookbook(&group.0, &["add", "gift-cards"]);
    let advice = "is a group of programs: go in the folder of the one that is to call it\n";
    assert!(said(&output.stderr).ends_with(advice), "{}", said(&output.stderr));
    assert_eq!(output.status.code(), Some(1));
    assert!(!group.0.join("gift-cards").exists());
}

/// Cargo refuses a project that is under a group and not in it, unless it says that it stands apart.
#[test]
fn neutral_a_project_taken_beside_other_programs_leaves_them_alone() {
    let group = TestFolder::with_a_group("beside");
    let before = fs::read(group.0.join("Cargo.toml")).unwrap();
    assert_eq!(cookbook(&group.0, &["take", "gift-cards"]).status.code(), Some(0));
    assert_eq!(fs::read(group.0.join("Cargo.toml")).unwrap(), before);
    let apart = "\n[workspace]\n";
    let manifest =
        |folder: &Path| fs::read_to_string(folder.join("gift-cards/Cargo.toml")).unwrap();
    assert!(manifest(&group.0).ends_with(apart));
    let alone = TestFolder::with_a_project("under-one");
    cookbook(&alone.0, &["take", "gift-cards"]);
    assert!(!manifest(&alone.0).contains(apart));
}

#[test]
fn neutral_a_name_with_spaces_is_shown_as_a_terminal_takes_it() {
    let folder = TestFolder::new("spaces");
    let output = cookbook(&folder.0, &["take", "send-file", "to my accountant"]);
    assert!(said(&output.stdout).contains("\n    cd \"to my accountant\"\n"));
    assert!(folder.0.join("to my accountant/Cargo.toml").is_file());
}

#[test]
fn passing_a_project_is_taken_in_folders_that_are_not_there_yet() {
    let folder = TestFolder::new("deep");
    let taken = cookbook(&folder.0, &["take", "fee-of", "work/2027/fees"]);
    assert!(taken.status.success(), "{}", said(&taken.stderr));
    assert!(folder.0.join("work/2027/fees/src/main.rs").is_file());
}

/// `remote-switch` calls the script that turns the pump: one that may not run opens nothing.
#[cfg(unix)]
#[test]
fn passing_a_script_of_a_project_may_run() {
    use std::os::unix::fs::PermissionsExt as _;

    let folder = TestFolder::new("scripts");
    assert!(cookbook(&folder.0, &["take", "remote-switch"]).status.success());
    let rights = |name: &str| {
        let file = folder.0.join("remote-switch").join(name);
        fs::metadata(file).unwrap().permissions().mode() & 0o111
    };
    assert_ne!(rights("turn-pump"), 0);
    assert_eq!(rights("src/main.rs"), 0);
}

#[test]
fn neutral_a_project_is_taken_far_from_any_other() {
    let folder = TestFolder::new("alone");
    let output = cookbook(&folder.0, &["take", "send-file", "to-my-accountant"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output.stderr));
    assert!(said(&output.stdout).contains("\n    cd to-my-accountant\n    cargo run --release\n"));
    let names: Vec<_> =
        fs::read_dir(&folder.0).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["to-my-accountant"]);
}

#[test]
fn inverse_help_is_an_answer_and_a_wrong_line_an_error() {
    let folder = TestFolder::new("help");
    let asked = cookbook(&folder.0, &["--help"]);
    let wrong = cookbook(&folder.0, &["tkae", "send-file"]);
    assert_eq!((asked.status.code(), wrong.status.code()), (Some(0), Some(1)));
    assert!(said(&asked.stdout).starts_with("usage: cookbook find <words>"));
    assert_eq!(said(&asked.stdout), said(&wrong.stderr));
    // Behind another word too, and a wrong option is no name of a folder.
    let behind = cookbook(&folder.0, &["take", "send-file", "--help"]);
    assert_eq!(said(&behind.stdout), said(&asked.stdout));
    let option = cookbook(&folder.0, &["take", "send-file", "--bord"]);
    assert_eq!(said(&option.stderr), said(&wrong.stderr));
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn derived_the_license_is_said_before_somebody_builds_on_it() {
    let folder = TestFolder::new("license");
    let under_the_agpl = "under the GNU AGPL: whoever receives your program, or uses it over a network, may ask for its source.";
    let of = |name: &str| said(&cookbook(&folder.0, &["take", name]).stdout);
    assert!(of("gift-cards").contains(under_the_agpl));
    assert!(!of("send-file").contains("AGPL"));
}
