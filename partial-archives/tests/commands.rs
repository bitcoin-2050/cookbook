//! What this page tells you to type, played with the programs themselves: their words, their order, and the code that they end with.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PAGE: &str = include_str!("../README.md");

/// A folder of its own for each test, removed at the end.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let name = format!("partial-archives-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("bin")).unwrap();
        fs::create_dir_all(folder.join("temporary")).unwrap();
        Self(folder)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Takes the place of a program that is not here: `ssh`, `pytest`.
    fn stand_in(&self, name: &str, script: &str) {
        self.write(&format!("bin/{name}"), &format!("#!/bin/sh\n{script}\n"));
        let path = self.0.join("bin").join(name);
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// A command as somebody types it in this folder.
    fn play(&self, shell: &[&str], folder: &str, commands: &str) -> Output {
        let programs = Path::new(env!("CARGO_BIN_EXE_keep-logs")).parent().unwrap();
        let system = std::env::var("PATH").unwrap();
        let path = format!("{}:{}:{system}", self.0.join("bin").display(), programs.display());
        let mut shell_program = Command::new(shell[0]);
        shell_program.args(&shell[1..]).arg(commands).current_dir(self.0.join(folder));
        shell_program.env("PATH", path).env("PLACE", &self.0).output().unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn words(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Four weeks, one after the other.
const LOGS: [&str; 4] = ["2026-03-02.log", "2026-03-09.log", "2026-03-16.log", "2026-03-23.log"];
const SERVERS: [(&str, &str); 4] =
    [("web-1", "4:0,1"), ("web-2", "4:1,2"), ("web-3", "4:2,3"), ("web-4", "4:3,0")];

/// Four folders in the place of four servers, all with the same logs, and an `ssh` that goes from one to another.
fn four_servers(name: &str) -> Place {
    let place = Place::new(name);
    for (server, _) in SERVERS {
        for log in LOGS {
            place.write(&format!("{server}/shop/{log}"), &format!("the log {log}\n"));
        }
    }
    place.stand_in("ssh", "cd \"$PLACE/$1\" || exit 255; shift; exec \"$@\"");
    // Each system has its own idea of where a temporary folder goes: here the test knows.
    place.stand_in("mktemp", "mkdir \"$PLACE/temporary/$$\" && echo \"$PLACE/temporary/$$\"");
    place
}

/// The script of the page, on the first server or, with the names and the shares changed, on another one.
fn night_of(place: &Place, server: usize) -> Output {
    let (own_name, own_share) = SERVERS[server];
    let mut script = include_str!("../keep-logs/keep-my-logs.sh")
        .replace("/usr/local/bin/keep-logs", env!("CARGO_BIN_EXE_keep-logs"))
        .replace("/var/log/shop", "shop")
        .replace(&format!("ask {own_name} {own_share}\n"), "ask web-1 4:0,1\n")
        .replace("\"$logs\" 4:0,1", &format!("\"$logs\" {own_share}"));
    if server > 0 {
        script = script.replace(&format!("$lists/{own_name}"), "$lists/web-1");
    }
    place.play(&["sh", "-c"], own_name, &script)
}

fn holders(place: &Place, log: &str) -> Vec<&'static str> {
    let has_it = |server: &&str| place.0.join(server).join("shop").join(log).exists();
    SERVERS.iter().map(|(server, _)| *server).filter(has_it).collect()
}

#[test]
fn passing_after_a_night_each_log_is_on_two_servers() {
    let place = four_servers("night");
    for server in 0..4 {
        let night = night_of(&place, server);
        assert!(night.status.success(), "{}", words(&night.stderr));
    }
    for log in LOGS {
        assert_eq!(holders(&place, log).len(), 2, "{log}");
    }
    // The next night, nothing is left to do. And no list stays behind.
    let again = night_of(&place, 0);
    assert!(again.status.success() && again.stdout.is_empty(), "{}", words(&again.stderr));
    assert_eq!(fs::read_dir(place.0.join("temporary")).unwrap().count(), 0);
}

/// All four were full, and three of them were left with empty logs: the only good copy is on the first server.
#[test]
fn breaking_the_last_good_copy_is_not_deleted() {
    let place = four_servers("empty");
    for (server, _) in &SERVERS[1..] {
        for log in LOGS {
            place.write(&format!("{server}/shop/{log}"), "");
        }
    }
    let night = night_of(&place, 0);
    assert_eq!(night.status.code(), Some(1));
    for log in LOGS {
        assert_eq!(holders(&place, log).len(), 4, "{log}");
    }
    let said = words(&night.stderr);
    assert!(said.contains("not deleted, kept by 0 of the others"), "{said}");
    assert!(said.contains("another content, 0 bytes there and 23 here"), "{said}");
    assert!(
        said.ends_with("keep-logs: logs that two others should keep, and do not: 2\n"),
        "{said}"
    );
}

#[test]
fn breaking_a_server_that_does_not_answer_stops_the_night() {
    let place = four_servers("silent");
    place.stand_in("ssh", "test \"$1\" != web-3 || exit 255; cd \"$PLACE/$1\"; shift; exec \"$@\"");
    let night = night_of(&place, 0);
    assert_eq!(night.status.code(), Some(255));
    assert!(LOGS.iter().all(|log| holders(&place, log).len() == 4));
    assert_eq!(fs::read_dir(place.0.join("temporary")).unwrap().count(), 0);
}

/// The last commands of the page for GitHub, on this machine out of so many.
fn commands_of_github(machine: usize, machines: usize) -> String {
    let block = PAGE.split("- run: |\n").nth(1).unwrap().split("```").next().unwrap();
    let lines: Vec<&str> = block.lines().map(str::trim).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    let commands = lines.join("\n").replace("${{ strategy.job-total }}", &machines.to_string());
    commands.replace("${{ strategy.job-index }}", &machine.to_string())
}

/// A folder of tests, and a `pytest` that writes what it is asked to play.
fn a_project(name: &str, tests: usize) -> Place {
    let place = Place::new(name);
    for number in 0..tests {
        place.write(&format!("tests/test_{number}.py"), "");
    }
    place.stand_in("pytest", "printf '%s\\n' \"$@\" >> \"$PLACE/played\"");
    place
}

/// As GitHub plays them: `bash -e`, and nothing that looks at the middle of a pipe.
const SHELL_OF_GITHUB: [&str; 3] = ["bash", "-e", "-c"];

#[test]
fn passing_each_test_is_played_once_whatever_the_number_of_machines() {
    for (tests, machines) in [(10, 4), (10, 5), (3, 4)] {
        let place = a_project(&format!("matrix-{tests}-{machines}"), tests);
        for machine in 0..machines {
            let played = place.play(&SHELL_OF_GITHUB, ".", &commands_of_github(machine, machines));
            assert!(played.status.success(), "{}", words(&played.stderr));
        }
        let played = fs::read_to_string(place.0.join("played")).unwrap();
        let mut played: Vec<&str> = played.lines().collect();
        played.sort_unstable();
        let all: Vec<String> = (0..tests).map(|number| format!("tests/test_{number}.py")).collect();
        assert_eq!(played, all);
    }
}

/// No green for a machine that played nothing because something was missing.
#[test]
fn breaking_whatever_goes_wrong_before_the_tests_is_red() {
    let place = a_project("red", 10);
    let played = |commands: &str| place.play(&SHELL_OF_GITHUB, ".", commands);
    let commands = commands_of_github(0, 4);
    let missing = played(&commands.replace("my-part ", "my-partt "));
    assert_eq!(missing.status.code(), Some(127));
    let no_such_part = played(&commands.replace("4:0", "4:4"));
    assert_eq!(no_such_part.status.code(), Some(1));
    let no_test = played(&commands.replace("test_*", "nothing_*"));
    assert!(!no_test.status.success());
    assert!(!place.0.join("played").exists());
    place.stand_in("pytest", "exit 1");
    assert!(!played(&commands).status.success());
}

/// A list may come from anywhere: names that are no text, and the ends of line of Windows.
#[test]
fn neutral_the_bytes_of_a_name_come_out_as_they_went_in() {
    let place = Place::new("bytes");
    let list = b"caf\xe9.mov\r\nmer.mov\r\n\xff\xfe\nend";
    fs::write(place.0.join("list"), list).unwrap();
    let all = place.play(&["sh", "-c"], ".", "my-part 1:0 < list && my-part 1:0 by-name < list");
    assert_eq!(all.stdout, b"caf\xe9.mov\nmer.mov\n\xff\xfe\nend\n".repeat(2));
}

/// The first of a group is alone in the list: there is nobody to name.
#[test]
fn neutral_a_volunteer_who_is_alone_is_told_so() {
    let place = Place::new("alone");
    place.write("volunteers.txt", "ana 2:0\n");
    let commands =
        "rescue-parts join mine ana 2:0 > joined && rescue-parts look mine volunteers.txt";
    let told = place.play(&["sh", "-c"], ".", commands);
    let words_of_the_program = words(&told.stdout);
    assert_eq!(
        words_of_the_program.lines().collect::<Vec<_>>(),
        [
            "you keep part 0 of 2",
            "nobody has part 1 any more: look for an old disk",
            "part 0: kept by 1. Nobody else is in the list: find somebody",
            "nothing to change for you",
        ]
    );
}

/// `--copies` without its number, or before the folders, is no folder: nothing is made of it.
#[test]
fn breaking_an_option_is_never_taken_for_a_new_folder() {
    let place = Place::new("option");
    place.write("film", "a film");
    for words in ["a b --copies", "--copies 2 a b", "a b --copies three", "a b --copies 3"] {
        let told =
            place.play(&["sh", "-c"], ".", &format!("spread-file cut film film.key {words}"));
        assert_eq!(told.status.code(), Some(1), "{words}");
        assert!(!place.0.join("a").exists() && !place.0.join("--copies").exists(), "{words}");
        assert!(!place.0.join("film.key").exists(), "{words}");
    }
}

/// From the first command to the last one: five places, three copies, two fires.
#[test]
fn passing_a_file_comes_back_when_two_places_out_of_five_are_lost() {
    let place = Place::new("two-fires");
    place.write("film", &"a film ".repeat(100_000));
    let commands = "spread-file cut film film.key a b c d e --copies 3 && rm -r b c \
                    && ! spread-file check film.key a b c d e \
                    && spread-file replace f film.key a d e && spread-file replace g film.key a d e f \
                    && spread-file check film.key a d e f g && spread-file look a && rm -r a d \
                    && spread-file restore again film.key e f g && cmp film again";
    let told = place.play(&["sh", "-c"], ".", commands);
    assert!(told.status.success(), "{}{}", words(&told.stdout), words(&told.stderr));
    let said = words(&told.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[0], "film: 11 pieces, sealed, each in 3 folders");
    assert!(lines.contains(&"with film.key, 11 pieces: in 3 folders 11"), "{said}");
    assert!(lines.contains(&"a: 7 pieces, as they were written"), "{said}");
}

/// `cron` looks while they type: what one program wrote is never lost under what the other one had read before.
#[test]
fn breaking_two_programs_never_have_the_file_of_a_volunteer_at_once() {
    let place = Place::new("volunteer-held");
    place.write("volunteers.txt", "ana 12:4\nleo 12:4\nzoe 12:4\n");
    let play = |commands: &str| place.play(&["sh", "-c"], ".", commands);
    assert!(play("rescue-parts join mine ana 12:4").status.success());
    let before = fs::read(place.0.join("mine")).unwrap();
    let at_work = fs::File::open(place.0.join("mine.lock")).unwrap();
    at_work.lock().unwrap();
    for words_of_theirs in ["join mine ana 12", "look mine volunteers.txt", "have mine 7"] {
        let told = play(&format!("rescue-parts {words_of_theirs}"));
        assert_eq!(told.status.code(), Some(1));
        assert_eq!(words(&told.stderr), "rescue-parts: mine: another program holds it\n");
    }
    assert_eq!(fs::read(place.0.join("mine")).unwrap(), before);
    at_work.unlock().unwrap();
    assert!(play("rescue-parts look mine volunteers.txt").status.success());
}
