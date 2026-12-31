use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use join::{Originals, join};
use test_folder::{TestFolder, refusal};
use videos::Part;

#[path = "../join-folders/join.rs"]
mod join;
#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

const TOMORROW: u64 = 24 * 3_600;

/// A folder with a masked video, and the server in front of it.
struct Cinema {
    folder: TestFolder,
    address: String,
}

impl Cinema {
    fn new(name: &str) -> Self {
        let folder = TestFolder::new(name);
        let video = folder.write("holidays.mp4", &video());
        let videos = Videos::open(&folder.join("masked")).unwrap();
        videos.add(&video).unwrap();
        let listener = listen(&["127.0.0.1:0".into()]).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        thread::spawn(move || serve(&listener, move |request| answer(request, &videos)));
        Self { folder, address }
    }

    fn masked(&self) -> PathBuf {
        self.folder.join("masked")
    }

    fn link_until(&self, until: u64) -> String {
        Videos::open(&self.masked()).unwrap().link("holidays.mp4", until).unwrap()
    }

    /// Asks as a browser does, and gives the headers and the bytes of the answer.
    fn ask(&self, first_line: &str, range: &str) -> (String, Vec<u8>) {
        let mut browser = TcpStream::connect(&self.address).unwrap();
        write!(browser, "{first_line} HTTP/1.1\r\nHost: test\r\nrange: {range}\r\n\r\n").unwrap();
        let mut answer = Vec::new();
        browser.read_to_end(&mut answer).unwrap();
        let end = answer.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap();
        let headers = String::from_utf8(answer[..end].to_vec()).unwrap();
        (headers, answer.split_off(end + 4))
    }

    fn status(&self, address: &str) -> String {
        let (headers, _) = self.ask(&format!("GET {address}"), "");
        headers.lines().next().unwrap().trim_start_matches("HTTP/1.1 ").to_owned()
    }
}

fn video() -> Vec<u8> {
    (0..60_000_u32).flat_map(u32::to_le_bytes).collect()
}

#[test]
fn passing_a_browser_starts_at_any_moment() {
    let cinema = Cinema::new("videos-passing");
    let link = cinema.link_until(seconds_now() + TOMORROW);
    for start in [1_usize, 7, 8, 100_003, 239_999] {
        let (headers, bytes) = cinema.ask(&format!("GET {link}"), &format!("bytes={start}-"));
        assert!(headers.starts_with("HTTP/1.1 206 Partial Content\r\n"), "{headers}");
        assert!(headers.contains(&format!("Content-Range: bytes {start}-239999/240000")));
        assert!(bytes == video()[start..], "from {start}");
    }
    // A player adds what it likes behind the link.
    assert_eq!(cinema.status(&format!("{link}&t=30")), "200 OK");
}

/// All that somebody without a link can try, or somebody whose link is over.
#[test]
fn breaking_only_a_link_of_ours_opens_a_video() {
    let cinema = Cinema::new("videos-links");
    fs::copy(cinema.masked().join("holidays.mp4"), cinema.masked().join("wedding.mp4")).unwrap();
    let until = seconds_now() + TOMORROW;
    let link = cinema.link_until(until);
    let other_seal = if link.ends_with('0') { "1" } else { "0" };
    for false_link in [
        "/holidays.mp4".to_owned(),
        format!("/holidays.mp4?until={until}"),
        format!("/holidays.mp4?until={until}&seal="),
        link.replace("holidays", "wedding"),
        link.replace(&until.to_string(), &(until + 1).to_string()),
        format!("{}{other_seal}", &link[..link.len() - 1]),
    ] {
        assert_eq!(cinema.status(&false_link), "403 Forbidden", "{false_link}");
    }
    let over = cinema.link_until(seconds_now() - 1);
    assert_eq!(cinema.status(&over), "410 Gone, this link is over");
    let other_hour = over.replace("until=", "until=9");
    assert_eq!(cinema.status(&other_hour), "403 Forbidden");
}

