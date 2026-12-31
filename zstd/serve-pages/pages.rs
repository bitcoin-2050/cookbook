//! The pages of a site, each compressed once, and the one that each browser gets.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use bitcoin2050_zstd::{CompressionLevel, EncoderOptions, compress};

use crate::accept::accepts_zstd;
use crate::new_file::named;

/// Slow to write and as fast to open: right for a file sent a thousand times. Not above 19: a browser refuses a window
/// of more than 8 MB (RFC 9659).
pub const PAGE_LEVEL: i32 = 19;

pub struct Page {
    pub content_type: &'static str,
    pub plain: Vec<u8>,
    /// Only when it is smaller: a picture is compressed already.
    pub packed: Option<Vec<u8>>,
}

impl Page {
    /// For a file, at `PAGE_LEVEL`.
    pub fn of_a_file(content_type: &'static str, plain: Vec<u8>) -> io::Result<Self> {
        let level = CompressionLevel::new(PAGE_LEVEL).map_err(io::Error::other)?;
        Ok(Self::packed_at(level, content_type, plain))
    }

    /// For an answer that you make for one visitor: level 3 takes a few microseconds for each kilobyte.
    pub fn made_now(content_type: &'static str, plain: Vec<u8>) -> Self {
        Self::packed_at(CompressionLevel::DEFAULT, content_type, plain)
    }

    fn packed_at(level: CompressionLevel, content_type: &'static str, plain: Vec<u8>) -> Self {
        let packed = compress(&plain, &EncoderOptions::new(level));
        let packed = (packed.len() < plain.len()).then_some(packed);
        Self { content_type, plain, packed }
    }

    /// The headers and the content, for a browser that says this in `Accept-Encoding`.
    pub fn for_browser(&self, accept_encoding: &str) -> (Vec<(&'static str, &'static str)>, &[u8]) {
        let mut headers = vec![
            ("Content-Type", self.content_type),
            // A cache between us keeps both forms, and does not give one browser that of another.
            ("Vary", "Accept-Encoding"),
            // The browser takes the type that we say, and does not guess another one.
            ("X-Content-Type-Options", "nosniff"),
        ];
        match self.packed.as_ref().filter(|_| accepts_zstd(accept_encoding)) {
            Some(packed) => {
                headers.push(("Content-Encoding", "zstd"));
                (headers, packed)
            }
            None => (headers, &self.plain),
        }
    }
}

/// Every file of the folder, by the path that a browser asks: `/`, `/blog/first.html`. Run it again when the site changes.
pub fn load(folder: &Path) -> io::Result<HashMap<String, Page>> {
    let mut pages = HashMap::new();
    add_pages_of(folder, "/", &mut pages)?;
    Ok(pages)
}

fn add_pages_of(folder: &Path, start: &str, pages: &mut HashMap<String, Page>) -> io::Result<()> {
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let entry = entry.map_err(|error| named(folder, &error))?;
        let (path, kind) = (entry.path(), entry.file_type()?);
        let name = entry.file_name().to_string_lossy().into_owned();
        // `.git` and `.env` are not for visitors, nor is what a link shows of the rest of the disk.
        if name.starts_with('.') || kind.is_symlink() {
            continue;
        }
        let address = format!("{start}{name}");
        if kind.is_dir() {
            add_pages_of(&path, &format!("{address}/"), pages)?;
        } else if kind.is_file() {
            let plain = fs::read(&path).map_err(|error| named(&path, &error))?;
            if name == "index.html" {
                pages.insert(
                    start.to_owned(),
                    Page::of_a_file(content_type_of(&name), plain.clone())?,
                );
            }
            pages.insert(address, Page::of_a_file(content_type_of(&name), plain)?);
        }
    }
    Ok(())
}

/// `LOGO.PNG`, from a camera or from Windows, is a picture too.
fn content_type_of(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase());
    match ending.as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("txt" | "log") => "text/plain; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("xml") => "application/xml",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}
