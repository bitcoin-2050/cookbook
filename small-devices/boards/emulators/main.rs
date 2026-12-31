//! Runs the devices of this folder on the processors of real chips, played by emulators, with their other half on your computer.
//!
//! `emulated-boards`: all of them
//! `emulated-boards <word>...`: those whose name holds one of these words, `esp32c3` or `field-station` for example
//!
//! The emulators are found by their names, or where `RENODE`, `QEMU_RISCV32`, `ESPFLASH`, `NODE` and `NPM` say.

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

mod bench;
mod renode;

use bench::{Bench, Outcome, Running, ends_well, free_port, is_there, start, tool};
use renode::{Renode, Taken};

type Attempt = fn(&Bench, &str) -> Outcome<Tried>;

/// The chip, the program, and how to try it.
const TRIES: [(&str, &str, Attempt); 18] = [
    ("nrf52840", "drone-telemetry", on_an_nrf52840),
    ("nrf52840", "field-station", on_an_nrf52840),
    ("nrf52840", "heart-patch", on_an_nrf52840),
    ("nrf52840", "flight-recorder", on_an_nrf52840),
    ("nrf52840", "firmware-update", on_an_nrf52840),
    ("nrf52840", "ship-report", on_an_nrf52840),
    ("nrf52840", "gps-collar", on_an_nrf52840),
    ("nrf52840", "glucose-meter", on_an_nrf52840),
    ("nrf52840", "smart-meter", on_an_nrf52840),
    ("nrf52840", "rescue-messages", on_an_nrf52840),
    ("nrf52840", "drone-telemetry-by-radio", on_the_air),
    ("nrf52840", "rescue-messages-by-radio", on_the_air),
    ("nrf52840", "field-station-without-power", cuts_of_power),
    ("esp32c3", "field-station", on_an_esp32c3),
    ("esp32c3", "drone-telemetry", on_an_esp32c3),
    ("esp32c3", "firmware-update", true_update),
    ("rp2040", "field-station", on_an_rp2040),
    ("rp2040", "drone-telemetry", on_an_rp2040),
];
/// What each chip takes: the variable that says where it is, its usual name, and where to find it.
const TOOLS: [(&str, &str, &str, &str); 5] = [
    ("nrf52840", "RENODE", "renode", "Install Renode, from renode.io"),
    (
        "esp32c3",
        "QEMU_RISCV32",
        "qemu-system-riscv32",
        "Install QEMU for Espressif, from github.com/espressif/qemu/releases",
    ),
    ("esp32c3", "ESPFLASH", "espflash", "Install it with cargo install espflash --locked"),
    ("rp2040", "NODE", "node", "Install Node, from nodejs.org"),
    ("rp2040", "NPM", "npm", "Install Node, from nodejs.org"),
];
const CORTEX_M4: &str = "thumbv7em-none-eabihf";
const CORTEX_M0: &str = "thumbv6m-none-eabi";
const RISC_V: &str = "riscv32imc-unknown-none-elf";
/// How many times the power is cut, and the seed of the moments.
const CUTS: u32 = 200;
const SEED: u32 = 1;
/// Where `firmware-update` finds the version that runs, in the flash of the nRF52840.
const RUNNING_START: u32 = 224 * 1024;
/// `ota_0` in the partitions of the ESP32-C3: where it is, and how long.
const FIRST_HALF_START: usize = 0x1_0000;
const HALF_BYTES: usize = 0xA_0000;

struct Tried {
    told: String,
    taken: Option<Taken>,
}

impl From<String> for Tried {
    fn from(told: String) -> Self {
        Self { told, taken: None }
    }
}

