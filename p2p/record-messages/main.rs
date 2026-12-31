//! Shows what two nodes say to each other, encrypted or not: it stands between them, and passes everything on.
//!
//! `record-messages <address to listen on> <address of a node> <mainnet|testnet4|signet|regtest>`, then give the first address to the
//! program that would call the node.

use std::net::TcpListener;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};

#[path = "../shared/listen.rs"]
mod listen;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/nodes.rs"]
mod nodes;
#[path = "../../private-line/shared/on_screen.rs"]
mod on_screen;
mod relay;

use listen::listen;
use networks::network_called;
use nodes::{check_the_address, end_with, node_at, print, show, words_of_the_command};
use on_screen::on_screen;
use relay::{line_for, pass_on};

const PATIENCE: Duration = Duration::from_secs(30);
const MOST_CALLS: usize = 100;

fn main() -> ExitCode {
    let words = words_of_the_command();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let ([own_address, node, network], option) = (match words.as_slice() {
        [first @ .., option] if first.len() == 3 => (first, Some(*option)),
        all => (all, None),
    }) else {
        return end_with(
            "usage: record-messages <address to listen on> <address of a node> <network>",
        );
    };
    match run(own_address, node, network, option) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(own_address: &str, node: &str, network: &str, option: Option<&str>) -> Result<(), String> {
    let settings = ConnectionSettings::new(network_called(network)?, PATIENCE);
    check_the_address(node)?;
    let listener = listen(own_address, option)?;
    print(format_args!("give {own_address} to the program that calls"));
    record(&listener, node, settings)
}

/// Passes every call on to the node, a thread for each.
fn record(listener: &TcpListener, node: &str, settings: ConnectionSettings) -> ! {
    let open_calls = Arc::new(());
    let mut call = 0_u64;
    loop {
        let caller = PeerConnection::accept(listener, &settings);
        let Ok(caller) = caller.inspect_err(|_| thread::sleep(Duration::from_millis(10))) else {
            continue; // they have hung up already
        };
        if Arc::strong_count(&open_calls) > MOST_CALLS {
            continue;
        }
        call += 1;
        let (number, open_call, node) = (call, Arc::clone(&open_calls), node.to_owned());
        thread::spawn(move || {
            let started = Instant::now();
            let note = |line: &str| {
                let seconds = started.elapsed().as_secs_f64();
                show(format_args!("{seconds:8.3} call {number} {}", on_screen(line)));
            };
            let passed = node_at(&node).and_then(|node| {
                let passed =
                    pass_on(caller, node, &settings, |way, said| note(&line_for(way, said)));
                passed.map_err(|error| error.to_string())
            });
            match passed {
                Ok(()) => note("is over"),
                Err(error) => note(&format!("is over: {error}")),
            }
            drop(open_call);
        });
    }
}

#[cfg(test)]
mod tests;