/// `/../pipe.mp4` was opened before its name was looked at, and a pipe keeps for ever who opens it.
#[test]
fn breaking_what_is_not_a_video_of_the_folder_is_not_touched() {
    let cinema = Cinema::new("videos-breaking");
    let videos = Videos::open(&cinema.masked()).unwrap();
    let still_coming = "a.mp4.0123456789abcdef.unfinished";
    for name in ["xor.dat", "links.secret", "../holidays.mp4", ".hidden.mp4", "", still_coming] {
        assert!(refusal(videos.link(name, 1)).ends_with("no such video"), "{name}");
        assert_eq!(cinema.status(&format!("/{name}?until=1&seal=00")), "403 Forbidden", "{name}");
    }
    let link = cinema.link_until(seconds_now() + TOMORROW);
    let (headers, _) = cinema.ask(&format!("GET {link}"), "bytes=240000-");
    assert!(headers.starts_with("HTTP/1.1 416 "), "{headers}");
    assert!(headers.contains("Content-Range: bytes */240000"), "{headers}");
    let (headers, _) = cinema.ask(&format!("DELETE {link}"), "");
    assert!(headers.starts_with("HTTP/1.1 405 "), "{headers}");
}

/// A browser knows a film by the end of its name, and so do we.
#[test]
fn breaking_a_name_that_no_link_could_have_is_told_with_what_to_do() {
    let cinema = Cinema::new("videos-endings");
    let videos = Videos::open(&cinema.masked()).unwrap();
    for (name, words) in [
        ("lesson", "give its name an ending, as in lesson.mp4"),
        (".hidden.mp4", "a video cannot have this name here: give it another one"),
        ("xor.dat.mp4", "a video cannot have this name here: give it another one"),
    ] {
        let film = cinema.folder.write(name, b"a film");
        assert_eq!(refusal(videos.add(&film)), format!("{}: {words}", film.display()));
    }
}

#[test]
fn breaking_a_lost_key_is_never_replaced() {
    let cinema = Cinema::new("videos-key");
    let key = cinema.masked().join("xor.dat");
    fs::remove_file(&key).unwrap();
    let expected = format!("{0} is gone: copy {0}.copy in its place", key.display());
    assert_eq!(refusal(Videos::open(&cinema.masked()).map(|_| ())), expected);
    assert!(!key.exists());
}

/// One bit of the key had changed: each film was noise, and was served as a good one.
#[test]
fn breaking_a_key_that_the_disk_changed_serves_no_film() {
    let cinema = Cinema::new("videos-bit");
    let (key, film) = (cinema.masked().join("xor.dat"), cinema.folder.join("holidays.mp4"));
    let good = fs::read(&key).unwrap();
    fs::write(&key, [&good[..7], &[!good[7]]].concat()).unwrap();
    let refused = refusal(Videos::open(&cinema.masked()).map(|_| ()));
    assert!(refused.contains("are not the same any more: the disk has changed one"), "{refused}");
    let said = refusal(find_key(&cinema.masked(), &film));
    assert_eq!(
        said,
        format!(
            "{0} was changed by the disk, and its copy is good: copy {0}.copy in its place",
            key.display()
        )
    );
    // It is the copy that has changed: the key is said to be good, and has a good copy again.
    fs::write(&key, &good).unwrap();
    fs::write(cinema.masked().join("xor.dat.copy"), [7; 8]).unwrap();
    refusal(Videos::open(&cinema.masked()).map(|_| ()));
    assert!(refusal(find_key(&cinema.masked(), &film)).ends_with("nothing is lost"));
    Videos::open(&cinema.masked()).unwrap();
}

/// The teacher still has the film.
#[test]
fn passing_a_lost_key_is_found_with_one_of_the_films() {
    let cinema = Cinema::new("videos-find");
    let key_path = cinema.masked().join("xor.dat");
    let key = fs::read(&key_path).unwrap();
    fs::remove_file(&key_path).unwrap();
    let other = cinema.folder.write("other/holidays.mp4", b"another film of the same name");
    let words = format!(
        "{} was not made from {}",
        cinema.masked().join("holidays.mp4").display(),
        other.display()
    );
    assert_eq!(refusal(find_key(&cinema.masked(), &other)), words);
    find_key(&cinema.masked(), &cinema.folder.join("holidays.mp4")).unwrap();
    assert_eq!(fs::read(&key_path).unwrap(), key);
}

