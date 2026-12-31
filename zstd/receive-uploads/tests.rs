use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
#[cfg(unix)]
use std::process::Command;
use std::thread;

use bitcoin2050_zstd::stream::{encode_all, write::Encoder};
use bitcoin2050_zstd::{
    CompressionLevel, CompressionParameter, CompressionParameters, compress_with_parameters,
};

use super::*;
use receive::{BLOCK_BYTES, MAX_FILES, MAX_OPENED_BYTES, TIME_BETWEEN_COUNTS};
use shares::own_share_of;
use test_folder::{TestFolder, refusal};

#[path = "../shared/shares.rs"]
mod shares;
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[path = "../shared/web_tests.rs"]
mod web_tests;

/// A server on a folder and a port of its own, as the program starts it.
fn server_on(folder: &Path) -> String {
    let inbox = Inbox::open(folder).unwrap();
    let listener = listen(&["127.0.0.1:0".into()]).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || serve(&listener, move |request| answer(request, &inbox)));
    address
}

/// Sends a request, and gives back the first line of the answer and its text.
fn send(address: &str, request: &[u8]) -> (String, String) {
    let mut client = TcpStream::connect(address).unwrap();
    client.write_all(request).unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();
    let (headers, text) = answer.split_once("\r\n\r\n").unwrap();
    let status = headers.lines().next().unwrap().strip_prefix("HTTP/1.1 ").unwrap();
    (status.to_owned(), text.trim_end().to_owned())
}

/// The files that were kept, without the lock.
fn kept_in(folder: &TestFolder) -> Vec<String> {
    folder.names().into_iter().filter(|name| name != "lock").collect()
}

fn upload_of(file: &[u8]) -> Vec<u8> {
    let headers = format!("POST / HTTP/1.1\r\ncontent-length: {}\r\n\r\n", file.len());
    [headers.as_bytes(), file].concat()
}

fn packed(content: &[u8]) -> Vec<u8> {
    encode_all(content, CompressionLevel::DEFAULT).unwrap()
}

/// What `--long` and `--ultra -22` ask for: 128 MB of what came before.
fn looking_far_back() -> CompressionParameters {
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    parameters.set(CompressionParameter::WindowLog(Some(27))).unwrap();
    parameters
}

#[test]
fn passing_an_upload_is_kept_opened() {
    let folder = TestFolder::new("uploads-passing");
    let report = "day,orders\n2026-12-26,41\n".repeat(1_000);
    let (status, text) = send(&server_on(&folder), &upload_of(&packed(report.as_bytes())));
    let names = kept_in(&folder);
    assert_eq!((status, text), ("201 Created".into(), format!("25000 bytes are in {}", names[0])));
    assert_eq!(names.len(), 1);
    assert_eq!(fs::read(folder.join(&names[0])).unwrap(), report.as_bytes());
}

/// `curl -X POST -T -`, and any program that sends what it has not counted, was told that the length was missing.
#[test]
fn passing_an_upload_in_pieces_is_kept_too() {
    let folder = TestFolder::new("uploads-pieces");
    let address = server_on(&folder);
    let report = b"day,orders\n2026-12-26,41\n".repeat(1_000);
    let mut upload = b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    for piece in packed(&report).chunks(7) {
        upload.extend(format!("{:x}\r\n", piece.len()).bytes().chain(piece.iter().copied()));
        upload.extend(b"\r\n");
    }
    upload.extend(b"0\r\n\r\n");
    assert_eq!(send(&address, &upload).0, "201 Created");
    assert_eq!(fs::read(folder.join(&kept_in(&folder)[0])).unwrap(), report);
    // The limit is the same, though nobody has announced anything.
    let head = "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n";
    let too_long = format!("{head}{:x}\r\n", MAX_UPLOAD_BYTES + 1);
    let expected = "the file was not kept: send 20000000 bytes at most";
    let refused = ("413 Content Too Large".into(), expected.into());
    assert_eq!(send(&address, too_long.as_bytes()), refused);
}

#[test]
fn breaking_what_would_fill_the_disk_or_the_memory_is_refused() {
    let folder = TestFolder::new("uploads-breaking");
    let address = server_on(&folder);
    let too_large =
        ("413 Content Too Large".into(), "this file takes too much room once opened".into());
    let nothing = vec![0; usize::try_from(MAX_OPENED_BYTES).unwrap() + 1];
    let bomb = packed(&nothing);
    assert!(bomb.len() < 100_000);
    assert_eq!(send(&address, &upload_of(&bomb)), too_large);

    // A few bytes that ask their reader to hold 128 MB: fifty of them at once would fill the memory.
    let mut encoder = Encoder::with_parameters(Vec::new(), &looking_far_back());
    encoder.write_all(b"a small report").unwrap();
    encoder.flush().unwrap();
    let demanding = encoder.finish().unwrap();
    // It is not its size, and whoever sends it can do something about it.
    let needs_memory = "opening this file takes 128 MB of memory, and we give 8: compress it at level 19 or under, and without --long";
    let refused = ("413 Content Too Large".into(), needs_memory.into());
    assert_eq!(send(&address, &upload_of(&demanding)), refused);

    let long = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_UPLOAD_BYTES + 1);
    assert_eq!(send(&address, long.as_bytes()).1, "send 20000000 bytes at most");
    assert_eq!(folder.names(), ["lock"]);
}

