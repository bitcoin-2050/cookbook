//! The secret that two machines share, in a file that nobody else reads: with it, each makes the sum of its own table.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use bitcoin2050_swiftsync::{SALT_SIZE_BYTES, SharedSecret};

use crate::new_file::NewFile;

/// Draws a new one, and writes it in `file`, whole or not at all. It never replaces another.
pub fn new_secret(file: &str) -> Result<(), String> {
    let secret = SharedSecret::from_operating_system().map_err(|error| error.to_string())?;
    let written = NewFile::create_private(Path::new(file)).and_then(|mut output| {
        output.write_all(secret.as_bytes())?;
        output.keep()
    });
    written.map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => format!("{file}: it is there already, and is not replaced"),
        _ => error.to_string(),
    })
}

/// Whoever reads the secret can prepare two tables that differ and have the same sum.
pub fn read_secret(file: &str) -> Result<SharedSecret, String> {
    let named = |error: io::Error| format!("{file}: {error}");
    #[cfg(unix)]
    {
        let metadata = fs::metadata(file).map_err(named)?;
        if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o077 != 0 {
            return Err(format!("{file}: others can read this secret: chmod 600 {file}"));
        }
    }
    let bytes = fs::read(file).map_err(named)?;
    let secret: [u8; SALT_SIZE_BYTES] = bytes.try_into().map_err(|bytes: Vec<u8>| {
        let count = bytes.len();
        format!("{file}: a secret of {SALT_SIZE_BYTES} bytes is expected, and not {count}")
    })?;
    Ok(SharedSecret::from_bytes(secret))
}
