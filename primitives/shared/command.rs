//! What each program of this page does around its work: it reads the words of the command, and says in a sentence what went wrong.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::{self, ExitCode};

/// Gives `work` the words typed after the name of the program. An error is said on the error output, and the program ends with 1.
pub fn run(work: impl FnOnce(&[&str]) -> Result<ExitCode, Box<dyn Error>>) -> ExitCode {
    run_with(std::env::args_os().skip(1), work).unwrap_or_else(|error| {
        // In one piece: several programs may write in one log.
        let _ = io::stderr().write_all(format!("{error}\n").as_bytes()); // nobody may be there to read it
        ExitCode::FAILURE
    })
}

/// Where the answer goes. Whoever reads us, `head` for example, may leave before its end: what comes next is written nowhere, and the work goes on, since
/// the verdict is in the code. A disk that is full is an error. A long list goes to `io::stdout()`, and stops there.
pub fn screen() -> impl Write {
    Screen
}

struct Screen;

impl Screen {
    fn unless_nobody_reads<Done>(written: io::Result<Done>, done: Done) -> io::Result<Done> {
        match written {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(done),
            written => written,
        }
    }
}

impl Write for Screen {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        Self::unless_nobody_reads(io::stdout().write(bytes), bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Self::unless_nobody_reads(io::stdout().flush(), ())
    }
}

/// The same with these words. The error is the sentence to say.
pub fn run_with(
    typed: impl Iterator<Item = OsString>,
    work: impl FnOnce(&[&str]) -> Result<ExitCode, Box<dyn Error>>,
) -> Result<ExitCode, String> {
    let mut words = Vec::new();
    for word in typed {
        let word = word.into_string();
        let word = word.map_err(|word| format!("{}: this word is not in UTF-8", word.display()))?;
        if word.is_empty() {
            return Err("a word of this command is empty: a variable may not be set".to_owned());
        }
        words.push(word);
    }
    if matches!(words.first().map(String::as_str), Some("--help" | "-h")) {
        // With no word at all, each of these programs says how to call it: `--help` asks for the same.
        return work(&[]).or_else(|usage| {
            writeln!(io::stdout(), "{usage}").ok(); // whoever asked may have left
            Ok(ExitCode::SUCCESS)
        });
    }
    match work(&words.iter().map(String::as_str).collect::<Vec<_>>()) {
        // Whoever read a long list, `head` for example, has enough.
        Err(error) if is_closed_pipe(&*error) => Ok(ExitCode::SUCCESS),
        outcome => outcome.map_err(|error| error.to_string()),
    }
}

/// Writes a file for its owner alone, and never over another one. It has its name once it is whole on the disk: a program that is stopped leaves no half of a
/// secret under it.
pub fn write_new(path: impl AsRef<Path>, text: &str) -> Result<(), String> {
    let path = path.as_ref();
    let mut unfinished = path.as_os_str().to_owned();
    unfinished.push(format!(".{}.unfinished", process::id()));
    let unfinished = Path::new(&unfinished);
    // What a program of the same number left when it was stopped, or a link that somebody put there.
    fs::remove_file(unfinished).ok();
    let written = match path.symlink_metadata() {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(_) => write_for_its_owner(unfinished, text)
            .and_then(|()| take_name(unfinished, path))
            .and_then(|()| sync_folder_of(path)),
    };
    fs::remove_file(unfinished).ok(); // it may have its name already: what matters is the first error
    written.map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => {
            format!("{}: there is a file of this name already: take another name", path.display())
        }
        _ => format!("{}: {error}", path.display()),
    })
}

/// Reads a secret, if nobody else on the machine can: an editor or `echo` opens a new file to all. Windows gives a file the rights of its folder.
pub fn read_secret_text(path: impl AsRef<Path>) -> Result<String, String> {
    let path = path.as_ref();
    let named = |error: io::Error| format!("{}: {error}", path.display());
    let text = fs::read_to_string(path).map_err(named)?;
    #[cfg(unix)]
    {
        const THE_OTHERS: u32 = 0o077;
        let metadata = fs::metadata(path).map_err(named)?;
        if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & THE_OTHERS != 0 {
            let path = path.display();
            return Err(format!("{path}: others can read this secret: chmod 600 {path}"));
        }
    }
    Ok(text)
}

fn write_for_its_owner(path: &Path, text: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Never in the place of another file: `fs::rename` alone would write over it. Most USB sticks know no second name for a file: there, an empty one holds the
/// name for us, for an instant.
fn take_name(unfinished: &Path, path: &Path) -> io::Result<()> {
    if fs::hard_link(unfinished, path).is_ok() {
        return Ok(());
    }
    File::create_new(path)?;
    fs::rename(unfinished, path).inspect_err(|_| {
        fs::remove_file(path).ok(); // the empty one
    })
}

/// A name that comes is on the disk once its folder is. Windows does it by itself.
fn sync_folder_of(path: &Path) -> io::Result<()> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    if cfg!(unix) { File::open(folder.unwrap_or(Path::new(".")))?.sync_all() } else { Ok(()) }
}

fn is_closed_pipe(error: &(dyn Error + 'static)) -> bool {
    let error = error.downcast_ref::<io::Error>();
    error.is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
}