/// A file that says this size, and takes no room.
fn make_large_file(folder: &TestFolder, bytes: u64) {
    let path = folder.join("report");
    let file = fs::File::create(&path).unwrap();
    // The other systems leave out what was never written by themselves. Windows must be asked, or it wants 10 GB of the disk.
    if cfg!(windows) {
        let mut fsutil = std::process::Command::new("fsutil");
        let marked = fsutil.args(["sparse", "setflag"]).arg(&path).output().unwrap();
        assert!(marked.status.success(), "{marked:?}");
    }
    file.set_len(bytes).unwrap();
}

/// The page said that every file made with `--long` is refused. One made from a file tells its size, and opening it takes no more memory than that.
#[test]
fn neutral_a_file_made_to_look_far_back_is_kept_up_to_8_mb() {
    let folder = TestFolder::new("uploads-far-back");
    let address = server_on(&folder);
    let sent = |bytes: usize| {
        let file = compress_with_parameters(&vec![b'7'; bytes], &looking_far_back());
        send(&address, &upload_of(&file))
    };
    assert_eq!(sent(3_000).0, "201 Created");
    assert_eq!(sent(8 << 20).0, "201 Created");
    let (status, why) = sent((8 << 20) + 1);
    assert_eq!(status, "413 Content Too Large");
    assert!(why.starts_with("opening this file takes 9 MB of memory, and we give 8:"), "{why}");
    let page = include_str!("../README.md");
    assert!(page.contains("`--long` is refused if it holds more than 8 MB once opened, or if it was made through a pipe"));
}

/// Without this, a hundred files that are each within the limits fill the disk together.
#[test]
fn breaking_the_files_together_do_not_fill_the_disk() {
    let folder = TestFolder::new("uploads-together");
    make_large_file(&folder, 10_000_000_000);
    let address = server_on(&folder);
    let (status, _) = send(&address, &upload_of(&packed(b"one more")));
    assert_eq!(status, "507 Insufficient Storage");
    // You move it elsewhere.
    fs::remove_file(folder.join("report")).unwrap();
    thread::sleep(TIME_BETWEEN_COUNTS);
    assert_eq!(send(&address, &upload_of(&packed(b"one more"))).0, "201 Created");
}

/// Five thousand files of one byte counted for five thousand bytes, and took twenty megabytes; empty ones counted for nothing, for ever.
#[test]
fn breaking_the_smallest_files_take_room_too() {
    let folder = TestFolder::new("uploads-smallest");
    // Room for three blocks more.
    make_large_file(&folder, (10_000_000_000 / BLOCK_BYTES - 3) * BLOCK_BYTES);
    let inbox = Inbox::open(&folder).unwrap();
    for content in [&b""[..], b"x", b""] {
        inbox.receive(packed(content).as_slice()).unwrap();
    }
    let refused = refusal(inbox.receive(packed(b"").as_slice()));
    assert_eq!(refused, "there is no room left, come back later");
}

#[test]
fn breaking_too_many_files_are_refused_whatever_their_size() {
    let folder = TestFolder::new("uploads-many");
    for number in 0..MAX_FILES - 1 {
        fs::File::create(folder.join(format!("upload-{number}"))).unwrap();
    }
    let inbox = Inbox::open(&folder).unwrap();
    inbox.receive(packed(b"the last one").as_slice()).unwrap();
    // One that does not come to its end gives its place back.
    let refused = refusal(inbox.receive(packed(b"one more").as_slice()));
    assert_eq!(refused, "there is no room left, come back later");
    fs::remove_file(folder.join("upload-0")).unwrap();
    thread::sleep(TIME_BETWEEN_COUNTS);
    let cut = &packed(b"a file cut on its way")[..12];
    for _ in 0..3 {
        assert!(refusal(inbox.receive(cut)).starts_with("this zstd file is not whole"));
    }
    inbox.receive(packed(b"there is room").as_slice()).unwrap();
}

/// Fifty visitors who announce 20 MB each and send a letter kept the room of 10 GB.
#[test]
fn breaking_what_is_announced_takes_no_room() {
    let Some(_) = own_share_of(1) else {
        return; // it was played by a program of its own, with a hundred files open
    };
    let folder = TestFolder::new("uploads-announced");
    let address = server_on(&folder);
    let announced = format!("POST / HTTP/1.1\r\nContent-Length: {MAX_UPLOAD_BYTES}\r\n\r\n(");
    let mut silent = Vec::new();
    for _ in 0..55 {
        let mut visitor = TcpStream::connect(&address).unwrap();
        visitor.write_all(announced.as_bytes()).unwrap();
        silent.push(visitor);
    }
    assert_eq!(send(&address, &upload_of(&packed(b"a true report"))).0, "201 Created");
}

