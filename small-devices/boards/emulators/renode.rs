//! Renode, that plays the boards with an nRF52840: it is told what to do line by line, as somebody would at its prompt.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use crate::bench::{Outcome, tool};

/// The first script takes the longest: Renode compiles the parts of the chip that are in the book.
const PATIENCE: Duration = Duration::from_secs(120);
/// What the memory of the stack holds before the program starts.
const PAINT: u32 = 0xA5A5_A5A5;

pub struct Renode {
    process: Child,
    orders: ChildStdin,
    says: Receiver<String>,
    asked: usize,
}

/// What a program took from its chip, at most.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    pub flash_bytes: u32,
    pub stack_bytes: u32,
}

impl Renode {
    pub fn start() -> Outcome<Self> {
        let name = tool("RENODE", "renode");
        let mut process = Command::new(&name)
            .args(["--disable-xwt", "--plain", "--console", "--hide-log"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("{name}: {error}. Install Renode, from renode.io"))?;
        let orders = process.stdin.take().ok_or("Renode does not listen")?;
        let output = process.stdout.take().ok_or("Renode says nothing")?;
        let (gives, says) = channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if gives.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self { process, orders, says, asked: 0 })
    }

    /// Gives what Renode answers to an order.
    pub fn tell(&mut self, order: &str) -> Outcome<String> {
        self.asked += 1;
        let end = format!("done {}", self.asked);
        writeln!(self.orders, "{order}\necho \"{end}\"")?;
        self.orders.flush()?;
        let mut answer = Vec::new();
        loop {
            let line = self.says.recv_timeout(PATIENCE);
            let line = line.map_err(|_| format!("Renode does not answer to: {order}"))?;
            if line.trim() == end {
                break;
            }
            answer.push(line);
        }
        // It repeats each order after its prompt.
        answer.retain(|line| !line.starts_with('(') && !line.trim().is_empty());
        let answer = answer.join("\n");
        if answer.contains("There was an error") {
            return Err(format!("Renode, to {order}: {answer}").into());
        }
        Ok(answer)
    }

    /// Reads a script of the folder `renode` of a board.
    pub fn include(&mut self, script: &Path) -> Outcome<()> {
        self.tell(&format!("include @{}", script.display())).map(|_| ())
    }

    pub fn number(&mut self, order: &str) -> Outcome<u32> {
        let answer = self.tell(order)?;
        let answer = answer.trim();
        let number = match answer.strip_prefix("0x") {
            Some(digits) => u32::from_str_radix(digits, 16),
            None => answer.parse(),
        };
        Ok(number.map_err(|_| format!("Renode, to {order}: {answer}"))?)
    }

    /// Once the program is loaded, and before it starts: fills the memory of the stack, each time that the program begins.
    pub fn paint_the_stack(&mut self) -> Outcome<()> {
        let begins = self.symbol("main")?;
        let (end, start) = (self.symbol("_stack_end")?, self.symbol("_stack_start")?);
        // What the program does before `main` takes a few words: they stay as they are.
        let end_of_paint = start - 64;
        self.tell(&format!(
            "sysbus.cpu AddHook {begins:#x} \"bus = self.GetMachine().SystemBus; \
             [bus.WriteDoubleWord(place, {PAINT:#x}) for place in range({end:#x}, {end_of_paint:#x}, 4)]\""
        ))?;
        Ok(())
    }

    /// The stack goes down: the lowest word that lost its paint says how far it went.
    pub fn taken(&mut self) -> Outcome<Taken> {
        let (end, start) = (self.symbol("_stack_end")?, self.symbol("_stack_start")?);
        let lowest = self.number(&format!(
            "python \"print(next(place for place in range({end:#x}, {start:#x}, 4) \
             if monitor.Machine.SystemBus.ReadDoubleWord(place) != {PAINT:#x}))\""
        ))?;
        let first_values = self.symbol("__sidata")?;
        let values = self.symbol("__edata")? - self.symbol("__sdata")?;
        Ok(Taken { flash_bytes: first_values + values, stack_bytes: start - lowest })
    }

    fn symbol(&mut self, name: &str) -> Outcome<u32> {
        self.number(&format!("sysbus GetSymbolAddress \"{name}\""))
    }
}

impl Drop for Renode {
    fn drop(&mut self) {
        let _is_told = writeln!(self.orders, "quit").is_ok();
        for _ in 0..50 {
            if matches!(self.process.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _is_stopped = self.process.kill().is_ok();
        let _is_over = self.process.wait().is_ok();
    }
}
