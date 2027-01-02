//! A telescope, a partner site, a night of frames, and somebody who tries everything: on the line first, on the frames after.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::attacker::{Attack, attack};
use crate::keys::{make_key, read, read_secret_key};
use crate::night::{Alert, Night, PURPOSE, hear_alert, send_alert};
use crate::on_the_way::Loot;

const SEEN_AT_UNIX_SECONDS: u64 = 1_798_455_600;
/// The Crab Nebula, where a new star was seen in 1054.
const RIGHT_ASCENSION_MICRODEGREES: u32 = 83_633_000;
const DECLINATION_MICRODEGREES: i32 = 22_014_500;
const TIME_FOR_A_CALL_TO_END: Duration = Duration::from_millis(300);

/// The partner site, with the keys of all, in a folder that goes away at the end.
pub struct Site {
    pub folder: PathBuf,
    pub address: SocketAddr,
    pub heard: Arc<Mutex<Vec<Alert>>>,
    person: Person,
}

pub fn run(frames: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let night = Night::of_folder(frames, "the night of the demonstration")?;
    let frame = frames.join(&night.frames[night.frames.len() / 2].name);
    let alert = Alert::of_frame(
        &frame,
        SEEN_AT_UNIX_SECONDS,
        RIGHT_ASCENSION_MICRODEGREES,
        DECLINATION_MICRODEGREES,
    )?;
    let site = Site::open()?;
    let (telescope, stranger) = (site.friend("telescope")?, site.keys("stranger")?);
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<34}{outcome}"));

    show("the telescope sends its alert:", &site.sends(site.address, &telescope, &alert));
    let (_, loot) = site.attacked(Attack::Listen, &telescope, &alert)?;
    let was_read = [alert.frame.name.as_bytes(), &alert.frame.digest[..]]
        .iter()
        .any(|secret| holds(&loot.bytes, secret));
    show(
        "somebody listens to the next one:",
        if was_read { "they read it" } else { "nothing of it can be read" },
    );
    show("they change one bit:", &site.attacked(Attack::Change, &telescope, &alert)?.0);
    let before = site.count();
    site.attacked(Attack::Replay, &telescope, &alert)?;
    let is_heard_once = site.count_once_quiet() == before + 1;
    show(
        "they say the whole call again:",
        if is_heard_once { "heard once, and the copy is refused" } else { "HEARD TWICE" },
    );
    show(
        "they stand in the middle:",
        &site.attacked(Attack::Between(PURPOSE), &telescope, &alert)?.0,
    );
    show("they send one with their key:", &site.sends(site.address, &stranger, &alert));

    let (secret, public) = (site.folder.join("seal.secret"), site.folder.join("seal.public"));
    make_key(&secret, &public)?;
    let signed = night.sign(&read_secret_key(&secret)?)?;
    let proof = night.prove(&alert.frame.name, &signed)?;
    let public_key = read(&public)?;
    let proved = proof.refuse_unless_it_proves(&alert, &frame, &public_key);
    let place = format!("frame {} of {}, signed", proof.place + 1, signed.frame_count);
    show(
        "morning: the frame of the alert:",
        &proved.map_or_else(|refusal| refusal.to_string(), |()| place),
    );

    let changed = site.folder.join(&alert.frame.name);
    fs::write(&changed, [fs::read(&frame)?, b"a star more".to_vec()].concat())?;
    let outcome = proof.refuse_unless_it_proves(&alert, &changed, &public_key);
    show(
        "somebody changes the frame:",
        &outcome.map_or_else(|refusal| refusal.to_string(), |()| "IT PASSES".to_owned()),
    );
    let (other_secret, other_public) =
        (site.folder.join("other.secret"), site.folder.join("other.public"));
    make_key(&other_secret, &other_public)?;
    let forged = night.prove(&alert.frame.name, &night.sign(&read_secret_key(&other_secret)?)?)?;
    let outcome = forged.refuse_unless_it_proves(&alert, &frame, &public_key);
    show(
        "they sign a night of their own:",
        &outcome.map_or_else(
            |_| "this night is not signed by the observatory".to_owned(),
            |()| "IT PASSES".to_owned(),
        ),
    );
    let never = night.prove("a-frame-that-was-never-taken.fits", &signed);
    show(
        "they ask to prove another frame:",
        &never.map_or_else(|refusal| refusal.to_string(), |_| "IT IS PROVED".to_owned()),
    );
    Ok(lines)
}

fn holds(bytes: &[u8], wanted: &[u8]) -> bool {
    bytes.windows(wanted.len()).any(|window| window == wanted)
}

impl Site {
    pub fn open() -> Result<Self, Box<dyn Error>> {
        let folder = std::env::temp_dir().join(format!("night-alerts-{:016x}", getrandom::u64()?));
        fs::create_dir_all(folder.join("people"))?;
        let site = new_key_files(folder.join("site"))?;
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(folder.join("site.secret"))?,
            PeopleInFolder::new(folder.join("people"))?,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let heard: Arc<Mutex<Vec<Alert>>> = Arc::default();
        let kept = Arc::clone(&heard);
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |_, telescope| {
                let Ok(mut telescope) = telescope else { return };
                let keep = |alert: &Alert| {
                    kept.lock().unwrap_or_else(PoisonError::into_inner).push(alert.clone());
                    Ok(())
                };
                hear_alert(&mut telescope, keep).ok(); // the telescope is told why, and the demonstration shows what it reads
            })
        });
        Ok(Self { folder, address, heard, person: Person { name: "the site".to_owned(), ..site } })
    }

    pub fn count(&self) -> usize {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// How many alerts the site has, once nothing has come for a moment: a call that is said again, and let in, would be written down after the others.
    pub fn count_once_quiet(&self) -> usize {
        let mut count = self.count();
        loop {
            thread::sleep(TIME_FOR_A_CALL_TO_END);
            let now = self.count();
            if now == count {
                return count;
            }
            count = now;
        }
    }

    pub fn keys(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        new_key_files(self.folder.join(name))?;
        Ok(Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?))
    }

    pub fn friend(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        let key = self.keys(name)?;
        let public = format!("{name}.public");
        fs::copy(self.folder.join(&public), self.folder.join("people").join(&public))?;
        Ok(key)
    }

    /// What the telescope reads after it sent, or why nothing was heard.
    pub fn sends(&self, address: SocketAddr, caller: &Caller, alert: &Alert) -> String {
        let sent = caller.call(&address.to_string(), &self.person).map_err(Into::into).and_then(
            |mut site| {
                send_alert(&mut site, alert)?;
                site.hang_up().ok(); // they have it: whether they hear our goodbye changes nothing
                Ok::<(), Box<dyn Error>>(())
            },
        );
        sent.map_or_else(|error| error.to_string(), |()| "heard by the site".to_owned())
    }

    pub fn attacked(
        &self,
        kind: Attack,
        caller: &Caller,
        alert: &Alert,
    ) -> Result<(String, Loot), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, target) = (line.local_addr()?, self.address);
        let attacker =
            thread::spawn(move || attack(&line, target, kind).map_err(|error| error.to_string()));
        let outcome = self.sends(on_the_way, caller, alert);
        let loot = attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok((outcome, loot))
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
