use std::fs;
use std::path::PathBuf;

use crate::answer_to;
use crate::board::firmware_of;
use crate::book::{Book, sections_of};
use crate::crates::{UNDER_THE_AGPL, crates_of};
use crate::project::Project;
use crate::readme::{BOARD_OF_ALL, BOOK_ONLINE, line_of_the_page, title_of_the_steps};
use crate::search::search;
use crate::shell::names_in;
use crate::sources::{included_in, is_called, sources_of};

/// A folder for one test, that goes away with it.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("cookbook-command-{}-{test}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn project_of(name: &str) -> Project {
    let book = Book::open();
    Project::of(&book, book.recipe(name).unwrap())
}

fn text_of(project: &Project, file: &str) -> String {
    String::from_utf8(project.files[file].clone()).unwrap()
}

#[test]
fn passing_a_project_has_the_crates_the_files_and_the_page() {
    let project = project_of("send-file");
    let files: Vec<&str> = project.files.keys().map(String::as_str).collect();
    let expected = [
        ".gitignore",
        "Cargo.toml",
        "LICENSE",
        "NOTICE",
        "README.md",
        "cover.svg",
        "drawing.svg",
        "sample/access.log",
        "sample/chain.txt",
        "src/held_file.rs",
        "src/lib.rs",
        "src/main.rs",
        "src/nodes.rs",
        "src/on_screen.rs",
        "src/transfer.rs",
    ];
    assert_eq!(files, expected);
    assert!(text_of(&project, "Cargo.toml").contains("bitcoin2050-private-line = "));
    // `main.rs` takes all of it, and somebody else what the page shows.
    let main = text_of(&project, "src/main.rs");
    assert!(main.contains("\nuse send_file::{nodes, transfer};\n"));
    assert_eq!(project.call, "use send_file::transfer;");
}

/// An encrypted call is no node of Bitcoin: whoever takes one gets neither the crate of these nodes nor its part in C.
#[test]
fn derived_a_private_call_brings_nothing_of_bitcoin() {
    for name in ["private-line", "private-chat", "send-file"] {
        let project = project_of(name);
        let manifest = text_of(&project, "Cargo.toml");
        assert!(manifest.contains("bitcoin2050-private-line = "), "{name}");
        assert!(!manifest.contains("bitcoin2050-p2p"), "{name}");
        assert!(!project.needs_a_c_compiler, "{name}");
        assert!(!text_of(&project, "README.md").contains("C compiler"), "{name}");
    }
    // One that talks with these nodes still says what it needs.
    let node = project_of("fetch-block");
    assert!(text_of(&node, "Cargo.toml").contains("bitcoin2050-p2p = "));
    assert!(node.needs_a_c_compiler);
}

#[test]
fn passing_the_words_of_somebody_find_the_program() {
    let book = Book::open();
    let first = |typed: &str| search(&book, typed).first().map(|recipe| recipe.name.clone());
    assert_eq!(first("send a file").as_deref(), Some("send-file"));
    assert_eq!(first("photo twice").as_deref(), Some("find-duplicates"));
    assert_eq!(first("captcha").as_deref(), Some("form-guard"));
    assert_eq!(first("Gift Card").as_deref(), Some("gift-cards"));
    // In one or in many, and only the programs that have both words.
    assert_eq!(first("captchas").as_deref(), Some("form-guard"));
    let both = search(&book, "photos twice");
    assert_eq!(both.iter().map(|recipe| &recipe.name).collect::<Vec<_>>(), ["find-duplicates"]);
    assert_eq!(first("zorglub"), None);
    // These say nothing of what is searched for.
    assert_eq!(first("the a in"), None);
}

