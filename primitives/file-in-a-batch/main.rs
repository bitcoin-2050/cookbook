//! Seals a folder of files with one line of text, then proves that any of them was there, without showing the others.
//!
//! `file-in-a-batch seal <folder> <new list>` prints the line to publish; `file-in-a-batch prove <list> <file> <new proof>` writes a
//! small file to give with one of them; whoever receives both runs `file-in-a-batch check <file> <proof> <line>`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

mod batch;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
use batch::{MerkleRoot, Proof, Sealed};
use counted::counted;
use files::{Readers, refuse_if_there, write_new};

fn main() -> ExitCode {
    command::run(|words| {
        let mut code = ExitCode::SUCCESS;
        let said = match words {
            ["seal", folder, list] => {
                refuse_if_there(Path::new(list))?; // now, and not after an hour of reading
                let sealed = Sealed::of_folder(Path::new(folder))?;
                write(list, &sealed.to_string())?;
                let files = counted(sealed.file_count(), "file");
                format!("{list}: {files}, keep it\nthe line to publish:\n{}", sealed.line())
            }
            ["prove", list, name, proof] => {
                let sealed = read(list, Sealed::from_text)?;
                write(proof, &sealed.prove(name)?.to_string())?;
                format!("{proof}: give it with {name}")
            }
            ["check", file, proof, line] => {
                let line: MerkleRoot =
                    line.trim().parse().map_err(|error| format!("{line}: {error}"))?;
                let proof = read(proof, Proof::from_text)?;
                if proof.is_right(Path::new(file), &line)? {
                    format!("{file} was in the batch, exactly as it is: file {}", proof.place())
                } else {
                    code = ExitCode::FAILURE;
                    format!(
                        "{file} was not in this batch, or it has changed, or this is not its proof"
                    )
                }
            }
            _ => {
                return Err("usage: file-in-a-batch seal <folder> <new list> | prove <list> \
                            <file> <new proof> | check <file> <proof> <line>"
                    .into());
            }
        };
        writeln!(command::screen(), "{said}")?;
        Ok(code)
    })
}

/// For its owner alone: whoever reads the list can check a guess about what any of the files says.
fn write(path: &str, text: &str) -> Result<(), String> {
    write_new(Path::new(path), Readers::OwnerOnly, |file| file.write_all(text.as_bytes()))
}

fn read<Read>(
    path: &str,
    from_text: impl Fn(&str) -> Result<Read, String>,
) -> Result<Read, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    from_text(&text).map_err(|error| format!("{path}: {error}"))
}

#[cfg(test)]
#[path = "../shared/python.rs"]
mod python;
#[cfg(test)]
mod tests;
