//! What all the programs of this folder do with the files that they are given.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// An empty folder, removed at the end.
struct Desk(PathBuf);

impl Desk {
    fn new(name: &str) -> Self {
        let name = format!("small-devices-{}-{name}", std::process::id());
        let desk = Self(std::env::temp_dir().join(name));
        fs::create_dir_all(&desk.0).unwrap();
        desk
    }

    fn run(&self, line: &str) -> Output {
        let (program, words) = line.split_once(' ').unwrap();
        let program = match program {
            "device-keys" => env!("CARGO_BIN_EXE_device-keys"),
            "drone-telemetry" => env!("CARGO_BIN_EXE_drone-telemetry"),
            "field-station" => env!("CARGO_BIN_EXE_field-station"),
            "firmware-update" => env!("CARGO_BIN_EXE_firmware-update"),
            "flight-recorder" => env!("CARGO_BIN_EXE_flight-recorder"),
            "glucose-meter" => env!("CARGO_BIN_EXE_glucose-meter"),
            "gps-collar" => env!("CARGO_BIN_EXE_gps-collar"),
            _ => panic!("no program {program}"),
        };
        Command::new(program).args(words.split(' ')).current_dir(&self.0).output().unwrap()
    }

    /// Whether the key was there once the program had been killed, that long after its start.
    fn new_key_killed_after(&self, device: &str, time: Duration) -> bool {
        let mut command = Command::new(env!("CARGO_BIN_EXE_device-keys"));
        command.args(["new", "keys", device]).current_dir(&self.0);
        let mut program = command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        thread::sleep(time);
        let _ = program.kill().and_then(|()| program.wait()); // it may have ended by itself
        self.0.join("keys").join(format!("{device}.key")).exists()
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The commands that write a file, and which one.
const WRITERS: [(&str, &str); 9] = [
    ("flight-recorder fly a.key FILE", "a.key"),
    ("flight-recorder read machine.key crash.bin FILE", ""),
    ("flight-recorder erase crash.bin 3 FILE", ""),
    ("gps-collar FILE", ""),
    ("glucose-meter wear b.key 9 FILE", "b.key"),
    ("field-station c.key FILE", "c.key"),
    ("firmware-update running FILE", ""),
    ("firmware-update fill lines 40000 2 FILE", ""),
    ("drone-telemetry learn lines 1 FILE", ""),
];

/// A desk with a flight, and a file of lines.
fn with_a_flight(name: &str) -> Desk {
    let desk = Desk::new(name);
    assert!(desk.run("flight-recorder fly machine.key crash.bin").status.success());
    let lines: Vec<String> =
        (0..1_000).map(|number| format!("{{\"altitude\":{number}}}")).collect();
    fs::write(desk.0.join("lines"), lines.join("\n")).unwrap();
    desk
}

/// `flight-recorder read machine.key crash.bin crash.bin` wrote the log over the only copy of the chip.
#[test]
fn breaking_no_program_writes_over_a_file_that_is_there() {
    let desk = with_a_flight("there");
    let before = desk.names();
    for name in ["crash.bin", "lines"] {
        let content = desk.read(name);
        for (line, _) in WRITERS {
            let answer = desk.run(&line.replace("FILE", name));
            let told = String::from_utf8(answer.stderr).unwrap();
            assert!(told.starts_with(&format!("{name}: there is ")), "{line}: {told}");
            assert_eq!(answer.status.code(), Some(1), "{line}");
            assert!(desk.read(name) == content, "{line}");
        }
    }
    // Nor is a key left alone, that would be refused at the next try.
    assert_eq!(desk.names(), before);
}

#[test]
fn passing_a_file_that_is_not_there_is_written() {
    let desk = with_a_flight("new");
    for (line, key) in WRITERS {
        let answer = desk.run(&line.replace("FILE", "new"));
        assert!(answer.status.success(), "{line}: {}", String::from_utf8_lossy(&answer.stderr));
        assert!(!desk.read("new").is_empty(), "{line}");
        assert!(key.is_empty() || desk.read(key).len() == 32 + 4, "{line}");
        fs::remove_file(desk.0.join("new")).unwrap();
    }
}

/// The power goes, or somebody closes the terminal: there was an empty key under the name of the device, 28 times out of 400, and the next `new` said "there is
/// a key already".
#[test]
fn breaking_a_program_that_is_killed_leaves_a_whole_key_or_none() {
    const TURNS: u32 = 400;
    let desk = Desk::new("killed");
    let mut whole_run = Duration::ZERO;
    for device in ["a", "b", "c"] {
        let started = Instant::now(); // the first run of a program takes longer
        assert!(desk.run(&format!("device-keys new keys {device}")).status.success());
        whole_run = started.elapsed();
    }
    for turn in 0..TURNS {
        let device = format!("d{turn}");
        // Up to a little after its end.
        let time = whole_run * 3 / 2 * turn / TURNS;
        if desk.new_key_killed_after(&device, time) {
            assert_eq!(desk.read(&format!("keys/{device}.key")).len(), 32 + 4, "after {time:?}");
        } else {
            let answer = desk.run(&format!("device-keys new keys {device}"));
            assert!(answer.status.success(), "{}", String::from_utf8_lossy(&answer.stderr));
        }
    }
}

/// "1 days: 1 days".
#[test]
fn derived_one_day_is_told_as_one() {
    let desk = Desk::new("one");
    let told = |line: &str| String::from_utf8(desk.run(line).stdout).unwrap();
    let worn = "1 day: 576 bytes of measures, in a memory of 32768\nthe screen shows the last 1\n";
    assert_eq!(told("glucose-meter wear reader.key 1 reader.bin"), worn);
    let read = told("glucose-meter read reader.key reader.bin");
    assert!(read.starts_with("days 1 to 1: 1 day\n1 day from day 1: average "), "{read}");
}

/// Without Renode, the programs of the chip were compiled first, for a minute and a half. Here no compiler is found either: the emulator is asked for first.
#[test]
fn breaking_an_emulator_that_is_missing_is_told_before_anything_is_compiled() {
    let played = |word: &str, variable: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_emulated-boards"));
        command.arg(word).env("PATH", "").env(variable, "no-such-emulator");
        let played = command.output().unwrap();
        assert_eq!(played.status.code(), Some(1));
        String::from_utf8(played.stderr).unwrap()
    };
    for (word, variable, advice) in [
        ("nrf52840", "RENODE", "Install Renode, from renode.io\n"),
        (
            "esp32c3/drone",
            "QEMU_RISCV32",
            "Install QEMU for Espressif, from github.com/espressif/qemu/releases\n",
        ),
        ("rp2040", "NODE", "Install Node, from nodejs.org\n"),
    ] {
        let said = played(word, variable);
        assert!(said.starts_with("no-such-emulator: ") && said.ends_with(advice), "{said}");
    }
}