/// What engineers of other trades typed, and the program that they were looking for.
#[test]
fn passing_the_words_of_a_trade_find_its_program() {
    let book = Book::open();
    for (typed, wanted) in [
        ("mqtt", "publish"),
        ("message queue", "job-queue"),
        ("ledger", "gift-cards"),
        ("iban", "shared-ids"),
        ("reconcile", "compare-tables"),
        ("split a file between computers", "spread-file"),
        ("random inspection", "public-draw"),
        ("command signed by several people", "release-gate"),
        ("command signed by several people", "two-of-three"),
        ("two people must approve", "two-of-three"),
        ("certified copy", "file-in-a-batch"),
        ("keep a deed for a hundred years", "deeds-register"),
        ("sign firmware", "device-update"),
        ("update a machine", "device-update"),
        ("telecommand", "remote-switch"),
        ("alarm threshold", "user-rules"),
        ("calibration", "signed-readings"),
        ("syslog", "collect-logs"),
        ("cdr", "send-file"),
        ("calibration", "sign-files"),
        ("secure boot", "device-update"),
        ("plc firmware", "device-update"),
        ("electricity", "smart-meter"),
        ("tamper evident log", "signed-journal"),
        ("random access", "hour-of-a-log"),
        ("md5sum", "folder-fingerprints"),
        ("vcf", "sealed-table"),
        ("fastq", "many-files-in-one"),
        ("tsv", "compare-tables"),
    ] {
        let found = search(&book, typed);
        let first: Vec<&str> = found.iter().take(5).map(|recipe| recipe.name.as_str()).collect();
        assert!(first.contains(&wanted), "{typed}: {first:?}");
    }
}

