//! Plays the videos that people sent, from any moment, though they are masked on the disk: a small web server that a browser can seek in.
//! Only who has a link sees one, until the hour that the link says.
//!
//! `serve-videos add <folder> <video>…`, then `serve-videos link <folder> <video> <hours>`, and `serve-videos serve <folder> [<address>]`.
//! `serve-videos find-key <folder> <video as it was>` finds a key that is lost.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::ExitCode;

#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key.rs"]
mod key;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod videos;
#[path = "../../zstd/shared/web.rs"]
mod web;

use command::{Outcome, for_each, run, say, tell};
use videos::{Refusal, Videos, find_key, part_of, seconds_now};
use web::{Request, listen, serve, text_of};

const USAGE: &str = "usage: serve-videos add <folder> <video>… | link <folder> <video> <hours> | serve <folder> [<address>] | find-key <folder> <video as it was>";
/// Not as a page: what a stranger sent would run in the browser of the others.
const NOT_A_VIDEO: &str = "application/octet-stream";
/// A year. A zero too many in a script would make a link that outlives the server.
const MOST_HOURS: u64 = 366 * 24;

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, folder, files @ ..] if action == "add" && !files.is_empty() => {
            let videos = Videos::open(Path::new(folder))?;
            for_each(files, |file| {
                let name = videos.add(Path::new(file))?;
                say(format!("{name} is in {}", Path::new(folder).display()));
                if content_type_of(&name) == NOT_A_VIDEO {
                    tell(format!(
                        "{name}: a browser saves this file, and does not play it. Make an MP4 of it first"
                    ));
                }
                Ok(())
            })
        }
        [action, folder, name, hours] if action == "link" => link(Path::new(folder), name, hours),
        [action, folder, address @ ..] if action == "serve" => {
            let listener = listen(address)?;
            let videos = Videos::open(Path::new(folder))?;
            say(format!("http://{}/", listener.local_addr()?));
            serve(&listener, move |request| answer(request, &videos))
        }
        [action, folder, original] if action == "find-key" => {
            let folder = Path::new(folder);
            find_key(folder, Path::new(original))?;
            say(format!("{} is back", folder.join(key::KEY_FILE).display()));
            Ok(())
        }
        _ => Err(USAGE.into()),
    })
}

fn link(folder: &Path, name: &OsString, hours: &OsString) -> Outcome {
    let until = seconds_now() + seconds_in(&hours.to_string_lossy())?;
    say(Videos::open(folder)?.link(&name.to_string_lossy(), until)?);
    Ok(())
}

fn seconds_in(hours: &str) -> Result<u64, String> {
    match hours.parse() {
        Ok(number @ 1..=MOST_HOURS) => Ok(number * 3_600),
        _ => Err(format!(
            "{hours}: give a number of hours, such as 48, and {MOST_HOURS} at most, a year"
        )),
    }
}

fn answer(request: Request<'_>, videos: &Videos) -> io::Result<String> {
    let name = text_of(request.path.trim_start_matches('/'));
    let line = format!("{} {}", request.method, request.path);
    let refused = |request: Request<'_>, status: &str| {
        request.answer(
            status,
            &[("Content-Type", "text/plain")],
            format!("{status}\n").as_bytes(),
        )?;
        Ok(format!("{line}: {status}"))
    };
    if !matches!(request.method.as_str(), "GET" | "HEAD") {
        return refused(request, "405 Method Not Allowed");
    }
    let (video, size) = match videos.of_link(&name, &request.query) {
        Ok(video) => video,
        Err(Refusal::NotOurs) => return refused(request, "403 Forbidden"),
        Err(Refusal::TooLate) => return refused(request, "410 Gone, this link is over"),
        Err(Refusal::Gone) => return refused(request, "404 Not Found"),
        Err(Refusal::NotNow(reason)) => {
            // The visitor may come again. The reason is for whoever keeps the server.
            let line = refused(request, "503 Service Unavailable")?;
            return Ok(format!("{line}, {reason}"));
        }
    };
    let Some(part) = part_of(request.header("range"), size) else {
        let all = format!("bytes */{size}");
        request.answer("416 Range Not Satisfiable", &[("Content-Range", &all)], b"")?;
        return Ok(format!("{line}: 416"));
    };

    let last = (part.start + part.length).saturating_sub(1);
    let place = format!("bytes {}-{last}/{size}", part.start);
    let mut headers = vec![
        ("Content-Type", content_type_of(&name)),
        ("Accept-Ranges", "bytes"),
        // The browser of one who has the link keeps the video, and no cache on the way.
        ("Cache-Control", "private"),
        ("X-Content-Type-Options", "nosniff"),
    ];
    if !part.is_whole {
        headers.push(("Content-Range", &place));
    }
    let status = if part.is_whole { "200 OK" } else { "206 Partial Content" };
    request.stream(status, &headers, part.length, videos.plain_from(video, part.start)?)?;
    Ok(format!("{line}: {} bytes from {}", part.length, part.start))
}

/// A camera writes `FILM.MP4`, and a telephone `IMG_1234.MOV`.
fn content_type_of(name: &str) -> &'static str {
    let ending = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    match ending.as_str() {
        // A MOV is built as an MP4, and some browsers only play it under this name.
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        _ => NOT_A_VIDEO,
    }
}

#[cfg(test)]
mod tests;
