//! One program at a time has a folder. The next one waits a little for its turn: two that begin in the same second both do their work, and a
//! system that looks at our files may hold the lock of a program for an instant after its end.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{File, TryLockError};
use std::io;
use std::thread;
use std::time::{Duration, Instant};

pub const PATIENCE: Duration = Duration::from_secs(2);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(5);

/// Whether the lock is ours. It is not when another program still has it after two seconds.
pub fn take_turn(lock: &File) -> io::Result<bool> {
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(true),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) if start.elapsed() >= PATIENCE => return Ok(false),
            Err(TryLockError::WouldBlock) => thread::sleep(TIME_BETWEEN_TRIES),
        }
    }
}
