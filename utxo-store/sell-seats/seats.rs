//! Sells each seat once, when hundreds of people come at the same second: one thread has the folder, and writes to the disk once for
//! all those who wait.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use crate::things::{KeptOpen, Moment, NotDone, NotOpened, Thing, Things, key_of};

/// Past that, those who come wait before they are even in the queue: the memory stays small.
const LONGEST_QUEUE: usize = 10_000;
const CLOSED: &str = "the box office is closed: start it again";
/// What the folder keeps, as it is written there.
pub const KEPT: &str = "seats that are sold";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// It is on the disk for good. The number of the sale is for the ticket.
    Sold {
        sale: u64,
    },
    Taken,
    NoSuchSeat,
    /// The disk failed. Nobody was told that they have this seat, and it may be sold all the same: [`BoxOffice::sales`] says whose it is.
    Failed(String),
}

/// What one buyer waits for.
struct Order {
    seat: String,
    buyer: String,
    answer: SyncSender<Answer>,
}

enum Request {
    Buy(Order),
    /// What is sold already.
    List(SyncSender<Result<Moment, NotDone>>),
}

/// A sale: its number, then the seat and who has it, `B12 ana@example.org`. A seat with a space in its name is between quotation marks.
pub type Sale = (u64, String);

/// Give a copy to each thread that has a buyer.
#[derive(Clone)]
pub struct BoxOffice {
    queue: SyncSender<Request>,
}

impl BoxOffice {
    /// `seats` are those of the hall. The folder has those that are sold. `most_at_once` is how many buyers one write to the disk may
    /// serve: 1,000 is a good number.
    pub fn open(
        folder: &Path,
        seats: HashSet<String>,
        most_at_once: usize,
    ) -> Result<Self, NotOpened> {
        let sold = KeptOpen::new(Things::open_or_make(folder, KEPT)?);
        let (queue, requests) = sync_channel(LONGEST_QUEUE);
        thread::spawn(move || Keeper { sold, seats, most_at_once }.serve(&requests));
        Ok(Self { queue })
    }

    /// Waits for the answer: a few milliseconds, those of the disk.
    pub fn buy(&self, seat: &str, buyer: &str) -> Answer {
        let (answer, answered) = sync_channel(1);
        let order = Order { seat: seat.to_owned(), buyer: buyer.to_owned(), answer };
        let closed = || Answer::Failed(CLOSED.to_owned());
        if self.queue.send(Request::Buy(order)).is_err() {
            return closed();
        }
        answered.recv().unwrap_or_else(|_| closed())
    }

    /// The seats that are sold now, in the order of the sales. The buyers go on meanwhile.
    pub fn sales(&self) -> Result<Vec<Sale>, NotDone> {
        let (answer, answered) = sync_channel(1);
        let closed = || NotDone::Failed(CLOSED.to_owned());
        self.queue.send(Request::List(answer)).map_err(|_| closed())?;
        sales_of(&answered.recv().map_err(|_| closed())??)
    }
}

/// The only one who touches the folder.
struct Keeper {
    sold: KeptOpen,
    seats: HashSet<String>,
    most_at_once: usize,
}

impl Keeper {
    /// Until the last `BoxOffice` goes.
    fn serve(mut self, requests: &Receiver<Request>) {
        while let Ok(first) = requests.recv() {
            // While the disk was writing, others came: they are served together.
            let others = requests.try_iter().take(self.most_at_once.saturating_sub(1));
            let (mut round, mut lists) = (Vec::new(), Vec::new());
            for request in std::iter::once(first).chain(others) {
                match request {
                    Request::Buy(order) => round.push(order),
                    Request::List(answer) => lists.push(answer),
                }
            }
            let answers = self.sell_together(&round);
            for (order, answer) in round.into_iter().zip(answers) {
                order.answer.send(answer).ok(); // this buyer may have left
            }
            for list in lists {
                list.send(self.sold.with(|sold| sold.now())).ok();
            }
        }
    }

    /// One write for all. Nobody is told that a seat is theirs before it, and nobody at all when the disk fails.
    fn sell_together(&mut self, round: &[Order]) -> Vec<Answer> {
        if round.is_empty() {
            return Vec::new();
        }
        let seats = &self.seats;
        let sold = self.sold.with(|sold| {
            let answers: Result<Vec<_>, _> =
                round.iter().map(|order| decide(sold, seats, &order.seat, &order.buyer)).collect();
            let answers = answers?;
            if answers.iter().any(|answer| matches!(answer, Answer::Sold { .. })) {
                sold.wait_for_the_disk()?;
            }
            Ok(answers)
        });
        let failed = |error: NotDone| vec![Answer::Failed(error.to_string()); round.len()];
        sold.unwrap_or_else(failed)
    }
}

/// The first who comes has the seat, and one who is refused changes nothing for the others. An error is one of the disk, and nobody of this
/// round has a seat then.
pub fn decide(
    sold: &mut Things,
    seats: &HashSet<String>,
    seat: &str,
    buyer: &str,
) -> Result<Answer, NotDone> {
    if !seats.contains(seat) {
        return Ok(Answer::NoSuchSeat);
    }
    let text = format!("{} {buyer}", in_the_list(seat)).into_bytes();
    let sale = Thing { number: sold.last_step() + 1, text };
    let key = key_of(seat.as_bytes());
    match sold.change_without_waiting(&[], vec![(key, sale)]) {
        Ok(sale) => Ok(Answer::Sold { sale }),
        Err(NotDone::AlreadyThere(_)) => Ok(Answer::Taken),
        Err(NotDone::Failed(reason)) => Err(NotDone::Failed(reason)),
        Err(error) => Ok(Answer::Failed(error.to_string())),
    }
}

/// `Balcony 12 ana` would be the seat `Balcony` of somebody named `12 ana`.
fn in_the_list(seat: &str) -> String {
    if seat.contains(char::is_whitespace) { format!("\"{seat}\"") } else { seat.to_owned() }
}

/// The same as [`BoxOffice::sales`], when no box office has the folder.
pub fn sales_in(folder: &Path) -> Result<Vec<Sale>, NotOpened> {
    let sales = Things::open(folder, KEPT)?.now().and_then(|moment| sales_of(&moment));
    sales.map_err(|error| NotOpened::Failed(error.to_string()))
}

fn sales_of(moment: &Moment) -> Result<Vec<Sale>, NotDone> {
    let mut sales = Vec::new();
    moment.each(|_, sale| {
        sales.push((sale.number, String::from_utf8_lossy(&sale.text).into_owned()));
    })?;
    sales.sort();
    Ok(sales)
}
