//! A sale without trust between the two: to cash the payment, the seller must reveal the secret that opens the file.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_p521_schnorr::adaptor::{PRE_SIGNATURE_BYTES, PreSignature};
use bitcoin2050_p521_schnorr::{
    ComputationFault, PUBLIC_KEY_BYTES, PublicKey, SECRET_KEY_BYTES, SIGNATURE_BYTES, SecretKey,
    wipe,
};
use bitcoin2050_primitives::{Sha256, hex};
use chacha20poly1305::{ChaCha20Poly1305, Key, KeyInit};

use crate::files::{
    Readers, Source, hash_of, named, read_small, refuse_if_others_read, write_new, write_new_folder,
};
use crate::keys::{
    MOST_BYTES_OF_A_LINE, bytes_of_digits, fresh_bytes, random_key, read_secret_key,
    write_secret_key,
};
use crate::pieces::{decrypt, encrypt};
use crate::signing::{
    check, read_signature, refuse_a_list, refuse_what_is_hidden, sign, text_to_sign,
    write_signature,
};

/// Hashed in front of the secret: what opens this file opens nothing else. Write your own.
const FILE_KEY_PURPOSE: &[u8] = b"key of a file sold by my-shop v2";
/// Signed in front of the order by the secret of the lock, to show that the seller has it.
const PROOF_PURPOSE: &str = "I can open this file v2\n";
/// Signed in front of the whole offer by the key of the seller, to show whose it is.
const OFFER_PURPOSE: &[u8] = b"offer of my-shop v1\n";
const LOCK_SECRET: &str = "lock.secret";
const FOR_THE_BUYER: &str = "offer";
/// What the seller asks for, in one line, then the whole order with the SHA-256 of the file.
const MOST_PRICE_BYTES: usize = 1_000;
const MOST_ORDER_BYTES: usize = 1_200;

/// What the buyer receives: the file, that nobody opens without the secret of `lock`, and the order to sign for it.
pub struct Offer {
    encrypted: PathBuf,
    /// What the seller asks for, then the file that it pays for.
    pub order: String,
    lock: PublicKey,
    /// What the seller signed, and the file of the signature.
    signed: Vec<u8>,
    signature: PathBuf,
}

impl Offer {
    /// Somebody on the way may put their own offer in the place of this one, with the same words and another file: the buyer would pay the seller,
    /// and get what the stranger sends.
    pub fn check_seller(&self, seller: &PublicKey) -> Result<(), String> {
        let theirs = "this offer is not signed by this seller: somebody may have put another one in its place";
        check(seller, &self.signed, &self.signature).map_err(|_| theirs.to_owned())
    }
}

/// 1. The seller encrypts the file, and writes the order that they want signed.
///
/// `folder` is the seller's own: it has the secret that opens the file. This gives the folder inside it that goes to the buyer: send that one, and nothing else.
pub fn make_offer(
    seller: &SecretKey,
    file: &Path,
    price: &str,
    folder: &Path,
) -> Result<PathBuf, Box<dyn Error>> {
    if price.len() > MOST_PRICE_BYTES {
        return Err(format!("the order has {MOST_PRICE_BYTES} bytes at most").into());
    }
    if refuse_a_list(price).is_err() {
        return Err("the order is one line, `pay 5.00 to Ana` for example".into());
    }
    refuse_what_is_hidden(price)?;
    let mut content = Source::open(file)?;
    write_new_folder(folder, |folder| {
        // Drawn for this sale alone: cashing the order gives it to the buyer.
        let secret = random_key()?;
        write_secret_key(&folder.join(LOCK_SECRET), &secret)?;

        let offer = folder.join(FOR_THE_BUYER);
        fs::create_dir(&offer).map_err(|error| named(&offer, &error))?;
        let encrypted = offer.join("file.encrypted");
        let cipher = file_cipher(&secret)?;
        write_new(&encrypted, Readers::Everybody, |target| encrypt(&cipher, &mut content, target))
            .map_err(|error| content.failure_or(error))?;
        let order = order_for(price, &encrypted)?;
        let proof = sign(&secret, &proof_bytes(&order))?;
        let lock = [&secret.public_key().to_bytes()[..], &proof].concat();
        write_new(&offer.join("order"), Readers::Everybody, |file| {
            file.write_all(order.as_bytes())
        })?;
        write_new(&offer.join("lock"), Readers::Everybody, |file| file.write_all(&lock))?;
        let signature = sign(seller, &signed_by_the_seller(&lock, &order))?;
        Ok(write_signature(&offer.join("signature"), &signature)?)
    })?;
    let to_send = folder.join(FOR_THE_BUYER);
    read_offer(&to_send)?; // as the buyer will
    Ok(to_send)
}

/// 2. The buyer reads the offer. One that would leave them without the file is refused. `check_seller` says whose it is.
pub fn read_offer(folder: &Path) -> Result<Offer, Box<dyn Error>> {
    let lock_file = folder.join("lock");
    let lock_and_proof = read_small(&lock_file, PUBLIC_KEY_BYTES + SIGNATURE_BYTES)?;
    if lock_and_proof.len() != PUBLIC_KEY_BYTES + SIGNATURE_BYTES {
        return Err(named(&lock_file, &"this file has the wrong length").into());
    }
    let (lock, proof) = lock_and_proof.split_at(PUBLIC_KEY_BYTES);
    let lock = PublicKey::from_bytes(lock).map_err(|error| named(&lock_file, &error))?;
    let order_file = folder.join("order");
    let order = String::from_utf8(read_small(&order_file, MOST_ORDER_BYTES)?);
    let order = order.map_err(|_| named(&order_file, &"this is not an order"))?;
    lock.verify(&proof_bytes(&order), proof)
        .map_err(|_| "the seller does not show that they can open this file")?;

    let encrypted = folder.join("file.encrypted");
    let price = order.rsplit_once(", for the encrypted file ").map_or("", |(price, _)| price);
    if refuse_a_list(price).is_err() || order != order_for(price, &encrypted)? {
        return Err("this order is for another file".into());
    }
    refuse_what_is_hidden(&order)?;
    let signed = signed_by_the_seller(&lock_and_proof, &order);
    Ok(Offer { encrypted, order, lock, signed, signature: folder.join("signature") })
}

