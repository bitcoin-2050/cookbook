//! Serves the files of a folder over HTTP, compressed for the browsers that open zstd, and as they are for the others.
//!
//! `serve-pages <folder> [<address> [<name of your site>…]]`, then `curl -H "Accept-Encoding: zstd" http://127.0.0.1:8080/`. Each file is
//! compressed once, at the start; `/pages.json`, the list of them all, is made and compressed at each request.

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/accept.rs"]
mod accept;
#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
mod pages;
#[path = "../shared/web.rs"]
mod web;

use command::{run, say};
use pages::{Page, load};
use web::{Request, address_and_names, for_names, listen, serve, text_of};

const USAGE: &str = "usage: serve-pages <folder> [<address> [<name of your site>…]]";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let [folder, place @ ..] = arguments else {
            return Err(USAGE.into());
        };
        let (address, names) = address_and_names(place);
        let listener = listen(address)?;
        let pages = load(Path::new(folder))?;
        let plain_bytes: usize = pages.values().map(|page| page.plain.len()).sum();
        let sent_bytes: usize =
            pages.values().map(|page| page.packed.as_ref().unwrap_or(&page.plain).len()).sum();
        say(format!("files: {}, {plain_bytes} bytes, {sent_bytes} once packed", pages.len()));
        say(format!("http://{}/", listener.local_addr()?));
        serve(&listener, for_names(names, move |request| answer(request, &pages)))
    })
}

fn answer(request: Request<'_>, pages: &HashMap<String, Page>) -> io::Result<String> {
    let line = format!("{} {}", request.method, request.path);
    if !matches!(request.method.as_str(), "GET" | "HEAD") {
        request.answer("405 Method Not Allowed", &[("Allow", "GET, HEAD")], b"")?;
        return Ok(format!("{line}: 405"));
    }
    let made_now;
    let page = if request.path == "/pages.json" {
        made_now = Page::made_now("application/json", list_of(pages).into_bytes());
        Some(&made_now)
    } else {
        pages.get(&text_of(&request.path))
    };
    let Some(page) = page else {
        request.answer("404 Not Found", &[("Content-Type", "text/plain")], b"no such page\n")?;
        return Ok(format!("{line}: 404"));
    };
    let (headers, content) = page.for_browser(request.header("accept-encoding"));
    request.answer("200 OK", &headers, content)?;
    Ok(format!("{line}: {} bytes", content.len()))
}

/// Stands for what your program answers to one visitor.
fn list_of(pages: &HashMap<String, Page>) -> String {
    let mut lines: Vec<String> = pages
        .iter()
        .map(|(path, page)| format!(r#"{{"path":{path:?},"bytes":{}}}"#, page.plain.len()))
        .collect();
    lines.sort();
    format!("[{}]\n", lines.join(",\n"))
}

#[cfg(test)]
mod tests;