fn main() -> ExitCode {
    let asked: Vec<String> = std::env::args().skip(1).collect();
    if asked.first().is_some_and(|word| word == "--help" || word == "-h") {
        println!(
            "usage: emulated-boards [<word>...]: all of these, or those whose name holds a word"
        );
        println!("{}", names());
        return ExitCode::SUCCESS;
    }
    match play(&asked) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn names() -> String {
    TRIES.map(|(chip, program, _)| format!("{chip}/{program}")).join("\n")
}

fn play(asked: &[String]) -> Outcome<()> {
    let is_asked = |name: &str| asked.is_empty() || asked.iter().any(|word| name.contains(word));
    let is_wanted = |chip: &str| {
        TRIES.iter().any(|(of, program, _)| *of == chip && is_asked(&format!("{of}/{program}")))
    };
    for (_, variable, name, advice) in TOOLS.iter().filter(|(chip, ..)| is_wanted(chip)) {
        is_there(variable, name, advice)?;
    }
    let bench = Bench::new()?;
    let mut compiled = Vec::new();
    let mut table = Vec::new();
    for (chip, program, attempt) in TRIES {
        let name = format!("{chip}/{program}");
        if !is_asked(&name) {
            continue;
        }
        if !compiled.contains(&chip) {
            bench.compile(chip, &[])?;
            compiled.push(chip);
        }
        let tried = attempt(&bench, program).map_err(|error| format!("{name}: {error}"))?;
        println!("== {name}\n{}\n", tried.told);
        table.extend(tried.taken.map(|taken| (name, taken)));
    }
    if compiled.is_empty() {
        return Err(format!("nothing has this name. There are\n{}", names()).into());
    }
    for (name, Taken { flash_bytes, stack_bytes }) in table {
        let (flash, stack) = (flash_bytes.div_ceil(1024), stack_bytes.div_ceil(1024));
        println!("{name:26} {flash:4} KB of flash, {stack:3} KB of stack at most");
    }
    Ok(())
}

/// One board in Renode, with its program loaded, and the port of its cable.
fn nrf52840(bench: &Bench, program: &str) -> Outcome<(Renode, String)> {
    let port = free_port()?;
    let firmware = bench.firmware("nrf52840", CORTEX_M4, program);
    let mut renode = Renode::start()?;
    renode.tell(&format!("$program=@{}", firmware.display()))?;
    renode.tell(&format!("$port={port}"))?;
    renode.include(&bench.of_the_book("nrf52840/renode/one-board.resc"))?;
    Ok((renode, format!("127.0.0.1:{port}")))
}

fn on_an_nrf52840(bench: &Bench, program: &str) -> Outcome<Tried> {
    let (mut renode, port) = nrf52840(bench, program)?;
    if program == "firmware-update" {
        let running = bench.made_anew("running.bin")?.display().to_string();
        bench.run(program, &["running", &running])?;
        renode.tell(&format!("sysbus LoadBinary @{running} {RUNNING_START:#x}"))?;
    }
    renode.paint_the_stack()?;
    renode.tell("start")?;
    let told = bench.run(program, &["board", &port])?;
    Ok(Tried { told, taken: Some(renode.taken()?) })
}

/// Two boards that speak by radio, and a stranger with a third one.
fn on_the_air(bench: &Bench, program: &str) -> Outcome<Tried> {
    let recipe = program.trim_end_matches("-by-radio");
    let second = if recipe == "drone-telemetry" { "radio-dongle" } else { program };
    let mut renode = Renode::start()?;
    let mut arguments = vec!["air".to_owned()];
    for (place, program) in [("first", program), ("second", second), ("third", "radio-dongle")] {
        let port = free_port()?;
        let firmware = bench.firmware("nrf52840", CORTEX_M4, program);
        renode.tell(&format!("${place}=@{}", firmware.display()))?;
        renode.tell(&format!("${place}Port={port}"))?;
        arguments.push(format!("127.0.0.1:{port}"));
    }
    renode.include(&bench.of_the_book("nrf52840/renode/three-radios.resc"))?;
    renode.tell("start")?;
    bench.run(recipe, &arguments).map(Tried::from)
}

fn cuts_of_power(bench: &Bench, program: &str) -> Outcome<Tried> {
    let recipe = program.trim_end_matches("-without-power");
    let (mut renode, port) = nrf52840(bench, recipe)?;
    renode.tell(&format!("sysbus.upperFlash CutThePower {CUTS} {SEED}"))?;
    renode.tell("start")?;
    let told = bench.run(recipe, &["cuts", &port])?;
    let in_a_write = renode.number("sysbus.upperFlash CutsInAWrite")?;
    let elsewhere = renode.number("sysbus.upperFlash CutsElsewhere")?;
    let cuts = format!(
        "of these cuts, {in_a_write} came in the middle of a write or an erase of the flash, and {elsewhere} elsewhere"
    );
    Ok(Tried::from(format!("{told}\n{cuts}")))
}

/// The emulator of Espressif, with a whole flash in a file: the loader of the chip, the partitions, then the program.
fn esp32c3(image: &Path) -> Outcome<(Running, String)> {
    let port = free_port()?;
    let running = start(
        Command::new(tool("QEMU_RISCV32", "qemu-system-riscv32"))
            .args(["-M", "esp32c3", "-display", "none", "-monitor", "none"])
            .args(["-drive", &format!("file={},if=mtd,format=raw", image.display())])
            .args(["-serial", &format!("tcp:127.0.0.1:{port},server=on,wait=on")]),
    )?;
    Ok((running, format!("127.0.0.1:{port}")))
}

/// Makes the file that goes in the flash. Without the partitions, it is the program alone, as an update carries it.
fn save_image(bench: &Bench, program: &str, name: &str, is_whole_flash: bool) -> Outcome<String> {
    let image = bench.made(name).display().to_string();
    let mut espflash = Command::new(tool("ESPFLASH", "espflash"));
    espflash.args(["save-image", "--chip", "esp32c3", "--flash-size", "4mb"]);
    if is_whole_flash {
        let partitions = bench.of_the_book("esp32c3/partitions.csv");
        espflash.args(["--merge", "--partition-table"]).arg(partitions);
    }
    espflash.arg(bench.firmware("esp32c3", RISC_V, program)).arg(&image);
    ends_well(&mut espflash)?;
    Ok(image)
}

fn on_an_esp32c3(bench: &Bench, program: &str) -> Outcome<Tried> {
    let image = save_image(bench, program, "flash.bin", true)?;
    let (_running, port) = esp32c3(Path::new(&image))?;
    bench.run(program, &["board", &port]).map(Tried::from)
}

/// The board receives the next version of its own program, and the loader of the chip starts it.
fn true_update(bench: &Bench, program: &str) -> Outcome<Tried> {
    let flash = save_image(bench, program, "flash.bin", true)?;
    let older = save_image(bench, program, "older.bin", false)?;
    bench.compile("esp32c3", &["--bin", program, "--features", "next-version"])?;
    let newer = save_image(bench, program, "newer.bin", false)?;
    let mut halves = Vec::new();
    for (image, version, half) in [(older, "2", "older.half"), (newer, "3", "newer.half")] {
        let half = bench.made_anew(half)?.display().to_string();
        bench.run(program, &["fill", &image, &HALF_BYTES.to_string(), version, &half])?;
        halves.push(half);
    }
    let mut bytes = fs::read(&flash)?;
    bytes[FIRST_HALF_START..FIRST_HALF_START + HALF_BYTES].copy_from_slice(&fs::read(&halves[0])?);
    fs::write(&flash, bytes)?;
    let (_running, port) = esp32c3(Path::new(&flash))?;
    bench.run(program, &["board", &port, &halves[0], &halves[1]]).map(Tried::from)
}

/// `rp2040js` comes from npm the first time.
fn on_an_rp2040(bench: &Bench, program: &str) -> Outcome<Tried> {
    let folder = bench.made("rp2040-emulator");
    fs::create_dir_all(&folder)?;
    for file in ["board.js", "package.json"] {
        fs::copy(bench.of_the_book("rp2040/emulator").join(file), folder.join(file))?;
    }
    if !folder.join("node_modules").exists() {
        let mut npm = Command::new(tool("NPM", "npm"));
        ends_well(npm.args(["install", "--ignore-scripts"]).current_dir(&folder))?;
    }
    let port = free_port()?;
    let _running = start(
        Command::new(tool("NODE", "node"))
            .arg("board.js")
            .arg(bench.firmware("rp2040", CORTEX_M0, program))
            .arg(port.to_string())
            .current_dir(&folder),
    )?;
    bench.run(program, &["board", &format!("127.0.0.1:{port}")]).map(Tried::from)
}
