//! Sells a file against a signed payment order, without trust between the two: to cash the order, the seller must reveal the
//! secret that opens the file.
//!
//! `sell-a-file offer <secret key> <file> <order> <new folder>`: the seller. `<folder>/offer` goes to the buyer, the rest stays
//! `sell-a-file read <public key of the seller> <offer>`: the buyer sees what is asked, and that it comes from this seller
//! `sell-a-file promise <secret key> <public key of the seller> <offer> <order> <promise>`: the buyer checks the offer, and promises to pay this
//! `sell-a-file cash <public key of the buyer> <folder> <promise> <signed order>`: the seller makes the promise a signed order, for the bank
//! `sell-a-file check <public key of the buyer> <offer> <signed order>`: what the bank does
//! `sell-a-file open <offer> <promise> <signed order> <file>`: the buyer finds the secret in the signed order, and opens the file
//!
//! The keys of the seller and of the buyer are those that `sign-messages` makes.

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/keys.rs"]
mod keys;
mod pieces;
mod sale;
#[path = "../shared/signing.rs"]
mod signing;

use keys::{read_public_key, read_secret_key};
use sale::{cash, make_offer, make_promise, open, read_offer};
use signing::{check, text_to_sign};

const USAGE: &str = "usage: sell-a-file offer <secret key> <file> <order> <new folder>
       sell-a-file read <public key of the seller> <offer>
       sell-a-file promise <secret key> <public key of the seller> <offer> <order> <promise>
       sell-a-file cash <public key of the buyer> <folder> <promise> <signed order>
       sell-a-file check <public key of the buyer> <offer> <signed order>
       sell-a-file open <offer> <promise> <signed order> <file>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, seller, file, order, folder] if verb == "offer" => {
            let seller = read_secret_key(Path::new(seller))?;
            let to_send = make_offer(&seller, Path::new(file), text(order)?, Path::new(folder))?;
            Ok(format!("{}, for the buyer: {}", to_send.display(), read_offer(&to_send)?.order))
        }
        [verb, seller, offer] if verb == "read" => {
            let (seller, offer) =
                (read_public_key(Path::new(seller))?, read_offer(Path::new(offer))?);
            offer.check_seller(&seller)?;
            Ok(offer.order)
        }
        [verb, secret, seller, offer, order, promise] if verb == "promise" => {
            let offer = read_offer(Path::new(offer))?;
            let buyer = read_secret_key(Path::new(secret))?;
            let seller = read_public_key(Path::new(seller))?;
            make_promise(&buyer, &seller, &offer, text(order)?, Path::new(promise))?;
            let promise = promise.display();
            Ok(format!(
                "{promise}: for the seller alone, who may cash it from now on. Keep it: it opens the file"
            ))
        }
        [verb, buyer, folder, promise, signed_order] if verb == "cash" => {
            let buyer = read_public_key(Path::new(buyer))?;
            cash(&buyer, Path::new(folder), Path::new(promise), Path::new(signed_order))?;
            Ok(format!("{}: signed by the buyer, for the bank", signed_order.display()))
        }
        [verb, buyer, offer, signed_order] if verb == "check" => {
            let (buyer, offer) =
                (read_public_key(Path::new(buyer))?, read_offer(Path::new(offer))?);
            check(&buyer, &text_to_sign(&offer.order), Path::new(signed_order))?;
            Ok(format!("the buyer signed: {}", offer.order))
        }
        [verb, offer, promise, signed_order, file] if verb == "open" => {
            let offer = read_offer(Path::new(offer))?;
            open(&offer, Path::new(promise), Path::new(signed_order), Path::new(file))?;
            Ok(format!("{}: opened", file.display()))
        }
        _ => Err(USAGE.into()),
    }
}

fn text(argument: &OsStr) -> Result<&str, &'static str> {
    argument.to_str().ok_or("the order must be in UTF-8")
}

#[cfg(test)]
mod tests;
