//! For the tests: the program of a board, on your computer, with a flash whose power goes now and then. The emulators run the same one on the
//! processor of a chip.

use std::cell::RefCell;
use std::convert::Infallible;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use crate::cable::{Cable, Wire};
use crate::cut_flash::CutFlash;
use crate::on_board::Stopped;
use crate::simulated::Simulated;

pub struct Line(TcpStream);

impl Wire for Line {
    type Error = std::io::Error;

    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<()> {
        self.0.read_exact(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.0.write_all(bytes)
    }
}

/// Gives the port where this board is. The power goes in the middle of a write of the flash, once in `steps_between_cuts` steps or so.
pub fn board(
    sectors: usize,
    steps_between_cuts: Option<u32>,
    program: impl Fn(Cable<Line>, &RefCell<CutFlash>) -> Result<Infallible, Stopped> + Send + 'static,
) -> String {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = door.local_addr().unwrap().to_string();
    thread::spawn(move || {
        let (line, _) = door.accept().unwrap();
        line.set_nodelay(true).unwrap();
        let flash = RefCell::new(CutFlash::new(sectors));
        let mut chance = Simulated::new(3);
        loop {
            flash.borrow_mut().steps_before_the_cut =
                steps_between_cuts.map(|steps| 1 + chance.below(2 * steps).cast_unsigned());
            let Err(stopped) = program(Cable(Line(line.try_clone().unwrap())), &flash);
            if stopped == Stopped("the cable does not answer") {
                break; // the computer has gone
            }
        }
    });
    address
}
