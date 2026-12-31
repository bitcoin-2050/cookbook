//! Tell the other sites at once, and prove later which frame showed it.
//!
//! `night-alerts try <folder of frames>`: a telescope, a partner site, and somebody on the way who tries everything
//! `night-alerts new-keys <name>`: once for each site, for the calls
//! `night-alerts new-seal-key <secret> <public>`: once for the observatory, for the signature of each night
//! `night-alerts listen <address> <secret key> <folder of public keys> <folder for the alerts>`: at the partner site
//! `night-alerts alert <address> <secret key> <public key of the site> <frame> <right ascension> <declination>`: at the telescope
//! `night-alerts seal <folder of frames> <seal secret> <label> <signed night>`: in the morning
//! `night-alerts prove <folder of frames> <signed night> <frame> <proof>`: for whoever asks
//! `night-alerts check <seal public> <proof> <alert> <frame>`: anywhere, years later

use std::fs::File;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_primitives::hex;
use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../together/safe-backup/keys.rs"]
mod keys;
mod night;
#[path = "../../private-line/shared/on_screen.rs"]
mod on_screen;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
#[cfg(test)]
mod tests;
use counted::counted;

use command::{Outcome, run, say};
use files::{Readers, read_small, refuse_if_there, write_new};
use keys::{make_key, read_secret_key};
use night::{Alert, FrameProof, Night, PURPOSE, SignedNight, hear_alert, send_alert};
use on_screen::on_screen;

const USAGE: &str = "usage: night-alerts try <folder of frames> | new-keys <name> | new-seal-key <secret> <public>
       night-alerts listen <address> <secret key> <folder of public keys> <folder for the alerts>
       night-alerts alert <address> <secret key> <public key of the site> <frame> <right ascension> <declination>
       night-alerts seal <folder of frames> <seal secret> <label> <signed night>
       night-alerts prove <folder of frames> <signed night> <frame> <proof>
       night-alerts check <seal public> <proof> <alert> <frame>";
/// An alert, a proof and a signed night are small: a file of gigabytes in their place does not fill the memory.
const MOST_FILE_BYTES: usize = 1 << 20;
const MICRODEGREES_IN_A_DEGREE: f64 = 1_000_000.0;

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let words: Vec<String> =
            arguments.iter().map(|word| word.to_string_lossy().into_owned()).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["try", frames] => demonstration::run(Path::new(frames))?.iter().for_each(say),
            ["new-keys", name] => {
                let site = new_key_files(name)?;
                say(format!("{name}.secret: keep it here"));
                say(format!("{name}.public: for the other end, {}", fingerprint(&site.key)));
            }
            ["new-seal-key", secret, public] => {
                make_key(Path::new(secret), Path::new(public))?;
                say(format!("{secret}: keep it on the computer that signs, and nowhere else"));
                say(format!("{public}: publish it, and give it with each proof"));
            }
            ["listen", address, secret, people, alerts] => {
                listen(address, secret, people, Path::new(alerts))?;
            }
            ["alert", address, secret, site, frame, right_ascension, declination] => {
                let position = (microdegrees(right_ascension)?, microdegrees(declination)?);
                let alert = alert_of(Path::new(frame), position)?;
                let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
                let mut site = caller.call(address, &read_person(site)?)?;
                send_alert(&mut site, &alert)?;
                site.hang_up().ok(); // they said that they have it: whether they hear our goodbye changes nothing
                say(format!("heard: {} at {right_ascension} {declination}", alert.frame.name));
            }
            ["seal", frames, secret, label, signed] => {
                refuse_if_there(Path::new(signed))?; // now, and not after an hour of reading
                let night = Night::of_folder(Path::new(frames), label)?;
                let proof_of_the_first = night.prove(
                    &night.frames[0].name,
                    &night.sign(&read_secret_key(Path::new(secret))?)?,
                )?;
                write_text(Path::new(signed), &proof_of_the_first.to_text())?;
                say(format!(
                    "{signed}: {} under the line {}",
                    counted(night.frames.len(), "frame"),
                    hex_of(&proof_of_the_first.night.root)
                ));
            }
            ["prove", frames, signed, frame, proof] => {
                refuse_if_there(Path::new(proof))?;
                let signed = read_signed_night(Path::new(signed))?;
                let night = Night::of_folder(Path::new(frames), &signed.label)?;
                if night.root() != signed.root {
                    return Err(format!("{frames}: these are not the frames of the night that was signed: one has changed, come or gone").into());
                }
                write_text(Path::new(proof), &night.prove(frame, &signed)?.to_text())?;
                say(format!("{proof}: give it with {frame}"));
            }
            ["check", public, proof, alert, frame] => {
                let proof = FrameProof::from_text(&text_of(Path::new(proof))?)
                    .map_err(|refusal| format!("{proof}: {refusal}"))?;
                let alert = Alert::from_bytes(&read_small(Path::new(alert), MOST_FILE_BYTES)?)?;
                proof.refuse_unless_it_proves(
                    &alert,
                    Path::new(frame),
                    &keys::read(Path::new(public))?,
                )?;
                say(format!(
                    "{frame}: the frame of this alert, frame {} of {} of the night \"{}\", signed by {public}",
                    proof.place + 1,
                    proof.night.frame_count,
                    on_screen(&proof.night.label)
                ));
            }
            _ => return Err(USAGE.into()),
        }
        Ok(())
    })
}