/// The first files were read and moved elsewhere, and the server has started again: a second `upload-1` would write over the first.
#[test]
fn breaking_a_name_is_never_given_twice() {
    let folder = TestFolder::new("uploads-names");
    let mut given = std::collections::HashSet::new();
    for _ in 0..3 {
        let inbox = Inbox::open(&folder).unwrap();
        for _ in 0..3 {
            let (path, _) = inbox.receive(packed(b"a report").as_slice()).unwrap();
            fs::remove_file(&path).unwrap();
            assert!(given.insert(path.clone()), "{}", path.display());
        }
    }
}

/// Without this, what one upload may take is given to it even when the folder is nearly full.
#[test]
fn breaking_an_upload_that_fills_the_folder_is_stopped_on_its_way() {
    let folder = TestFolder::new("uploads-full");
    make_large_file(&folder, 9_999_000_000);
    let address = server_on(&folder);
    let two_megabytes = packed(&vec![b'x'; 2_000_000]);
    assert_eq!(send(&address, &upload_of(&two_megabytes)).0, "507 Insufficient Storage");
    assert_eq!(kept_in(&folder), ["report"]);
    // There is room for a smaller one.
    assert_eq!(send(&address, &upload_of(&packed(b"small"))).0, "201 Created");
}

#[test]
fn neutral_what_was_kept_before_a_restart_is_still_there() {
    let folder = TestFolder::new("uploads-neutral");
    let first = Inbox::open(&folder).unwrap();
    let (path, _) = first.receive(packed(b"the first").as_slice()).unwrap();
    let busy = format!("{}: another program is at work here", folder.join("lock").display());
    assert_eq!(refusal(Inbox::open(&folder)), busy);
    drop(first);

    let address = server_on(&folder);
    assert!(send(&address, &upload_of(b"plain text")).1 == "this is not a zstd file");
    send(&address, &upload_of(&packed(b"after a restart")));
    assert_eq!(fs::read(path).unwrap(), b"the first");
    assert_eq!(kept_in(&folder).len(), 2);
}

/// The page said `mv inbox/upload-* read/`: that took the file that was arriving too, the visitor had an error, and half of it was among those to read.
#[cfg(unix)]
#[test]
fn derived_what_the_page_moves_away_is_whole() {
    let page = include_str!("../README.md");
    let (_, gesture) = page.split_once("move what you have read elsewhere, `").unwrap();
    let (gesture, _) = gesture.split_once('`').unwrap();
    let folder = TestFolder::new("uploads-moved");
    let whole = "upload-2026-12-27-101502-5f3a9c0e7b21d846";
    let arriving = "upload-2026-12-27-101503-0c2e4a6f8b1d3f57.0f3c5a7e9b1d2468.unfinished";
    for name in [whole, arriving, "lock"] {
        folder.write(&format!("inbox/{name}"), b"");
    }
    fs::create_dir(folder.join("read")).unwrap();
    let moved = Command::new("sh").args(["-c", gesture]).current_dir(&*folder).status();
    assert!(moved.unwrap().success());
    let names = |part: &str| {
        let entries = fs::read_dir(folder.join(part)).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    assert_eq!(names("read"), [whole]);
    assert_eq!(names("inbox"), ["lock", arriving]);
}

#[test]
fn inverse_a_file_cut_on_the_way_is_not_kept() {
    let folder = TestFolder::new("uploads-inverse");
    let address = server_on(&folder);
    let whole = packed(&b"day,orders\n".repeat(1_000));
    // The file itself is cut, then the connection.
    let (status, text) = send(&address, &upload_of(&whole[..whole.len() - 1]));
    assert_eq!(status, "400 Bad Request");
    assert!(text.starts_with("this zstd file is not whole: the input is cut"), "{text}");
    let upload = upload_of(&whole);
    let (status, text) = send(&address, &upload[..upload.len() - 1]);
    assert_eq!(text, "the file was not kept: the end of the file did not come");
    // Theirs, and not a fault of the server.
    assert_eq!(status, "400 Bad Request");
    assert_eq!(folder.names(), ["lock"]);
}

#[test]
fn derived_a_request_that_sends_no_file_is_told_so() {
    let folder = TestFolder::new("uploads-derived");
    let address = server_on(&folder);
    assert_eq!(send(&address, b"POST / HTTP/1.1\r\n\r\n").1, "the length of the file is missing");
    assert_eq!(send(&address, b"GET / HTTP/1.1\r\n\r\n").0, "405 Method Not Allowed");
}

/// `curl -T` alone sends a `PUT`, that the server does not take.
#[test]
fn derived_the_page_sends_in_pieces_with_a_request_that_is_taken() {
    let folder = TestFolder::new("uploads-put");
    let put = b"PUT / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";
    let refused = ("405 Method Not Allowed".into(), "send a file with POST".into());
    assert_eq!(send(&server_on(&folder), put), refused);
    let in_pieces = include_str!("../README.md").split('`').filter(|code| code.contains(" -T "));
    assert_eq!(in_pieces.collect::<Vec<_>>(), ["curl -X POST -T -"]);
}
