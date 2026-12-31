//! A main key that stays in a safe, and says which key signs from day to day. When that one is lost or stolen, the main key names another.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;

use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::files::{Readers, named, open_lock, read_small, write_new};
use crate::kept::{keep_twice, read_kept};
use crate::keys::{PUBLIC_KEY_BYTES, SIGNATURE_BYTES};

/// Ties a signature to the certificates of this product. Write your own.
const CONTEXT: &[u8] = b"certificate of a key of my-product v1";
const CERTIFICATE: &str = "certificate";
const NUMBER_BYTES: usize = 4;
/// A product never goes back to a lower number, so one typed by mistake uses up all those before it. The products take more: raise this if you
/// ever get there.
const LARGEST_NUMBER: u32 = 1_000;
const CONTENT_BYTES: usize = NUMBER_BYTES + PUBLIC_KEY_BYTES;
const CERTIFICATE_BYTES: usize = CONTENT_BYTES + SIGNATURE_BYTES;

/// A key that the main one trusts. The higher its number, the newer it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingKey {
    pub number: u32,
    pub public_key: Vec<u8>,
}

/// The main key signs the number and the public key of a working one. Do it on a computer that has no network, then put the main key back in
/// its safe.
pub fn certify(
    main_key: &SecretKey,
    number: u32,
    working_public_key: &[u8; PUBLIC_KEY_BYTES],
    certificate: &Path,
) -> Result<(), Box<dyn Error>> {
    if number > LARGEST_NUMBER {
        let why = "after such a slip, no other key could follow";
        return Err(format!("key {number} is too far: {why}. Take {LARGEST_NUMBER} at most").into());
    }
    let mut content = number.to_be_bytes().to_vec();
    content.extend(working_public_key);
    content.extend(sign_stateless(&content, CONTEXT, main_key, None)?.as_bytes());
    write_new(certificate, Readers::Everybody, |file| io::Write::write_all(file, &content))?;
    Ok(())
}

/// The working key of a certificate, once the signature of the main key is good.
fn opened(main_public_key: &[u8], certificate: &[u8]) -> Result<WorkingKey, String> {
    let not_whole = "this is not a whole certificate";
    let (content, signature) = certificate.split_at_checked(CONTENT_BYTES).ok_or(not_whole)?;
    verify(content, signature, CONTEXT, main_public_key).map_err(|error| error.explanation())?;
    let (number, public_key) = content.split_first_chunk().ok_or(not_whole)?;
    Ok(WorkingKey { number: u32::from_be_bytes(*number), public_key: public_key.to_vec() })
}

/// What a product knows: the main public key, that never changes, and the certificate of the working key of today.
pub struct Product<'product> {
    pub main_public_key: &'product [u8],
    /// The folder where it keeps the certificate. Nobody else may write in it: an older certificate is good too, and whoever puts it back there
    /// brings the stolen key back.
    pub folder: &'product Path,
}

impl Product<'_> {
    /// Takes a new certificate, and trusts the key before it no more. That of today changes nothing: it comes with everything that you sign. An
    /// older one is refused: it could be that of a stolen key.
    pub fn accept(&self, certificate: &Path) -> Result<WorkingKey, Box<dyn Error>> {
        let bytes = read_small(certificate, CERTIFICATE_BYTES)?;
        let new = opened(self.main_public_key, &bytes).map_err(|why| named(certificate, &why))?;
        fs::create_dir_all(self.folder).map_err(|error| named(self.folder, &error))?;
        let lock_file = self.folder.join("lock");
        let lock = open_lock(&lock_file).map_err(|error| named(&lock_file, &error))?;
        lock.lock().map_err(|error| named(&lock_file, &error))?;
        let is_not_older = |trusted: &WorkingKey| *trusted != new && new.number <= trusted.number;
        if let Some(trusted) = self.trusted()?.filter(is_not_older) {
            let (new, trusted) = (new.number, trusted.number);
            let why = format!("key {new} is not newer than key {trusted}, trusted today");
            return Err(why.into());
        }
        keep_twice(&self.folder.join(CERTIFICATE), &bytes)?;
        Ok(new)
    }

    /// The working key of today. Give its public key to what checks your files. The certificate is checked each time: a key that the main one
    /// never named is not trusted, wherever it comes from.
    pub fn trusted(&self) -> Result<Option<WorkingKey>, String> {
        read_kept(&self.folder.join(CERTIFICATE), CERTIFICATE_BYTES, |certificate| {
            opened(self.main_public_key, certificate)
        })
    }
}
