use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_zstd::{DecoderLimits, decompress};

use super::*;
use test_folder::TestFolder;

#[path = "../shared/test_folder.rs"]
mod test_folder;

const PICTURE: [u8; 4] = [0x89, b'P', b'N', b'G'];

fn page() -> Vec<u8> {
    format!("<ul>{}</ul>", "<li>one more line of the page</li>".repeat(500)).into_bytes()
}

/// A site with a page, a picture and a folder, and what visitors must not see.
fn site(name: &str) -> (TestFolder, String) {
    let folder = TestFolder::new(name);
    folder.write("site/index.html", &page());
    folder.write("site/blog/été 2026.html", &page());
    folder.write("site/dot.png", &PICTURE);
    folder.write("site/LOGO.PNG", &PICTURE);
    folder.write("site/.env", b"PASSWORD=1234");
    folder.write("secret.txt", b"not in the site");
    let pages = load(&folder.join("site")).unwrap();
    let listener = listen(&["127.0.0.1:0".into()]).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let names = vec!["my-site.example".to_owned()];
    let for_us = for_names(names, move |request| answer(request, &pages));
    thread::spawn(move || serve(&listener, for_us));
    (folder, address)
}

/// The headers and the content that a browser gets.
fn ask(address: &str, first_line: &str, accept_encoding: &str) -> (String, Vec<u8>) {
    let mut browser = TcpStream::connect(address).unwrap();
    write!(browser, "{first_line} HTTP/1.1\r\nAccept-Encoding: {accept_encoding}\r\n\r\n").unwrap();
    let mut answered = Vec::new();
    browser.read_to_end(&mut answered).unwrap();
    let end = answered.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap();
    (String::from_utf8(answered[..end].to_vec()).unwrap(), answered[end + 4..].to_vec())
}

fn opened(packed: &[u8]) -> Vec<u8> {
    decompress(packed, &DecoderLimits::for_output(1 << 20), None).unwrap()
}

/// Visitors who say nothing, three times as many as there are places: those who give theirs hold no thread long before their time is over, on Windows too,
/// where closing a connection does not wake the thread that reads it.
#[test]
fn breaking_visitors_who_are_sent_away_hold_no_thread() {
    const PLACES: usize = 20;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    // A thread has this twice for as long as it runs: its own copy, and that of the function that it runs. The server has it once, and so has this test.
    let running = Arc::new(());
    let threads = || (Arc::strong_count(&running) - 2) / 2;
    let held = Arc::clone(&running);
    thread::spawn(move || {
        web::welcome(&listener, PLACES, move |visitor| {
            let until_the_end = Arc::clone(&held);
            web::Request::read(visitor).ok();
            drop(until_the_end);
        })
    });

    let silent = [(); 3 * PLACES].map(|()| TcpStream::connect(address).unwrap());
    let mut last = TcpStream::connect(address).unwrap();
    last.write_all(b"hello\r\n\r\n").unwrap();
    last.read_to_end(&mut Vec::new()).unwrap(); // it came after them all

    let started = Instant::now();
    while threads() > PLACES {
        assert!(started.elapsed() < web::PATIENCE / 2, "{} threads", threads());
        thread::sleep(Duration::from_millis(5));
    }
    drop(silent);
}

#[test]
fn passing_a_browser_that_opens_zstd_gets_a_small_page() {
    let (_folder, address) = site("pages-passing");
    for path in ["/", "/index.html", "/index.html?v=2", "/blog/%C3%A9t%C3%A9%202026.html"] {
        let (headers, body) = ask(&address, &format!("GET {path}"), "gzip, deflate, br, zstd");
        assert!(headers.contains("Content-Encoding: zstd"), "{path}: {headers}");
        assert!(headers.contains("Content-Type: text/html"), "{path}: {headers}");
        assert!(body.len() < page().len() / 50 && opened(&body) == page());
    }
}