/// `join-folders` gives a new key to the films, and the secret of the links lies among them.
#[test]
fn neutral_the_links_still_open_after_the_folder_took_a_new_key() {
    let cinema = Cinema::new("videos-new-key");
    let link = cinema.link_until(seconds_now() + TOMORROW);
    let new_folder = cinema.folder.join("new");
    let joined = join(&cinema.masked(), &new_folder, Originals::Keep).unwrap();
    assert_eq!((joined.copied, joined.left_out), (2, vec![]));
    let videos = Videos::open(&new_folder).unwrap();
    let (video, size) = videos.of_link("holidays.mp4", link.split_once('?').unwrap().1).unwrap();
    let mut plain = Vec::new();
    videos.plain_from(video, 0).unwrap().read_to_end(&mut plain).unwrap();
    assert!(plain == self::video() && size == 240_000);
}

/// The first film is there, and the copy of the second one was cut.
#[test]
fn derived_what_a_crash_cut_goes_away_at_the_next_start() {
    let cinema = Cinema::new("videos-crash");
    let cut = cinema.folder.write("masked/film.mp4.0123456789abcdef.unfinished", &video());
    Videos::open(&cinema.masked()).unwrap();
    assert!(!cut.exists() && cinema.masked().join("holidays.mp4").exists());
}

/// Cameras write `.MP4`, and telephones `.MOV`: as unknown files, the browser saved them.
#[test]
fn derived_a_film_of_a_camera_or_a_telephone_is_told_to_be_one() {
    let cinema = Cinema::new("videos-types");
    let videos = Videos::open(&cinema.masked()).unwrap();
    for (name, expected) in [
        ("FILM.MP4", "video/mp4"),
        ("IMG_1234.MOV", "video/mp4"),
        ("lesson.m4v", "video/mp4"),
        ("lesson.WebM", "video/webm"),
        ("lesson.Mp3", "audio/mpeg"),
        ("lesson.m4a", "audio/mp4"),
        ("page.html", "application/octet-stream"),
        ("a.mp4.exe", "application/octet-stream"),
    ] {
        videos.add(&cinema.folder.write(name, b"some bytes")).unwrap();
        let link = videos.link(name, seconds_now() + TOMORROW).unwrap();
        let (headers, _) = cinema.ask(&format!("GET {link}"), "");
        assert!(
            headers.contains(&format!("\r\nContent-Type: {expected}\r\n")),
            "{name}: {headers}"
        );
    }
}

/// Two films that have the same name, sent at the same moment.
#[test]
fn neutral_a_video_is_never_mixed_with_another_nor_replaced() {
    let folder = TestFolder::new("videos-neutral");
    let films = [vec![1; 5_000_000], vec![2; 5_000_000]];
    let videos = Videos::open(&folder.join("masked")).unwrap();
    let outcomes: Vec<bool> = thread::scope(|scope| {
        let senders: Vec<_> = (0..2)
            .map(|number| {
                let film = folder.write(&format!("{number}/film.mp4"), &films[number]);
                let videos = &videos;
                scope.spawn(move || videos.add(&film).is_ok())
            })
            .collect();
        senders.into_iter().map(|sender| sender.join().unwrap()).collect()
    });
    assert!(outcomes[0] != outcomes[1], "{outcomes:?}");
    let (video, _) = videos.of_link("film.mp4", link_query(&videos, "film.mp4").as_str()).unwrap();
    let mut plain = Vec::new();
    videos.plain_from(video, 0).unwrap().read_to_end(&mut plain).unwrap();
    assert!(plain == films[usize::from(outcomes[1])]);
}

fn link_query(videos: &Videos, name: &str) -> String {
    let link = videos.link(name, seconds_now() + TOMORROW).unwrap();
    link.split_once('?').unwrap().1.to_owned()
}

