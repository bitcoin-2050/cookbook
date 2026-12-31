//! A folder with a key, for the demonstrations and the tests of the programs that sign pages.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::path::PathBuf;

use bitcoin2050_shrincs::SecretKey;

use crate::keys::{PUBLIC_KEY_BYTES, make_keys, read_secret_key, structure_of_keys};
use crate::signed_pages::page_file;
use crate::stage::Stage;

pub struct Workshop {
    pub stage: Stage,
    pub key: SecretKey,
}

impl Workshop {
    pub fn open(program: &str) -> Result<Self, String> {
        let stage = Stage::new(program)?;
        let secret = stage.at("own.secret");
        make_keys(&secret, &stage.at("own.public")).map_err(|error| error.to_string())?;
        let structure = structure_of_keys().map_err(|error| error.to_string())?;
        let key = read_secret_key(&secret, structure)?;
        Ok(Self { stage, key })
    }

    pub fn public_key(&self) -> [u8; PUBLIC_KEY_BYTES] {
        self.key.public_key().to_bytes()
    }

    /// A copy of these pages of a binder, for somebody who wants to change them.
    pub fn copy_pages(
        &self,
        from: &str,
        to: &str,
        pages: impl Iterator<Item = u64>,
    ) -> Result<PathBuf, String> {
        let (from, to) = (self.stage.at(from), self.stage.at(to));
        fs::create_dir_all(&to).map_err(|error| error.to_string())?;
        for page in pages {
            let copied = fs::copy(page_file(&from, page), page_file(&to, page));
            copied.map_err(|error| error.to_string())?;
        }
        Ok(to)
    }
}
