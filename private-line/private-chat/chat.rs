//! A conversation with somebody who was let in, or whom we called.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_private_line::{CallError, Door, KnownPeer, serve};

use crate::on_screen::on_screen;

/// One thread does everything: it says what was typed, a part of it if it is long, then listens for so long, and so on.
const TURN: Duration = Duration::from_millis(50);
/// When both paste a book, each hears what has come between two parts of what it says.
const SHORT_TURN: Duration = Duration::from_millis(5);
const MOST_BYTES_IN_A_TURN: usize = 64 * 1024;
/// A computer that sleeps, or a cable that was cut, does not hang up. So each says now and then that it is there, and after this time
/// without a sign, the other one is gone.
pub const LONGEST_SILENCE: Duration = Duration::from_secs(60);

/// Waits for somebody of the list. Strangers, and programs that try every port of the internet, are told to `refused`, and do not end
/// the wait. Later callers hear that the line is busy.
pub fn wait_for_a_friend(
    listener: TcpListener,
    door: Arc<Door>,
    refused: impl Fn(SocketAddr, CallError) + Send + Sync + 'static,
) -> Option<KnownPeer> {
    let (sender, friends) = channel();
    let is_first = AtomicBool::new(true);
    thread::spawn(move || {
        serve(&listener, &door, move |caller, friend| match friend {
            Ok(mut friend) => {
                if is_first.swap(false, Ordering::SeqCst) {
                    sender.send(friend).ok(); // the program may be ending
                } else {
                    friend.decline("somebody else is on the line").ok();
                    friend.hang_up().ok();
                }
            }
            Err(refusal) => refused(caller, refusal),
        })
    });
    friends.recv().ok()
}

/// Carries the conversation until one of the two leaves. The end of what is typed is the end of the conversation.
pub fn talk(
    mut friend: KnownPeer,
    typed: &Receiver<String>,
    longest_silence: Duration,
    mut show: impl FnMut(String),
) -> Result<(), CallError> {
    let name = friend.person().name.clone();
    show(format!("{name} is here"));
    let (mut last_sign, mut last_heard) = (Instant::now(), Instant::now());
    loop {
        let mut said_bytes = 0;
        while said_bytes < MOST_BYTES_IN_A_TURN {
            match typed.try_recv() {
                Ok(line) => {
                    said_bytes += line.len().max(1);
                    match friend.say("line", line.as_bytes()) {
                        Err(error @ CallError::TooLong { .. }) => {
                            show(format!("not sent: {error}"));
                        }
                        said => said?,
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return friend.hang_up(),
            }
        }
        if last_sign.elapsed() > longest_silence / 3 {
            friend.say("still-here", b"")?;
            last_sign = Instant::now();
        }
        let mut turn = if said_bytes > 0 { SHORT_TURN } else { TURN };
        loop {
            match friend.hear_within(turn) {
                Ok(Some((word, text))) => {
                    last_heard = Instant::now();
                    if word == "line" {
                        show(format!("{name}: {}", on_screen(&text)));
                    }
                    turn = SHORT_TURN;
                }
                Ok(None) if last_heard.elapsed() <= longest_silence => break,
                Ok(None) => return Err(CallError::Silence),
                Err(CallError::HungUp) => {
                    show(format!("{name} has left"));
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        }
    }
}
