//! Where things are, and what is started: the programs of the book, those of the chips, and the emulators.

use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};

pub type Outcome<T> = Result<T, Box<dyn Error>>;

pub struct Bench {
    /// The folder `boards`.
    boards: PathBuf,
    /// The programs of the book for this computer, this one included.
    programs: PathBuf,
}

/// An emulator that stops with the attempt.
pub struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _is_stopped = self.0.kill().is_ok();
        let _is_over = self.0.wait().is_ok();
    }
}

impl Bench {
    pub fn new() -> Outcome<Self> {
        let itself = std::env::current_exe()?;
        let programs = itself.parent().ok_or("this program is nowhere")?.to_owned();
        Ok(Self { boards: Path::new(env!("CARGO_MANIFEST_DIR")).join("boards"), programs })
    }

    pub fn of_the_book(&self, path: &str) -> PathBuf {
        self.boards.join(path)
    }

    /// A file that is made here, beside the programs.
    pub fn made(&self, name: &str) -> PathBuf {
        self.programs.join("boards").join(name)
    }

    /// The same, for a file that a program of the book makes: none writes over one that is there, and the last run left it.
    pub fn made_anew(&self, name: &str) -> Outcome<PathBuf> {
        let path = self.made(name);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(format!("{}: {error}", path.display()).into())
            }
            _ => Ok(path),
        }
    }

    /// The program of a chip, once `compile` made it.
    pub fn firmware(&self, chip: &str, target: &str, name: &str) -> PathBuf {
        self.made(chip).join(target).join("release").join(name)
    }

    pub fn compile(&self, chip: &str, more: &[&str]) -> Outcome<()> {
        let mut cargo = Command::new("cargo");
        cargo.args(["build", "--release", "--quiet", "--target-dir"]).arg(self.made(chip));
        cargo.args(more).current_dir(self.boards.join(chip));
        ends_well(&mut cargo).map(|_| ())
    }

    /// Runs a program of the book, and gives what it says.
    pub fn run<A: AsRef<OsStr>>(&self, name: &str, arguments: &[A]) -> Outcome<String> {
        ends_well(Command::new(self.programs.join(name)).args(arguments))
    }
}

/// Says at once that a tool is not there: the programs of a chip take minutes to compile.
pub fn is_there(variable: &str, name: &str, advice: &str) -> Outcome<()> {
    let name = tool(variable, name);
    let mut version = Command::new(&name);
    version.arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    version.status().map(|_| ()).map_err(|error| format!("{name}: {error}. {advice}").into())
}

/// Runs a tool to its end, and gives what it says.
pub fn ends_well(command: &mut Command) -> Outcome<String> {
    let name = Path::new(command.get_program()).display().to_string();
    let output = command.output().map_err(|error| format!("{name}: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
    } else {
        Err(format!("{name}: {}", String::from_utf8_lossy(&output.stderr).trim_end()).into())
    }
}

/// Starts an emulator, that says nothing here.
pub fn start(command: &mut Command) -> Outcome<Running> {
    let name = Path::new(command.get_program()).display().to_string();
    let process = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    Ok(Running(process.map_err(|error| format!("{name}: {error}. Is it installed?"))?))
}

/// A tool, by its name, or where a variable says that it is.
pub fn tool(variable: &str, name: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| name.to_owned())
}

/// Not those that the system gives to a call that goes out before the emulator is there: they are higher. Nor those from 20,000 on, where other
/// tests of this book look for theirs: an emulator ends its talk when somebody else knocks.
const PORTS: Range<u16> = 12_000..20_000;

/// A port that nobody uses. Two runs at once begin at two places.
pub fn free_port() -> Outcome<u16> {
    static TAKEN: AtomicU16 = AtomicU16::new(0);
    let first = (std::process::id() % u32::from(PORTS.end - PORTS.start)) as u16;
    for _ in PORTS {
        let place = first + TAKEN.fetch_add(1, Ordering::Relaxed);
        let port = PORTS.start + place % (PORTS.end - PORTS.start);
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }
    Err("no port is free".into())
}
