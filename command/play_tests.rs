//! The trades, the scripts that come from the pages, and the stage where they are played, with the commands of a shell in the place of the programs.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::answer_to;
use crate::book::{Book, place_of};
use crate::play::files_to_set;
use crate::script::{Act, Hole, Script, Stays, commands_to_try, script_of};
use crate::shell::{leaves_something_at_work, names_in, programs_in, read};
use crate::sources::{included_in, joined, without_comments};
use crate::stage::{Screen, Stage};
use crate::trades::{doors_for, doors_of, what_is_seen};
use crate::workshop::{Built, Workshop, pages_of};

/// A folder for one test, that goes away with it.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("cookbook-play-{}-{test}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// A screen that a test reads.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<u8>>>);

impl io::Write for Seen {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn act(command: &str) -> Act {
    Act { command: command.to_owned(), ..Act::default() }
}

fn script(commands: &[&str]) -> Script {
    Script { acts: commands.iter().map(|command| act(command)).collect(), ..Script::default() }
}

/// What the screen shows of a play, and how it ended.
fn played(test: &str, script: &Script) -> (String, Result<(), String>) {
    let folder = TestFolder::new(test);
    let seen = Seen::default();
    let built = Built::new();
    let mut stage = Stage::new(Screen::new(seen.clone()), &folder.0, &built).unwrap();
    let ended = stage.play(script).map_err(|error| error.to_string());
    drop(stage);
    let bytes = seen.0.lock().unwrap().clone();
    (String::from_utf8(bytes).unwrap(), ended)
}

#[test]
fn passing_each_trade_shows_its_examples() {
    let book = Book::open();
    let trades = answer_to(&["trades"]).unwrap();
    for door in doors_of(&book) {
        assert!(trades.contains(&format!("{}: ", door.title)) || trades.contains(&door.title));
        let page = answer_to(&["trade", &door.name]).unwrap();
        for example in &door.examples {
            assert!(book.recipe(&example.name).is_some(), "{}", example.name);
            assert!(page.contains(&format!("\n{}: {}\n", example.name, example.have)), "{page}");
        }
    }
}

#[test]
fn passing_a_word_of_a_trade_opens_its_door() {
    let doors = doors_of(&Book::open());
    let names = |typed: &str| -> Vec<&str> {
        doors_for(&doors, typed).iter().map(|door| door.name.as_str()).collect()
    };
    for (typed, wanted) in [
        ("health", "health"),
        ("Hospital", "health"),
        ("a hospital", "health"),
        ("trains", "transport"),
        ("water company", "energy"),
        ("satellite", "defence"),
        ("notary", "law"),
        ("bank", "shops"),
        ("farmer", "farms"),
        ("telecom", "servers"),
        ("studio", "media"),
        ("bitcoin", "bitcoin"),
        ("developer", "any"),
    ] {
        assert_eq!(names(typed), [wanted], "{typed}");
    }
}

#[test]
fn breaking_a_trade_that_is_not_there_shows_those_that_are() {
    let error = answer_to(&["trade", "zorglub"]).unwrap_err().to_string();
    assert!(
        error.starts_with("no trade is named zorglub. Those that there are:\n\nhealth "),
        "{error}"
    );
}

#[test]
fn passing_the_script_of_a_page_has_its_commands_in_their_order() {
    let book = Book::open();
    let script = script_of(&book, book.recipe("send-file").unwrap()).unwrap();
    let commands: Vec<&str> = script.acts.iter().map(|act| act.command.as_str()).collect();
    assert_eq!(
        commands[..3],
        ["mkdir -p friends", "send-file new-keys ana", "send-file new-keys ben"]
    );
    let waits: Vec<&Act> = script.acts.iter().filter(|act| act.stays.is_some()).collect();
    assert_eq!(waits.len(), 1);
    assert!(waits[0].command.starts_with("send-file receive "));
}

/// A server that nobody said would stay keeps the play waiting for two minutes; a hole that nobody fills is typed as it is.
#[test]
fn derived_every_example_of_the_book_has_a_script_without_a_hole() {
    let book = Book::open();
    let mut faults = vec![];
    for recipe in &book.recipes {
        let script = match script_of(&book, recipe) {
            Ok(script) => script,
            Err(fault) => {
                faults.push(format!("{}: {fault}", recipe.name));
                continue;
            }
        };
        if !script.asks.is_empty() {
            continue;
        }
        if script.acts.is_empty() {
            faults.push(format!("{}: nothing to play", recipe.name));
        }
        for act in &script.acts {
            let filled = script
                .holes
                .iter()
                .fold(act.command.clone(), |text, hole| text.replace(&hole.mark, ""));
            let out_of_quotes = filled.split('"').step_by(2).collect::<String>();
            let starts_a_hole =
                |rest: &str| rest.starts_with(char::is_alphabetic) && rest.contains('>');
            if out_of_quotes.split('<').skip(1).any(starts_a_hole) {
                faults.push(format!("{}: nobody fills `{}`", recipe.name, act.command));
            }
            // It stays in the folder of the play, and on this computer.
            let goes_out = ["sudo ", "~/", "https://", ":8332/", "crontab", "ssh "];
            if goes_out.iter().any(|words| filled.contains(words)) {
                faults.push(format!("{}: `{}` goes out of the play", recipe.name, act.command));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Two terminals in a page: the program says which command stays in the first one, or plays both sides itself.
#[test]
fn derived_a_page_with_two_terminals_has_a_command_that_stays() {
    let book = Book::open();
    let directions = book.text("trades/plays.txt");
    let mut faults = vec![];
    for recipe in &book.recipes {
        let Some((_, tried)) = recipe.section.split_once("\n### Try it") else { continue };
        let tried = tried.split("\n### ").next().unwrap();
        let another = ["another", "second", "other", "two", "three", "four", "one"];
        let has_another_terminal = another.iter().any(|word| {
            tried.contains(&format!("{word} terminal"))
                || tried.contains(&format!("{word}\nterminal"))
        });
        if has_another_terminal && !directions.contains(&format!("\n[{}]\n", recipe.name)) {
            faults.push(recipe.name.clone());
        }
    }
    assert!(faults.is_empty(), "plays.txt says nothing of {}", faults.join(", "));
}

#[test]
fn derived_what_there_is_to_see_is_said_for_each_example_of_a_door() {
    let doors = doors_of(&Book::open());
    for example in doors.iter().flat_map(|door| &door.examples) {
        assert!(what_is_seen(&doors, &example.name).is_some(), "{}", example.name);
    }
}

#[test]
fn passing_a_loop_and_a_text_between_quotes_are_one_command() {
    let page = "\n### Try it\n\n```sh\nfor film in 1 2; do\n    echo $film\ndone\necho 'one\ntwo'\necho \"it's\"\n```\n\n### Good to know\n\n```sh\nno\n```\n";
    let expected =
        ["for film in 1 2; do\n    echo $film\ndone", "echo 'one\ntwo'", "echo \"it's\""];
    assert_eq!(commands_to_try(page), expected);
}

#[test]
fn neutral_the_quotes_go_and_what_they_hold_stays() {
    let words = read(r#"pack "my own logs" 'it is "so"' --now"#).words;
    assert_eq!(words, ["pack", "my own logs", "it is \"so\"", "--now"]);
    let names: Vec<&str> = names_in(r#"a && b "http://here$(c d)" | e"#).collect();
    assert_eq!(names, ["a", "b", "http://here", "c", "d", "e"]);
}

/// A header that names `zstd` calls no `zstd`: somebody who does not have it plays `serve-pages` all the same.
#[test]
fn breaking_a_word_of_a_command_is_no_program_that_it_starts() {
    let programs = |command: &str| programs_in(command).join(" ");
    assert_eq!(programs(r#"curl -so x -H "Accept-Encoding: zstd" http://here"#), "curl");
    assert_eq!(programs("head -c 9 /dev/zero > a && zstd -dc a | sort; ls"), "head zstd sort ls");
    assert_eq!(programs(r#"curl -w '$(no)' "http://here$(serve link "a b")/x" y"#), "curl serve");
    assert_eq!(programs("for one in 1 2; do\n    dd if=$one\ndone"), "for dd done");
    assert_eq!(programs("(date; sleep 1) | log all"), "date sleep log");
}

/// The answer of a command that ends whole is awaited, however late it is read.
#[test]
fn derived_only_a_program_left_at_work_speaks_after_its_command() {
    for at_work in ["sleep 5 &", "a & b", "for film in 1 2; do\n    encode \"$film\" &\ndone"] {
        assert!(leaves_something_at_work(at_work), "{at_work}");
    }
    for over in ["a && b", "a 2>&1 | b", "a >&2", "a &> log", "curl 'http://here?a=1&b=2'"] {
        assert!(!leaves_something_at_work(over), "{over}");
    }
}

/// It speaks again once the next command has run: the two would wait for each other.
#[test]
fn neutral_nobody_waits_for_what_is_left_at_work() {
    let waits = "(until [ -e asked ]; do sleep 1; done; echo later) &";
    let started = Instant::now();
    let (seen, ended) = played("at-work", &script(&[waits, "echo next; touch asked"]));
    assert_eq!(ended, Ok(()));
    assert!(seen.contains("\nnext\n") && seen.contains("\nlater\n"), "{seen}");
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
}

#[test]
fn passing_a_play_shows_each_command_then_what_it_says() {
    let (seen, ended) = played("shows", &script(&["echo one > notes.txt", "cat notes.txt"]));
    assert_eq!(ended, Ok(()));
    assert_eq!(seen, "\n$ echo one > notes.txt\n\n$ cat notes.txt\none\n");
}

/// What a program remembers of its keys, it writes in the folder of the account, that each system names in its own way. Here it goes away with the play. The
/// shell of Git keeps the case of the last one, `ProgramData`.
#[test]
fn neutral_a_play_writes_nothing_in_the_folder_of_the_account() {
    let asked = r#"for each in "$XDG_STATE_HOME" "$LOCALAPPDATA" "${PROGRAMDATA:-$ProgramData}"; do echo "in: ${each##*-the-}"; done"#;
    let (seen, ended) = played("account", &script(&[asked]));
    assert_eq!(ended, Ok(()));
    assert!(seen.ends_with("\nin: account\nin: account\nin: account\n"), "{seen}");
}

/// This is often what there is to see: a door that stays closed.
#[test]
fn neutral_a_command_that_is_refused_does_not_stop_the_play() {
    let (seen, ended) = played("refused", &script(&["echo no >&2; exit 3", "echo after"]));
    assert_eq!(ended, Ok(()));
    assert_eq!(
        seen,
        "\n$ echo no >&2; exit 3\nno\n(it ends with 3, that a script sees)\n\n$ echo after\nafter\n"
    );
}

#[test]
fn passing_a_program_that_stays_speaks_beside_the_others() {
    let mut both = script(&["sh -c 'echo ready; read line; echo never'", "echo asked"]);
    both.acts[0].stays = Some(Stays { until: "ready".to_owned() });
    both.acts[0].typed = vec!["a word".to_owned()];
    let (seen, ended) = played("stays", &both);
    assert_eq!(ended, Ok(()));
    let place = |text: &str| seen.find(text).unwrap_or_else(|| panic!("{text}: {seen}"));
    assert!(place("[1] ready") < place("$ echo asked"));
    assert!(place("(and somebody types: a word)") < place("[1] ready"));
}

#[test]
fn breaking_a_program_that_ends_before_it_is_ready_is_told() {
    let mut early = script(&["sh -c 'echo the port is taken; exit 1'", "echo asked"]);
    early.acts[0].stays = Some(Stays { until: "ready".to_owned() });
    let (seen, ended) = played("early", &early);
    assert_eq!(
        ended.unwrap_err(),
        "`sh -c 'echo the port is taken; exit 1'` ended before it was ready: it says why above"
    );
    assert!(seen.contains("[1] the port is taken\n") && !seen.contains("asked"), "{seen}");
}

/// The same when nobody said which words to wait for: the play went on, spoke to the program of somebody else, and ended well.
#[test]
fn breaking_a_program_that_ends_at_once_is_told_even_when_it_has_no_word() {
    let mut early = script(&["sh -c 'echo the port is taken; exit 1'", "echo asked"]);
    early.acts[0].stays = Some(Stays { until: String::new() });
    let (seen, ended) = played("early-silent", &early);
    assert!(ended.unwrap_err().ends_with("ended before it was ready: it says why above"));
    assert!(seen.contains("[1] the port is taken\n") && !seen.contains("asked"), "{seen}");
}

#[test]
fn passing_a_hole_is_filled_with_the_answer_of_another_command() {
    let mut keys = script(&["printf 'made\\ntoken-7 for ana\\n'", "echo check <token>"]);
    keys.holes = vec![Hole { mark: "<token>".to_owned(), filled_by: "printf".to_owned() }];
    let (seen, _) = played("holes", &keys);
    assert!(seen.ends_with("\n$ echo check token-7\ncheck token-7\n"), "{seen}");
}

#[test]
fn neutral_a_long_answer_is_cut_in_its_middle_and_a_short_one_is_not() {
    let count = |last: usize| {
        let command = format!("i=1; while [ $i -le {last} ]; do echo line $i; i=$((i+1)); done");
        played(&format!("long-{last}"), &script(&[&command])).0
    };
    let (short, long) = (count(30), count(100));
    assert!(short.contains("\nline 13\n") && short.ends_with("\nline 30\n"), "{short}");
    assert!(long.contains("\nline 12\n… 86 lines more …\nline 99\nline 100\n"), "{long}");
}

/// Nothing of it stays: neither the program that waits, nor what the programs keep for the account.
#[test]
fn inverse_a_program_that_stays_is_stopped_with_the_play() {
    let mut server =
        script(&["sh -c 'echo $$ > number; echo ready; exec sleep 100'", "cat number"]);
    server.acts[0].stays = Some(Stays { until: "ready".to_owned() });
    let (seen, ended) = played("stopped", &server);
    assert_eq!(ended, Ok(()));
    let number = seen.lines().last().unwrap().trim();
    if cfg!(unix) {
        let still_there = std::process::Command::new("ps").args(["-p", number]).output().unwrap();
        assert!(!still_there.status.success(), "{number} is still there");
    }
}

#[test]
fn inverse_the_stage_of_a_play_that_was_cut_is_empty_for_the_next_one() {
    let folder = TestFolder::new("stage");
    let workshop = Workshop::open_in(&folder.0).unwrap();
    fs::write(workshop.empty_stage().unwrap().join("left.txt"), "by a play that was cut").unwrap();
    let stage = workshop.empty_stage().unwrap();
    assert_eq!(fs::read_dir(stage).unwrap().count(), 0);
}

/// On Ubuntu, a new folder is open to the group: a program that waits for calls there, or in a folder below, refused to start. One that an earlier
/// version of the command made is closed too.
#[cfg(unix)]
#[test]
fn breaking_the_other_accounts_have_no_place_on_the_stage() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("private-stage");
    let mode_of = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let (made_before, above) = (folder.0.join("made-before"), folder.0.join("cache"));
    fs::create_dir(&made_before).unwrap();
    fs::set_permissions(&made_before, fs::Permissions::from_mode(0o775)).unwrap();
    for place in [&made_before, &above.join("new")] {
        let stage = Workshop::open_in(place).unwrap().empty_stage().unwrap();
        assert_eq!([mode_of(place), mode_of(&stage)], [0o700; 2], "{}", place.display());
    }
    assert_eq!(mode_of(&above), 0o700);
}

#[test]
fn neutral_another_version_of_the_book_builds_everything_again_and_keeps_the_crates() {
    let folder = TestFolder::new("version");
    drop(Workshop::open_in(&folder.0).unwrap());
    for made in ["programs/old-one", "book/zstd", "target/release"] {
        fs::create_dir_all(folder.0.join(made)).unwrap();
    }
    drop(Workshop::open_in(&folder.0).unwrap());
    assert!(folder.0.join("programs/old-one").exists());
    fs::write(folder.0.join("version"), "another one").unwrap();
    drop(Workshop::open_in(&folder.0).unwrap());
    let is_there = |made: &str| folder.0.join(made).exists();
    assert_eq!(
        [is_there("programs"), is_there("book"), is_there("target/release")],
        [false, false, true]
    );
}

/// `night-sync` reads a folder of its page, and names none of the files that are in it.
#[test]
fn passing_a_folder_that_a_command_reads_is_there_with_what_it_holds() {
    let book = Book::open();
    let files_of = |name: &str| -> Vec<&str> {
        let script = script_of(&book, book.recipe(name).unwrap()).unwrap();
        files_to_set(&book, &script).into_iter().map(|(name, _)| name).collect()
    };
    let of_the_buses = files_of("night-sync");
    for file in ["day.csv", "catalogue/catalogue.csv", "catalogue/packs/fares.txt"] {
        let file = format!("trades/night-sync/sample/{file}");
        assert!(of_the_buses.contains(&file.as_str()), "{file}: {of_the_buses:?}");
    }
    assert!(of_the_buses.contains(&"sample/access.log"));
    assert!(files_of("heart-patch").iter().all(|name| name.starts_with("sample/")));
}

/// `cookbook test` compiles a page far from the book: each file that a program or its tests name has to come with the command.
#[test]
fn derived_the_tests_of_each_program_come_with_all_that_they_name() {
    let book = Book::open();
    let mut lacking = vec![];
    for recipe in &book.recipes {
        let tests = recipe.main.replace("main.rs", "tests.rs");
        let mut waiting = vec![recipe.main.clone(), tests];
        let mut seen: Vec<String> = vec![];
        while let Some(file) = waiting.pop() {
            if seen.contains(&file) {
                continue;
            }
            if !book.has(&file) {
                lacking.push(format!("{}: {file}", recipe.name));
                continue;
            }
            if file.ends_with(".rs") {
                waiting.extend(files_named_in(&book.text(&file), &file));
            }
            seen.push(file);
        }
    }
    assert!(lacking.is_empty(), "{}", lacking.join("\n"));
}

/// The files of `#[path = "…"]` and of `include_str!("…")`, from the root of the book.
fn files_named_in(text: &str, file: &str) -> Vec<String> {
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let code = without_comments(text);
    let paths = code.split("#[path = \"").skip(1).filter_map(|rest| rest.split('"').next());
    let paths = paths.map(str::to_owned).chain(included_in(&code));
    paths.map(|path| joined(folder, &path)).collect()
}

/// The command itself is no page: cargo would look for its folder in what it wrote, and refuse the whole book.
#[test]
fn derived_the_book_that_is_tested_has_its_pages_and_not_the_command() {
    let manifest = pages_of(&Book::open());
    let members = manifest.split_once("members = [").unwrap().1.split_once(']').unwrap().0;
    assert!(members.contains("\"trades\"") && members.contains("\"zstd\""), "{members}");
    assert!(!members.contains("command"), "{members}");
    assert!(manifest.contains("\n[workspace.dependencies]\n"));
}

#[test]
fn breaking_the_tests_of_a_program_that_is_not_there_are_not_played() {
    let error = answer_to(&["test", "gift-card"]).unwrap_err().to_string();
    assert!(error.starts_with("no program is named gift-card. Near it:\n\ngift-cards "), "{error}");
}

/// Without a node nothing starts, and what can be done all the same is said.
#[test]
fn breaking_an_example_that_needs_a_node_says_so_before_anything_is_built() {
    let error = answer_to(&["play", "watch-node"]).unwrap_err().to_string();
    let advice = "`cookbook show watch-node` says how to try it, and `cookbook test watch-node` plays its tests without";
    assert_eq!(error, format!("watch-node needs a Bitcoin node: {advice}"));
}

#[test]
fn breaking_several_programs_at_once_are_told_one_by_one() {
    let error = |words: &[&str]| answer_to(words).unwrap_err().to_string();
    let advice = "one at a time: `cookbook add send-file`, then `cookbook add gift-cards`";
    assert_eq!(error(&["add", "send-file", "gift-cards"]), advice);
    assert!(
        error(&["play", "send-file", "gift-cards"])
            .starts_with("one at a time: `cookbook play send-file`")
    );
}

#[test]
fn breaking_what_the_book_does_without_is_said_so() {
    let error = answer_to(&["find", "modbus"]).unwrap_err().to_string();
    assert_eq!(
        error,
        "nothing for \"modbus\": the book does not have it, and other crates do it well"
    );
}

#[test]
fn inverse_a_word_of_a_trade_leads_to_it_from_find() {
    let found = answer_to(&["find", "scada"]).unwrap();
    assert_eq!(found, "Energy, water and factories: `cookbook trade energy` shows its examples.");
}

#[test]
fn derived_the_place_of_a_heading_is_the_one_of_its_link() {
    assert_eq!(
        place_of("Will it hold against a quantum computer?"),
        "will-it-hold-against-a-quantum-computer"
    );
}