/// An answer that did not exist before the request.
#[test]
fn passing_an_answer_made_now_is_small_too() {
    let (_folder, address) = site("pages-now");
    let (headers, body) = ask(&address, "GET /pages.json", "zstd");
    assert!(headers.contains("Content-Encoding: zstd"), "{headers}");
    let list = String::from_utf8(opened(&body)).unwrap();
    assert!(list.contains(r#"{"path":"/blog/été 2026.html","bytes":17009}"#), "{list}");
    assert!(!list.contains("env"), "{list}");
}

#[test]
fn breaking_what_is_not_a_page_of_the_site_is_not_given() {
    let (_folder, address) = site("pages-breaking");
    for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/.env", "/missing.html", "/blog", "", "%"]
    {
        let (headers, body) = ask(&address, &format!("GET {path}"), "zstd");
        assert!(headers.starts_with("HTTP/1.1 404 Not Found\r\n"), "{path}: {headers}");
        assert_eq!(body, b"no such page\n");
    }
    let (headers, _) = ask(&address, "DELETE /index.html", "zstd");
    assert!(headers.starts_with("HTTP/1.1 405 "), "{headers}");
}

#[cfg(unix)]
#[test]
fn breaking_a_link_does_not_show_the_rest_of_the_disk() {
    let folder = TestFolder::new("pages-link");
    folder.write("site/index.html", b"hello");
    let secret = folder.write("secret.txt", b"not in the site");
    std::os::unix::fs::symlink(secret, folder.join("site/shown.txt")).unwrap();
    let pages = load(&folder.join("site")).unwrap();
    let mut paths: Vec<&String> = pages.keys().collect();
    paths.sort();
    assert_eq!(paths, ["/", "/index.html"]);
}

/// The name of a hostile site is made to lead to 127.0.0.1, and its page, open in a browser of this machine, reads a site that is not published yet. The browser
/// says this name.
#[test]
fn breaking_a_site_whose_name_leads_here_reads_nothing() {
    let (_folder, address) = site("pages-hosts");
    let status_for = |path: &str, host: &str| {
        let (headers, body) =
            ask(&address, &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nX:"), "");
        let is_shown = body == page() || body.starts_with(b"[{");
        (headers.lines().next().unwrap_or_default().to_owned(), is_shown)
    };
    let refused = ("HTTP/1.1 421 Misdirected Request".to_owned(), false);
    for host in [
        "evil.example",
        "evil.example:8080",
        "127.0.0.1.evil.example",
        "localhost.evil.example",
        "my-site.example.evil.example",
        "my-site.example\r\nHost: evil.example",
    ] {
        for path in ["/", "/pages.json", "/missing.html"] {
            assert_eq!(status_for(path, host), refused, "{host}");
        }
    }
    let shown = ("HTTP/1.1 200 OK".to_owned(), true);
    for host in [
        "127.0.0.1",
        "127.0.0.1:8080",
        "localhost:8080",
        "LOCALHOST",
        "[::1]:8080",
        "192.168.1.5:8080",
        "my-site.example",
        "My-Site.example:443",
        "my-site.example.",
        "",
    ] {
        for path in ["/", "/pages.json"] {
            assert_eq!(status_for(path, host), shown, "{host}");
        }
    }
}

/// The address comes first, then the option, then the names: none of them is taken for another.
#[test]
fn derived_the_names_come_after_the_address_and_its_option() {
    let split = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        let (address, names) = address_and_names(&words);
        (address.len(), names)
    };
    assert_eq!(split(&[]), (0, vec![]));
    assert_eq!(split(&["127.0.0.1:8080"]), (1, vec![]));
    let ours = vec!["my-site.example".to_owned()];
    assert_eq!(split(&["127.0.0.1:8080", "my-site.example"]), (1, ours.clone()));
    assert_eq!(split(&["0.0.0.0:8080", "--open-to-the-network", "my-site.example"]), (2, ours));
}

#[test]
fn neutral_an_older_browser_gets_the_page_as_it_is() {
    let (_folder, address) = site("pages-neutral");
    for accept_encoding in ["gzip, br", "gzip, zstd;q=0", ""] {
        let (headers, body) = ask(&address, "GET /", accept_encoding);
        assert!(!headers.contains("Content-Encoding"), "{headers}");
        assert!(headers.contains("Vary: Accept-Encoding"), "{headers}");
        assert!(body == page());
    }
}

#[test]
fn derived_a_name_in_capitals_has_the_type_of_its_ending() {
    let (_folder, address) = site("pages-capitals");
    let (headers, _) = ask(&address, "GET /LOGO.PNG", "zstd");
    assert!(headers.contains("Content-Type: image/png"), "{headers}");
}

#[test]
fn inverse_a_picture_that_would_grow_is_sent_as_it_is() {
    let (_folder, address) = site("pages-inverse");
    let (headers, body) = ask(&address, "GET /dot.png", "zstd");
    assert!(headers.contains("Content-Type: image/png"), "{headers}");
    assert!(!headers.contains("Content-Encoding"), "{headers}");
    assert_eq!(body, PICTURE);
}

#[test]
fn derived_head_says_what_get_would_send() {
    let (_folder, address) = site("pages-head");
    let (headers, body) = ask(&address, "GET /", "zstd");
    assert_eq!(ask(&address, "HEAD /", "zstd"), (headers, Vec::new()));
    assert!(!body.is_empty());
}

#[test]
fn derived_no_page_asks_a_browser_for_more_than_8_mib() {
    // Larger than any window of the level.
    let page = Page::of_a_file("text/plain", vec![0; 20_000_000]).unwrap();
    let limits = DecoderLimits::new(8 << 20, 20_000_000);
    assert!(decompress(&page.packed.unwrap(), &limits, None).unwrap() == page.plain);
}