#[test]
fn inverse_the_parts_put_together_are_the_video() {
    let cinema = Cinema::new("videos-inverse");
    assert!(fs::read(cinema.masked().join("holidays.mp4")).unwrap() != video());
    let link = cinema.link_until(seconds_now() + TOMORROW);
    let mut together = Vec::new();
    for start in (0..240_000).step_by(70_001) {
        let range = format!("bytes={start}-{}", start + 70_000);
        together.extend(cinema.ask(&format!("GET {link}"), &range).1);
    }
    assert!(together == video());
}

#[test]
fn derived_a_name_in_any_language_has_a_link_that_works() {
    let cinema = Cinema::new("videos-names");
    let film = cinema.folder.write("été à la mer.mp4", b"waves");
    let videos = Videos::open(&cinema.masked()).unwrap();
    videos.add(&film).unwrap();
    let link = videos.link("été à la mer.mp4", seconds_now() + TOMORROW).unwrap();
    assert!(link.starts_with("/%C3%A9t%C3%A9%20%C3%A0%20la%20mer.mp4?until="), "{link}");
    assert_eq!(cinema.ask(&format!("GET {link}"), "").1, b"waves");
}

#[test]
fn derived_head_sends_no_film() {
    let cinema = Cinema::new("videos-head");
    let link = cinema.link_until(seconds_now() + TOMORROW);
    let start = Instant::now();
    let (headers, bytes) = cinema.ask(&format!("HEAD {link}"), "");
    assert!(headers.contains("Content-Length: 240000") && bytes.is_empty(), "{headers}");
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn derived_a_range_is_read_as_the_specification_says() {
    let part = |start, length| Some(Part { start, length, is_whole: false });
    let whole = Some(Part { start: 0, length: 1_000, is_whole: true });
    for (range, expected) in [
        ("bytes=0-0", part(0, 1)),
        ("bytes=500-999", part(500, 500)),
        ("bytes=500-9999999", part(500, 500)),
        ("bytes=0-18446744073709551615", part(0, 1_000)),
        ("bytes=-300", part(700, 300)),
        ("bytes=-5000", part(0, 1_000)),
        ("bytes=-0", None),
        ("bytes=1000-", None),
        ("bytes=9-5", whole),
        ("bytes=0-1,5-6", whole),
        ("lines=1-2", whole),
        ("", whole),
    ] {
        assert_eq!(part_of(range, 1_000), expected, "{range}");
    }
}

/// The film is there, and closed to the server, or too many files are open: "404 Not Found" told the visitor that nothing was, and nobody else the reason.
#[cfg(unix)]
#[test]
fn breaking_a_film_that_does_not_open_is_not_said_to_be_gone() {
    use std::os::unix::fs::PermissionsExt;
    let cinema = Cinema::new("videos-closed");
    let link = cinema.link_until(seconds_now() + TOMORROW);
    let film = cinema.masked().join("holidays.mp4");
    let rights = |mode| fs::set_permissions(&film, fs::Permissions::from_mode(mode)).unwrap();
    rights(0o000);
    let videos = Videos::open(&cinema.masked()).unwrap();
    let opened = videos.of_link("holidays.mp4", link.split_once('?').unwrap().1);
    let status = cinema.status(&link);
    rights(0o600);
    let words = format!("{}: Permission denied (os error 13)", film.display());
    assert_eq!(opened.map(|_| ()), Err(Refusal::NotNow(words)));
    assert_eq!(status, "503 Service Unavailable");
    assert_eq!(cinema.status(&link), "200 OK");
    fs::remove_file(&film).unwrap();
    assert_eq!(cinema.status(&link), "404 Not Found");
}

#[test]
fn breaking_a_link_that_would_never_end_is_not_made() {
    let refused = |hours: &str| {
        format!("{hours}: give a number of hours, such as 48, and 8784 at most, a year")
    };
    for hours in ["99999999999999", "8785", "0", "-1", "two", ""] {
        assert_eq!(seconds_in(hours), Err(refused(hours)));
    }
    assert_eq!(seconds_in("8784"), Ok(366 * 24 * 3_600));
}