/// Degrees, as an astronomer types them, in millionths.
fn microdegrees(degrees: &str) -> Result<i32, String> {
    let typed: f64 = degrees
        .parse()
        .map_err(|_| format!("{degrees}: degrees are a number, as 83.633 or -5.39"))?;
    if !(-360.0..=360.0).contains(&typed) {
        return Err(format!("{degrees}: no place of the sky is so far"));
    }
    // At most 360 million, checked above: it fits.
    Ok((typed * MICRODEGREES_IN_A_DEGREE).round() as i32)
}

/// The alert of a frame, seen now.
fn alert_of(
    frame: &Path,
    (right_ascension, declination): (i32, i32),
) -> Result<Alert, Box<dyn std::error::Error>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let right_ascension = u32::try_from(right_ascension)
        .map_err(|_| "a right ascension goes from 0 to 360 degrees")?;
    Alert::of_frame(frame, now, right_ascension, declination)
}

/// Waits for the alerts of the telescopes whose public key is in the folder, a thread for each call, and keeps each alert in a file.
fn listen(address: &str, secret: &str, people: &str, alerts: &Path) -> Outcome {
    std::fs::create_dir_all(alerts).map_err(|error| format!("{}: {error}", alerts.display()))?;
    let door =
        Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(Path::new(people))?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    say(format!("waiting for alerts on {address}"));
    let alerts = alerts.to_path_buf();
    serve(&listener, &Arc::new(door), move |caller, telescope| match telescope {
        Ok(mut telescope) => {
            let name = on_screen(&telescope.person().name);
            match hear_alert(&mut telescope, |alert| keep(&alerts, &name, alert)) {
                Ok((alert, file)) => say(format!("{name}: {}, kept in {file}", in_words(&alert))),
                Err(error) => say(format!("{name}: no alert: {error}")),
            }
        }
        Err(error) => say(format!("{caller}: {error}")),
    })?;
    Ok(())
}

fn in_words(alert: &Alert) -> String {
    format!(
        "{} at {:.6} {:.6}",
        on_screen(&alert.frame.name),
        f64::from(alert.right_ascension_microdegrees) / MICRODEGREES_IN_A_DEGREE,
        f64::from(alert.declination_microdegrees) / MICRODEGREES_IN_A_DEGREE
    )
}

/// One file for each alert. Its name has the start of its own fingerprint: the same alert twice is kept once, and two of one second are both kept.
fn keep(
    folder: &Path,
    telescope: &str,
    alert: &Alert,
) -> Result<String, Box<dyn std::error::Error>> {
    let mark = hex_of(&alert.receipt()[..4]);
    let name = format!("{telescope}-{}-{mark}.alert", alert.seen_at_unix_seconds);
    let file = folder.join(&name);
    if !file.exists() {
        write_new(&file, Readers::Everybody, |file: &mut File| file.write_all(&alert.to_bytes()))?;
    }
    Ok(file.display().to_string())
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    write_new(path, Readers::Everybody, |file: &mut File| file.write_all(text.as_bytes()))
}

fn text_of(path: &Path) -> Result<String, String> {
    String::from_utf8(read_small(path, MOST_FILE_BYTES)?)
        .map_err(|_| format!("{}: this is not a text", path.display()))
}

/// A signed night is kept as the proof of its first frame: one form to read, and one to write.
fn read_signed_night(path: &Path) -> Result<SignedNight, String> {
    let proof = FrameProof::from_text(&text_of(path)?)
        .map_err(|refusal| format!("{}: {refusal}", path.display()))?;
    Ok(proof.night)
}

fn hex_of(bytes: &[u8]) -> String {
    hex::encode(bytes)
}