/// What five more engineers typed: of a television, of the buses, of drinking water, of elections and of an observatory. The program that
/// they were looking for is on the first screen, near the top.
#[test]
fn passing_the_words_of_five_readers_find_their_program() {
    let book = Book::open();
    let mut lost = vec![];
    for (typed, wanted) in [
        ("rushes", "rushes-shuttle"),
        ("mxf", "rushes-shuttle"),
        ("tape", "rushes-shuttle"),
        ("transcode", "share-work"),
        ("render farm", "share-work"),
        ("render farm", "job-queue"),
        ("copy between studios", "rushes-shuttle"),
        ("same files on two disks", "folder-fingerprints"),
        ("compress", "compress-files"),
        ("large file terabytes", "compress-files"),
        ("video", "serve-videos"),
        ("checksum", "folder-fingerprints"),
        ("priority jobs", "job-queue"),
        ("resume a copy", "send-file"),
        ("convert files several computers", "share-work"),
        ("ticket", "ticket-doors"),
        ("validator", "ticket-doors"),
        ("anti-passback", "ticket-doors"),
        ("barcode", "ticket-doors"),
        ("nfc", "ticket-doors"),
        ("deny list", "price-table"),
        ("blocked cards", "price-table"),
        ("sync at night", "price-table"),
        ("depot", "price-table"),
        ("fare table", "price-table"),
        ("replay", "attack-a-call"),
        ("replay", "private-line"),
        ("fraud", "sign-messages"),
        ("firmware PLC", "device-update"),
        ("water", "smart-meter"),
        ("water", "firmware-update"),
        ("readings twenty years", "sealed-readings"),
        ("pump", "remote-switch"),
        ("chlorine", "sealed-readings"),
        ("vote", "signed-journal"),
        ("ballot", "sealed-table"),
        ("tally", "sealed-table"),
        ("recount", "public-draw"),
        ("election", "release-gate"),
        ("quorum", "two-of-three"),
        ("minutes signed by several", "release-gate"),
        ("minutes signed by several", "sign-together"),
        ("copy between sites", "spread-file"),
        ("mirror folder to another site", "folder-fingerprints"),
        ("alert", "publish"),
        ("alert in one second", "publish"),
        ("notification", "publish"),
        ("telescope images", "sealed-files"),
        ("FITS", "folder-fingerprints"),
        ("time series", "sensor-readings"),
        ("astronomy", "many-files-in-one"),
        ("copies", "spread-file"),
    ] {
        let found = search(&book, typed);
        let first: Vec<&str> = found.iter().take(5).map(|recipe| recipe.name.as_str()).collect();
        if !first.contains(&wanted) {
            lost.push(format!("{typed}: {wanted} is not in {first:?}"));
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// A word that begins as the one that was typed is worth less than the word itself, wherever it stands.
#[test]
fn neutral_a_whole_word_comes_before_the_beginning_of_another() {
    let book = Book::open();
    let found = search(&book, "compress");
    let place = |name: &str| found.iter().position(|recipe| recipe.name == name);
    assert_eq!(place("compress-files"), Some(0));
    assert!(place("compressed-log") > place("compress-files"));
}

/// The key Tab ends the name of a folder with a slash.
#[test]
fn neutral_a_slash_after_a_name_changes_nothing() {
    let page = |name: &str| answer_to(&["show", name]).map_err(|error| error.to_string());
    assert!(page("private-line/").is_ok());
    assert_eq!(page("private-line/"), page("private-line"));
    let elsewhere = page("private/line").unwrap_err();
    assert!(elsewhere.starts_with("no program is named private/line"), "{elsewhere}");
    let folder = TestFolder::new("slash");
    let shop = folder.0.join("shop");
    let taken = answer_to(&["take", "send-file/", &shop.display().to_string()]).unwrap();
    assert!(taken.contains(" is a project, that builds as it is"), "{taken}");
}

/// The first letters of a word are not that word: a heartbeat between two computers is no heart.
#[test]
fn breaking_a_longer_word_is_not_the_one_searched_for() {
    let book = Book::open();
    let names = |typed: &str| -> Vec<String> {
        search(&book, typed).iter().map(|recipe| recipe.name.clone()).collect()
    };
    assert_eq!(names("heart sensor"), ["heart-patch"]);
    assert!(names("encrypt").contains(&"send-file".to_owned()));
}

/// The demonstration of a page plays an attacker, that nobody takes for a part of the program.
#[test]
fn derived_the_line_to_write_names_no_attacker() {
    let book = Book::open();
    for recipe in &book.recipes {
        let call = Project::of(&book, recipe).call;
        let is_about_attacks = recipe.name == "attack-a-call";
        assert!(is_about_attacks || !call.contains("attacker"), "{}: {call}", recipe.name);
    }
}

/// Those who take a program have it without its tests, and `cargo test` builds all the same: nothing is left of a module that only the tests of a Unix
/// have, nor of the words that were over the line of another one.
#[test]
fn derived_nothing_is_left_of_the_lines_that_a_project_does_without() {
    let book = Book::open();
    for recipe in &book.recipes {
        let program = text_of(&Project::of(&book, recipe), "src/main.rs");
        let is_of_the_tests = |line: &str| line.starts_with("#[cfg(") && line.contains("test");
        assert!(!program.lines().any(is_of_the_tests), "{}", recipe.name);
        let lines: Vec<&str> = program.lines().collect();
        let is_over_nothing = |pair: &[&str]| pair[0].starts_with("///") && pair[1].is_empty();
        assert!(!lines.windows(2).any(is_over_nothing), "{}", recipe.name);
    }
}

/// What the page writes at the top of the file of its reader: `use plan::milestones;`. What a file of the book takes from another is not for them.
#[test]
fn derived_the_line_to_write_names_what_the_page_imports() {
    assert_eq!(project_of("order-tasks").call, "use order_tasks::{list, plan};");
    let gift_cards = project_of("gift-cards");
    assert_eq!(gift_cards.call, "use gift_cards::cards;");
    // `Cards::open` gives back an error of this one.
    assert_eq!(gift_cards.other_modules, ["command", "counted", "things"]);
    assert!(
        text_of(&gift_cards, "README.md").contains("It has `command`, `counted` and `things` too")
    );
    let book = Book::open();
    for recipe in &book.recipes {
        let project = Project::of(&book, recipe);
        let library = text_of(&project, "src/lib.rs");
        for name in library.lines().filter_map(|line| line.strip_prefix("pub mod ")) {
            let name = name.trim_end_matches(';');
            let is_in_the_line = is_called(&project.call.replace([',', '}'], ";"), name);
            let is_beside = project.other_modules.iter().any(|other| other == name);
            assert!(is_in_the_line != is_beside, "{}: {name}", recipe.name);
        }
    }
}

/// Whoever adds a program writes the code of its page: each crate that this code names is for them too, and so is one whose type a function
/// takes. `compress-files` shows `pack(path, level)`, and a level comes from `bitcoin2050-zstd`.
#[test]
fn derived_every_crate_that_the_page_names_is_for_the_caller() {
    let names = |project: &Project| -> Vec<String> {
        project.crates_of_the_caller.iter().map(|one| one.name.clone()).collect()
    };
    assert_eq!(names(&project_of("compress-files")), ["bitcoin2050-zstd"]);
    assert_eq!(names(&project_of("send-file")), ["bitcoin2050-private-line"]);
    assert!(names(&project_of("order-tasks")).is_empty());
    let book = Book::open();
    for recipe in &book.recipes {
        let project = Project::of(&book, recipe);
        let steps = recipe.section.split("\n```rust,ignore\n").skip(1);
        let steps = steps.filter_map(|block| block.split("\n```").next());
        for line in
            steps.flat_map(str::lines).filter_map(|line| line.strip_prefix("use bitcoin2050_"))
        {
            let name = line.split("::").next().unwrap().replace('_', "-");
            let is_given = names(&project).contains(&format!("bitcoin2050-{name}"));
            assert!(is_given, "{}: its page writes `use bitcoin2050_{line}`", recipe.name);
        }
        // By hand, the page of the project says them.
        let readme = text_of(&project, "README.md");
        let add = if project.is_for_tests { "cargo add --dev" } else { "cargo add" };
        for one in &project.crates_of_the_caller {
            assert!(
                readme.contains(&format!("\n{add} {}\n", one.for_cargo_add())),
                "{}",
                recipe.name
            );
        }
    }
}

/// Cargo warns, on a Mac or on Linux, of a crate that serves on Windows alone.
#[test]
fn derived_a_crate_for_windows_is_asked_for_there_alone() {
    let manifest = text_of(&project_of("send-file"), "Cargo.toml");
    let (for_all, for_windows) =
        manifest.split_once("\n[target.'cfg(windows)'.dependencies]\n").unwrap();
    assert!(
        !for_all.contains("winapi-util") && for_windows.starts_with("winapi-util = "),
        "{manifest}"
    );
    assert!(!text_of(&project_of("gift-cards"), "Cargo.toml").contains("cfg(windows)"));
}

/// Every page that has it says it in the table of Windows, and each of its programs brings it: without it, a project does not build there.
#[test]
fn passing_every_program_that_names_the_crate_for_windows_brings_it() {
    for recipe in
        ["bill-to-check", "collect-logs", "find-duplicates", "send-file", "signed-journal"]
    {
        let manifest = text_of(&project_of(recipe), "Cargo.toml");
        assert!(
            manifest.contains("\n[target.'cfg(windows)'.dependencies]\nwinapi-util = "),
            "{recipe}: {manifest}"
        );
    }
}

/// The commands of the page of a project read what is in it, a whole folder too.
#[test]
fn passing_a_folder_that_the_page_reads_is_in_the_project() {
    let project = project_of("night-sync");
    let of_the_sample: Vec<&str> = project
        .files
        .keys()
        .map(String::as_str)
        .filter(|name| name.starts_with("sample/"))
        .collect();
    let packs = ["blocked-a-1", "blocked-a-2", "fares", "table-a", "zones"];
    let packs = packs.map(|name| format!("sample/catalogue/packs/{name}.txt"));
    let mut expected = vec!["sample/catalogue/catalogue.csv"];
    expected.extend(packs.iter().map(String::as_str));
    expected.push("sample/day.csv");
    assert_eq!(of_the_sample, expected);
    let readme = text_of(&project, "README.md");
    assert!(readme.contains(" depot.secret buses journals sample/catalogue\n"), "{readme}");
    assert!(readme.contains(" depot.public sample/day.csv 150 on-board\n"));
}

/// The page of the book promises tests, and a project has none: it says where they are.
/// The commands of twelve pages read the folder `sample`, and their projects had nothing in it.
#[test]
fn passing_each_project_has_all_the_samples_that_its_commands_read() {
    let book = Book::open();
    let mut lacking = vec![];
    for recipe in &book.recipes {
        let project = Project::of(&book, recipe);
        // A recipe that has a folder of its own calls it so in its project.
        let its_folder = format!("{}/{}/", recipe.page, recipe.name);
        let mut samples = book.files_in(&format!("{its_folder}sample"));
        if samples.is_empty() {
            samples = book.files_in("sample");
        }
        let page = text_of(&project, "README.md");
        let commands = page.split("```sh\n").skip(1).filter_map(|rest| rest.split("```").next());
        for word in commands.flat_map(names_in).filter(|word| !word.contains('*')) {
            let word = word.trim_start_matches("./").trim_end_matches(['/', ',']);
            let wanted: Vec<&str> = match word {
                "sample" => samples
                    .iter()
                    .map(|name| name.strip_prefix(&its_folder).unwrap_or(name))
                    .collect(),
                file if file.starts_with("sample/") => vec![file],
                _ => vec![],
            };
            let is_there = |file: &&str| {
                let folder = format!("{file}/");
                project.files.keys().any(|name| name == file || name.starts_with(&folder))
            };
            if !wanted.iter().all(is_there) {
                lacking.push(format!("{}: {word}", recipe.name));
            }
        }
    }
    assert!(lacking.is_empty(), "{lacking:#?}");
}

/// The page of `search-logs` starts by packing a log, behind a `&&`, and its project did not say where that program comes from.
#[test]
fn passing_a_project_names_the_other_programs_wherever_a_line_starts_them() {
    let page = text_of(&project_of("search-logs"), "README.md");
    let (before, _) = page.split_once("\n## ").unwrap();
    assert!(before.contains("cookbook-zstd --bin pack-old-logs\n"), "{before}");
    let alone = text_of(&project_of("pack-old-logs"), "README.md");
    assert!(!alone.split_once("\n## ").unwrap().0.contains("another program of the book"));
}

/// Three deeds are held by the code, and read by a command: the second place took the first one away.
#[test]
fn inverse_a_file_that_the_code_holds_is_a_sample_too() {
    let deeds = project_of("deeds-register");
    for place in ["src", "sample"] {
        assert!(!text_of(&deeds, &format!("{place}/will-of-anne.txt")).is_empty(), "{place}");
    }
    let form = project_of("form-guard");
    let pages = form.files.keys().filter(|name| name.ends_with("page.html"));
    assert_eq!(pages.collect::<Vec<_>>(), ["src/page.html"]);
}

/// Cargo refuses a program that is there already: the page of the second project stopped there.
#[test]
fn derived_a_program_that_is_there_already_stops_no_page() {
    let asks_again = text_of(&project_of("flight-recorder"), "README.md");
    assert!(asks_again.contains("\ncargo install --force --path .\n"));
    assert!(asks_again.contains("`already exists in destination`: you have it, go on."));
    let alone = text_of(&project_of("search-files"), "README.md");
    assert!(!alone.contains("already exists in destination"));
}

#[test]
fn derived_a_project_says_where_its_tests_are() {
    let readme = text_of(&project_of("send-file"), "README.md");
    let place = format!("{BOOK_ONLINE}/blob/main/private-line/send-file/tests.rs");
    assert!(readme.contains(&format!("Its tests stay [in the book]({place})")), "{readme}");
}

#[test]
fn passing_every_program_of_the_book_is_on_the_list_once() {
    let book = Book::open();
    let list = answer_to(&["list"]).unwrap();
    for recipe in &book.recipes {
        let line = format!("\n  {} ", recipe.name);
        assert_eq!(list.matches(&line).count(), 1, "{}", recipe.name);
    }
}

#[test]
fn passing_a_device_has_a_project_for_its_board() {
    let book = Book::open();
    let project = firmware_of(&book, book.recipe("ship-report").unwrap(), "nrf52840").unwrap();
    for file in
        [".cargo/config.toml", "memory.x", "src/chip.rs", "src/device.rs", "src/firmware.rs"]
    {
        assert!(project.files.contains_key(file), "{file}");
    }
    let manifest = text_of(&project, "Cargo.toml");
    assert!(manifest.contains("\nembassy-nrf = ") && manifest.contains("\nbitcoin2050-zstd = "));
    // A ship opens no session, and verifies no signature.
    assert!(!manifest.contains("curve25519") && !manifest.contains("shrincs"), "{manifest}");
    assert!(!text_of(&project, "src/main.rs").contains("#[path"));
    // The crates of a chip may ask for a later Rust than the book.
    assert!(manifest.contains("\nrust-version = \"1.89\"\n"));
    let on_the_esp32 =
        firmware_of(&book, book.recipe("field-station").unwrap(), "esp32c3").unwrap();
    assert!(!text_of(&on_the_esp32, "Cargo.toml").contains("\nrust-version = \"1.89\"\n"));
}

#[test]
fn breaking_a_folder_without_a_name_is_told() {
    let error = answer_to(&["take", "smart-meter", ""]).unwrap_err().to_string();
    let advice = "give one, as in `cookbook take smart-meter my-smart-meter`";
    assert_eq!(error, format!("the folder has no name: {advice}"));
}

#[test]
fn breaking_a_folder_that_is_there_is_left_as_it_is() {
    let folder = TestFolder::new("there");
    let shop = folder.path("shop");
    fs::create_dir(&shop).unwrap();
    fs::write(folder.path("shop/mine.txt"), "a year of work").unwrap();
    let error = answer_to(&["take", "gift-cards", &shop]).unwrap_err().to_string();
    let advice = "give another name, as in `cookbook take gift-cards my-gift-cards`";
    assert_eq!(error, format!("{shop} is there already: {advice}"));
    assert_eq!(fs::read_dir(&shop).unwrap().count(), 1);
}

#[test]
fn breaking_a_name_that_is_not_in_the_book_shows_those_near_it() {
    let error = answer_to(&["take", "gift-card"]).unwrap_err().to_string();
    assert!(error.starts_with("no program is named gift-card. Near it:\n\ngift-cards "), "{error}");
    let error = answer_to(&["show", "zorglub"]).unwrap_err().to_string();
    assert_eq!(error, "no program is named zorglub: `cookbook list` shows them all");
    let error = answer_to(&["find", "zorglub"]).unwrap_err().to_string();
    assert_eq!(error, "nothing for \"zorglub\": try another word, or `cookbook list`");
}

/// Without its dash, with two letters in the wrong order, or one too many: the name is near, though no word of it is in the book.
#[test]
fn breaking_a_name_with_a_slip_shows_the_one_that_was_meant() {
    for (typed, meant) in [
        ("jobqueue", "job-queue"),
        ("sendfile", "send-file"),
        ("job_queue", "job-queue"),
        ("gfit-cards", "gift-cards"),
        ("privte-line", "private-line"),
        ("Zstd-Proxy", "zstd-proxy"),
    ] {
        let error = answer_to(&["take", typed]).unwrap_err().to_string();
        let expected = format!("no program is named {typed}. Near it:\n\n{meant} ");
        assert!(error.starts_with(&expected), "{error}");
        let found = answer_to(&["find", typed]).unwrap();
        assert!(found.starts_with(&format!("{meant} ")), "{typed}: {found}");
    }
}

#[test]
fn breaking_a_board_that_the_book_does_not_have_names_those_that_it_has() {
    let book = Book::open();
    let asked = |name: &str| firmware_of(&book, book.recipe(name).unwrap(), "esp32c3").err();
    assert_eq!(asked("field-station"), None);
    let boards = "heart-patch is there for these boards: nrf52840, and not for esp32c3";
    assert_eq!(asked("heart-patch").as_deref(), Some(boards));
    assert_eq!(
        asked("send-file").as_deref(),
        Some("send-file is no device: `cookbook take send-file`")
    );
}

#[test]
fn neutral_the_code_is_the_one_of_the_book() {
    let book = Book::open();
    let project = project_of("send-file");
    assert_eq!(
        text_of(&project, "src/transfer.rs"),
        book.text("private-line/send-file/transfer.rs")
    );
    assert_eq!(project.files["sample/access.log"], book.bytes("sample/access.log"));
    let run_of = |text: &str| text.split_once("\nfn main()").unwrap().1.to_owned();
    let main = run_of(&book.text("private-line/send-file/main.rs"))
        .replace("\n#[cfg(test)]\nmod tests;\n", "");
    assert_eq!(run_of(&text_of(&project, "src/main.rs")), main);
}

/// `fee-of` has a function `fee_of`, that its `main.rs` calls by this name: the library must stay within reach.
#[test]
fn inverse_a_library_and_a_function_of_the_same_name_do_not_hide_each_other() {
    let project = project_of("fee-of");
    assert_eq!(project.call, "use ::fee_of::fee;");
    assert!(text_of(&project, "src/fee.rs").contains("\npub fn fee_of("));
}

#[test]
fn neutral_the_tests_stay_in_the_book() {
    let book = Book::open();
    for recipe in &book.recipes {
        let project = Project::of(&book, recipe);
        for (name, bytes) in project.files.iter().filter(|(name, _)| name.starts_with("src/")) {
            let text = String::from_utf8_lossy(bytes);
            assert!(!text.contains("\nmod tests;"), "{}: {name}", recipe.name);
            assert!(!text.contains("#[path = \"../"), "{}: {name}", recipe.name);
            // `main.rs` is another program than the library, and reaches only what is public.
            let module = name.trim_start_matches("src/").trim_end_matches(".rs");
            let is_reached =
                text_of(&project, "src/lib.rs").contains(&format!("pub mod {module};"));
            assert!(!is_reached || !text.contains("pub(crate) "), "{}: {name}", recipe.name);
        }
    }
}

#[test]
fn inverse_what_a_page_says_to_copy_is_in_the_project() {
    let book = Book::open();
    for recipe in &book.recipes {
        let project = Project::of(&book, recipe);
        let readme = text_of(&project, "README.md");
        for link in readme.split("](").skip(1).filter_map(|rest| rest.split_once(')')) {
            let is_elsewhere = link.0.contains("://") || link.0.starts_with('#');
            let is_here = project.files.contains_key(link.0);
            assert!(is_elsewhere || is_here, "{}: {}", recipe.name, link.0);
            let its_page = format!("{BOOK_ONLINE}/blob/main/{}/README.md#", recipe.page);
            let heading = link.0.strip_prefix(&its_page).unwrap_or("a page").replace('-', " ");
            assert!(
                !readme.to_lowercase().contains(&format!("\n### {heading}\n")),
                "{}: {}",
                recipe.name,
                link.0
            );
        }
        for source in project.files.keys().filter(|name| name.ends_with(".rs")) {
            for path in included_in(&text_of(&project, source)) {
                let held = format!("src/{path}");
                assert!(project.files.contains_key(&held), "{}: {held}", recipe.name);
            }
        }
    }
}

#[test]
fn derived_the_programs_with_a_star_are_those_under_the_agpl() {
    let book = Book::open();
    let sections = sections_of(&book.text("trades/all.md"));
    let (_, tables) = sections.iter().find(|(title, _)| title == "What do you have?").unwrap();
    for recipe in &book.recipes {
        let sources = sources_of(&book, &recipe.main, &recipe.name);
        let crates = crates_of(&book, &recipe.page, sources.files.values());
        let is_under_it =
            crates.iter().any(|dependency| UNDER_THE_AGPL.contains(&dependency.name.as_str()));
        let link = tables.split(&format!("[{}](", recipe.name)).nth(1).unwrap();
        let has_a_star = link.split_once(')').unwrap().1.starts_with("[\\*](../README.md#license)");
        assert_eq!(is_under_it, has_a_star, "{}", recipe.name);
    }
}

/// `list-chain` reads the blocks, and `fees-by-day` the coins that they spent too: the curve in C comes with these alone.
#[test]
fn derived_a_program_asks_for_the_features_that_it_uses() {
    let (without, with) = (project_of("list-chain"), project_of("fees-by-day"));
    assert_eq!((without.needs_a_c_compiler, with.needs_a_c_compiler), (false, true));
    assert!(text_of(&without, "Cargo.toml").contains("\nbitcoin2050-block-files = \"1.0.0\"\n"));
    assert!(text_of(&with, "Cargo.toml").contains("features = [\"spent-coins\"]"));
    assert!(text_of(&with, "README.md").contains("It needs a C compiler too"));
    let node_command = text_of(&project_of("node-command"), "Cargo.toml");
    assert!(node_command.contains("serde_json = { version = \"1\", features = [\"raw_value\"] }"));
}

#[test]
fn derived_the_line_of_a_page_becomes_the_call_in_the_project() {
    let book = Book::open();
    for recipe in &book.recipes {
        let project = Project::of(&book, recipe);
        let readme = text_of(&project, "README.md");
        assert_eq!(readme.matches(&project.call).count(), 1, "{}", recipe.name);
        assert!(!readme.contains(&format!("[`cookbook add {}`]", recipe.name)), "{}", recipe.name);
        let of_the_page = line_of_the_page(&book, recipe);
        assert!(recipe.section.matches(&of_the_page).count() <= 1, "{}", recipe.name);
    }
}

#[test]
fn derived_the_board_that_the_pages_name_has_every_device() {
    let book = Book::open();
    let with_a_board = book.recipes.iter().filter(|recipe| !book.boards_of(recipe).is_empty());
    let devices: Vec<_> = with_a_board.collect();
    assert_eq!(devices.len(), 10);
    for device in devices {
        assert!(book.boards_of(device).contains(&BOARD_OF_ALL), "{}", device.name);
    }
}

/// "Its README.md shows what to call, under "In your project"" was said of six recipes whose page has no such heading.
#[test]
fn derived_the_command_names_a_heading_that_the_page_has() {
    let book = Book::open();
    let title_in = |name: &str| {
        let project = project_of(name);
        let readme = String::from_utf8(project.files["README.md"].clone()).unwrap();
        let title = project.title_of_the_steps;
        let is_it =
            |line: &str| line.starts_with('#') && line.trim_start_matches('#').trim() == title;
        assert!(readme.lines().any(is_it), "{name}: {title}");
        title
    };
    for recipe in &book.recipes {
        title_in(&recipe.name);
    }
    assert_eq!(title_in("fee-of"), "In your project");
    assert_eq!(title_in("fail-fast"), "For your build");
    assert_eq!(title_of_the_steps("# One\n\n```sh\n# two\n```\n\nnothing\n", "one"), None);
}