/// 3. The buyer promises to pay this price to this seller. It is no signature yet, and no bank takes it: only the secret of the lock makes one of it.
pub fn make_promise(
    buyer: &SecretKey,
    seller: &PublicKey,
    offer: &Offer,
    price: &str,
    promise: &Path,
) -> Result<(), Box<dyn Error>> {
    offer.check_seller(seller)?;
    // What the buyer agrees to, and not what the seller wrote.
    if offer.order != order_for(price, &offer.encrypted)? {
        return Err(format!("the seller asks for something else: {}", offer.order).into());
    }
    let promised = buyer.presign(&text_to_sign(&offer.order), &offer.lock, &fresh_bytes()?)?;
    let bytes = [&buyer.public_key().to_bytes()[..], &promised.to_bytes()].concat();
    write_new(promise, Readers::OwnerOnly, |file| writeln!(file, "{}", hex::encode(&bytes)))?;
    Ok(())
}

/// 4. The seller adds their secret, and has an ordinary signature of the buyer, for the bank.
///
/// `buyer` is the key that they gave, and that the bank knows: anybody makes a promise with a key drawn a moment ago, and opens the file for nothing once
/// it is cashed.
pub fn cash(
    buyer: &PublicKey,
    folder: &Path,
    promise: &Path,
    signed_order: &Path,
) -> Result<(), Box<dyn Error>> {
    let offer = read_offer(&folder.join(FOR_THE_BUYER))?;
    let secret = read_secret_key(&folder.join(LOCK_SECRET))?;
    let (signer, promised) = read_promise(promise)?;
    if signer != *buyer {
        let not_theirs = "this promise is not that of this buyer: nobody pays for it, and to cash it would give the file away";
        return Err(named(promise, &not_theirs).into());
    }
    let signature = promised
        .complete(buyer, &text_to_sign(&offer.order), &secret)
        .map_err(|error| named(promise, &error))?;
    write_signature(signed_order, &signature)?;
    Ok(())
}

/// 5. The buyer compares the promise and the signed order. The difference is the secret, and it opens the file.
pub fn open(
    offer: &Offer,
    promise: &Path,
    signed_order: &Path,
    file: &Path,
) -> Result<(), Box<dyn Error>> {
    let (_, promised) = read_promise(promise)?;
    let secret = promised.extract(&offer.lock, &read_signature(signed_order)?)?;
    let cipher = file_cipher(&secret)?;
    let mut encrypted = Source::open(&offer.encrypted)?;
    write_new(file, Readers::Everybody, |target| {
        decrypt(&cipher, &mut encrypted, target).map_err(|error| {
            let cheated = "the seller cheated: their secret does not open the file";
            if error.kind() == io::ErrorKind::InvalidData {
                io::Error::other(cheated)
            } else {
                error
            }
        })
    })
    .map_err(|error| encrypted.failure_or(error))?;
    Ok(())
}

/// The order names the encrypted file, so that it pays for no other.
fn order_for(price: &str, encrypted: &Path) -> Result<String, String> {
    let (_, sha256) = hash_of(encrypted)?;
    Ok(format!("{price}, for the encrypted file {}", hex::encode(&sha256)))
}

/// The key of the file is the SHA-256 of the secret. It encrypts this file alone.
fn file_cipher(secret: &SecretKey) -> Result<ChaCha20Poly1305, ComputationFault> {
    let mut bytes = [0; SECRET_KEY_BYTES];
    secret.write_to(&mut bytes)?;
    let mut hasher = Sha256::new();
    hasher.update(FILE_KEY_PURPOSE);
    hasher.update(&bytes);
    wipe(&mut bytes);
    Ok(ChaCha20Poly1305::new(&Key::from(hasher.finalize())))
}

/// The lock with its proof, then the order, that names the encrypted file.
pub fn signed_by_the_seller(lock_and_proof: &[u8], order: &str) -> Vec<u8> {
    [OFFER_PURPOSE, lock_and_proof, order.as_bytes()].concat()
}

fn proof_bytes(order: &str) -> Vec<u8> {
    [PROOF_PURPOSE, order].concat().into_bytes()
}

fn read_promise(path: &Path) -> Result<(PublicKey, PreSignature), Box<dyn Error>> {
    let bytes = bytes_of_digits(&read_small(path, MOST_BYTES_OF_A_LINE)?);
    // The signed order in its place would be refused for the first byte of a key: nobody would see that it is another file.
    let is_one = |bytes: &Vec<u8>| bytes.len() == PUBLIC_KEY_BYTES + PRE_SIGNATURE_BYTES;
    let bytes = bytes.filter(is_one).ok_or_else(|| named(path, &"this is not a promise"))?;
    let (buyer, promised) = bytes.split_at(PUBLIC_KEY_BYTES);
    let buyer = PublicKey::from_bytes(buyer).map_err(|error| named(path, &error))?;
    let promised = PreSignature::from_bytes(promised).map_err(|error| named(path, &error))?;
    // With it and the signed order, whoever has the offer opens the file.
    refuse_if_others_read(path, "promise")?;
    Ok((buyer, promised))
}
