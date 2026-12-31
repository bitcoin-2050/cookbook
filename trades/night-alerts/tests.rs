//! What the recipe promises, each promise with its test: the alert on the line, the night under its line, and each refusal.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use bitcoin2050_primitives::{Hash256, Sha256, hex};
use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, serve};

use crate::attacker::Attack;
use crate::demonstration::{self, Site};
use crate::keys::{make_key, read, read_secret_key};
use crate::night::{Alert, Frame, FrameProof, Night, PURPOSE, Refusal, digest_of_file, hear_alert};

/// A night of five small frames, in a folder that goes away with the test, and the key of an observatory.
struct Observatory {
    folder: PathBuf,
    frames: PathBuf,
    public_key: Vec<u8>,
}

impl Observatory {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("night-alerts-test-{test}-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok(); // what an earlier run left
        let frames = folder.join("frames");
        fs::create_dir_all(frames.join("calibration")).unwrap();
        for number in 0..5 {
            fs::write(
                frames.join(format!("frame-{number:03}.fits")),
                format!("the sky, exposure {number}").repeat(100),
            )
            .unwrap();
        }
        fs::write(frames.join("calibration").join("dark.fits"), "left out").unwrap();
        make_key(&folder.join("seal.secret"), &folder.join("seal.public")).unwrap();
        let public_key = read(&folder.join("seal.public")).unwrap();
        Self { folder, frames, public_key }
    }

    fn night(&self) -> Night {
        Night::of_folder(&self.frames, "a night of tests").unwrap()
    }

    fn frame(&self, number: usize) -> PathBuf {
        self.frames.join(format!("frame-{number:03}.fits"))
    }

    fn alert_of(&self, number: usize) -> Alert {
        Alert::of_frame(&self.frame(number), 1_798_455_600, 83_633_000, 22_014_500).unwrap()
    }

    fn proof_of(&self, number: usize) -> FrameProof {
        let night = self.night();
        let signed =
            night.sign(&read_secret_key(&self.folder.join("seal.secret")).unwrap()).unwrap();
        night.prove(&format!("frame-{number:03}.fits"), &signed).unwrap()
    }
}

/// Why this proof is refused for this alert and this frame.
fn refusal_of(proof: &FrameProof, alert: &Alert, frame: &Path, public_key: &[u8]) -> Refusal {
    let refused = proof.refuse_unless_it_proves(alert, frame, public_key).unwrap_err();
    *refused.downcast::<Refusal>().unwrap()
}

impl Drop for Observatory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a test: worth nothing to anybody
    }
}

#[test]
fn passing_an_alert_reaches_the_site_as_it_left() {
    let observatory = Observatory::new("reaches");
    let site = Site::open().unwrap();
    let telescope = site.friend("telescope").unwrap();
    let alert = observatory.alert_of(2);
    assert_eq!(site.sends(site.address, &telescope, &alert), "heard by the site");
    assert_eq!(site.count_once_quiet(), 1);
    assert_eq!(site.heard.lock().unwrap()[0], alert);
}

#[test]
fn passing_each_frame_of_a_signed_night_is_proved() {
    let observatory = Observatory::new("each");
    for number in 0..5 {
        let (alert, proof) = (observatory.alert_of(number), observatory.proof_of(number));
        proof
            .refuse_unless_it_proves(&alert, &observatory.frame(number), &observatory.public_key)
            .unwrap();
        assert_eq!(proof.place as usize, number);
    }
}

#[test]
fn breaking_a_frame_changed_after_the_alert_is_refused() {
    let observatory = Observatory::new("changed");
    let (alert, proof) = (observatory.alert_of(3), observatory.proof_of(3));
    let mut bytes = fs::read(observatory.frame(3)).unwrap();
    bytes[40] ^= 1;
    fs::write(observatory.frame(3), bytes).unwrap();
    let refusal = refusal_of(&proof, &alert, &observatory.frame(3), &observatory.public_key);
    assert_eq!(refusal, Refusal::AnotherFrame);
}

#[test]
fn breaking_another_frame_of_the_same_night_does_not_pass_for_the_one_of_the_alert() {
    let observatory = Observatory::new("another");
    let (alert, proof) = (observatory.alert_of(3), observatory.proof_of(3));
    let refusal = refusal_of(&proof, &alert, &observatory.frame(4), &observatory.public_key);
    assert_eq!(refusal, Refusal::AnotherFrame);
}

#[test]
fn breaking_the_proof_of_another_frame_is_refused() {
    let observatory = Observatory::new("other-proof");
    let (alert, proof_of_another) = (observatory.alert_of(3), observatory.proof_of(1));
    let refusal =
        refusal_of(&proof_of_another, &alert, &observatory.frame(3), &observatory.public_key);
    assert_eq!(refusal, Refusal::NotInTheNight);
}

#[test]
fn breaking_a_place_that_was_changed_in_a_proof_is_refused() {
    let observatory = Observatory::new("place");
    let (alert, mut proof) = (observatory.alert_of(3), observatory.proof_of(3));
    proof.place = 2;
    let refusal = refusal_of(&proof, &alert, &observatory.frame(3), &observatory.public_key);
    assert_eq!(refusal, Refusal::NotInTheNight);
}

#[test]
fn breaking_a_night_signed_by_another_key_is_refused() {
    let observatory = Observatory::new("other-key");
    let other = Observatory::new("other-key-forger");
    let (alert, proof) = (observatory.alert_of(3), observatory.proof_of(3));
    let refusal = refusal_of(&proof, &alert, &observatory.frame(3), &other.public_key);
    assert!(matches!(refusal, Refusal::NotSigned(_)), "{refusal}");
}

#[test]
fn breaking_a_label_a_count_or_a_line_changed_after_the_signature_is_refused() {
    let observatory = Observatory::new("after-signature");
    let (alert, proof) = (observatory.alert_of(3), observatory.proof_of(3));
    let mut relabelled = proof.clone();
    relabelled.night.label = "the night before".to_owned();
    let mut recounted = proof.clone();
    recounted.night.frame_count = 6;
    let mut another_line = proof.clone();
    another_line.night.root[0] ^= 1;
    for changed in [relabelled, recounted, another_line] {
        let refusal = refusal_of(&changed, &alert, &observatory.frame(3), &observatory.public_key);
        assert!(matches!(refusal, Refusal::NotSigned(_)), "{refusal}");
    }
}

#[test]
fn breaking_a_frame_that_was_never_sealed_has_no_proof() {
    let observatory = Observatory::new("never");
    let night = observatory.night();
    let signed = observatory.proof_of(0).night;
    let refusal = night.prove("frame-005.fits", &signed).unwrap_err();
    assert_eq!(refusal, Refusal::NoSuchFrame("frame-005.fits".to_owned()));
    // The one of the folder below was left out, and has none either.
    assert_eq!(
        night.prove("dark.fits", &signed).unwrap_err(),
        Refusal::NoSuchFrame("dark.fits".to_owned())
    );
}

#[test]
fn breaking_bytes_that_are_no_alert_are_refused_each_for_its_reason() {
    let observatory = Observatory::new("no-alert");
    let alert = observatory.alert_of(0);
    let bytes = alert.to_bytes();
    let mut another_version = bytes.clone();
    another_version[0] = 2;
    assert!(
        matches!(Alert::from_bytes(&another_version), Err(Refusal::NotAnAlert(why)) if why.starts_with("version 2"))
    );
    let mut one_byte_more = bytes.clone();
    one_byte_more.push(0);
    assert!(matches!(Alert::from_bytes(&one_byte_more), Err(Refusal::NotAnAlert(_))));
    assert!(matches!(Alert::from_bytes(&bytes[..bytes.len() - 1]), Err(Refusal::NotAnAlert(_))));
    assert!(matches!(Alert::from_bytes(&[]), Err(Refusal::NotAnAlert(_))));
    let beyond_the_pole = Alert { declination_microdegrees: 90_000_001, ..alert.clone() };
    assert_eq!(Alert::from_bytes(&beyond_the_pole.to_bytes()), Err(Refusal::OutOfTheSky));
    let a_turn_and_more = Alert { right_ascension_microdegrees: 360_000_000, ..alert.clone() };
    assert_eq!(Alert::from_bytes(&a_turn_and_more.to_bytes()), Err(Refusal::OutOfTheSky));
    let two_lines = Alert {
        frame: Frame { name: "frame\nother".to_owned(), digest: alert.frame.digest },
        ..alert.clone()
    };
    assert_eq!(Alert::from_bytes(&two_lines.to_bytes()), Err(Refusal::BadName));
    let no_name =
        Alert { frame: Frame { name: String::new(), digest: alert.frame.digest }, ..alert };
    assert_eq!(Alert::from_bytes(&no_name.to_bytes()), Err(Refusal::BadName));
}

#[test]
fn breaking_a_text_that_is_no_proof_is_refused() {
    let observatory = Observatory::new("no-proof");
    let text = observatory.proof_of(2).to_text();
    assert!(matches!(FrameProof::from_text(""), Err(Refusal::NotAProof(_))));
    assert!(matches!(
        FrameProof::from_text(&text.replace("place 2", "place two")),
        Err(Refusal::NotAProof(_))
    ));
    assert!(matches!(
        FrameProof::from_text(&text.replace("line ", "line 00")),
        Err(Refusal::NotAProof(_))
    ));
    let without_signature: String = text.lines().take(5).map(|line| format!("{line}\n")).collect();
    assert!(matches!(FrameProof::from_text(&without_signature), Err(Refusal::NotAProof(_))));
}

#[test]
fn breaking_an_empty_folder_or_a_label_of_two_lines_is_not_sealed() {
    let observatory = Observatory::new("empty");
    let empty = observatory.folder.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let refused = Night::of_folder(&empty, "a night").unwrap_err();
    assert_eq!(*refused.downcast::<Refusal>().unwrap(), Refusal::NothingToSeal);
    let refused = Night::of_folder(&observatory.frames, "a night\nand another").unwrap_err();
    assert_eq!(*refused.downcast::<Refusal>().unwrap(), Refusal::BadName);
}

#[test]
fn breaking_a_stranger_and_somebody_in_the_middle_are_not_heard() {
    let observatory = Observatory::new("stranger");
    let site = Site::open().unwrap();
    let (telescope, stranger) = (site.friend("telescope").unwrap(), site.keys("stranger").unwrap());
    let alert = observatory.alert_of(1);
    let refused = site.sends(site.address, &stranger, &alert);
    assert!(refused.starts_with("the other end does not let us in"), "{refused}");
    let (refused, _) = site.attacked(Attack::Between(PURPOSE), &telescope, &alert).unwrap();
    assert!(refused.starts_with("another key answers"), "{refused}");
    assert_eq!(site.count_once_quiet(), 0);
}

#[test]
fn breaking_one_bit_changed_on_the_line_ends_the_call_without_an_alert() {
    let observatory = Observatory::new("bit");
    let site = Site::open().unwrap();
    let telescope = site.friend("telescope").unwrap();
    let (outcome, _) = site.attacked(Attack::Change, &telescope, &observatory.alert_of(1)).unwrap();
    assert_ne!(outcome, "heard by the site");
    assert_eq!(site.count_once_quiet(), 0);
}

#[test]
fn breaking_a_call_that_is_said_again_is_heard_once() {
    let observatory = Observatory::new("again");
    let site = Site::open().unwrap();
    let telescope = site.friend("telescope").unwrap();
    let (outcome, _) = site.attacked(Attack::Replay, &telescope, &observatory.alert_of(1)).unwrap();
    assert_eq!(outcome, "heard by the site");
    assert_eq!(site.count_once_quiet(), 1);
}

#[test]
fn breaking_a_site_that_answers_for_another_alert_is_not_believed() {
    let observatory = Observatory::new("receipt");
    let honest = Site::open().unwrap();
    let telescope = honest.friend("telescope").unwrap();
    // A site with the same keys, that says "heard" with the mark of nothing.
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(honest.folder.join("site.secret")).unwrap(),
        PeopleInFolder::new(honest.folder.join("people")).unwrap(),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let careless = listener.local_addr().unwrap();
    thread::spawn(move || {
        serve(&listener, &Arc::new(door), |_, telescope| {
            let mut telescope = telescope.unwrap();
            telescope.hear("alert").unwrap();
            telescope.say("heard", &[0; 32]).unwrap();
        })
    });
    assert_eq!(
        honest.sends(careless, &telescope, &observatory.alert_of(0)),
        Refusal::NotTheReceipt.to_string()
    );
}

#[test]
fn neutral_somebody_who_listens_reads_nothing_and_changes_nothing() {
    let observatory = Observatory::new("listens");
    let site = Site::open().unwrap();
    let telescope = site.friend("telescope").unwrap();
    let alert = observatory.alert_of(4);
    let (outcome, loot) = site.attacked(Attack::Listen, &telescope, &alert).unwrap();
    assert_eq!(outcome, "heard by the site");
    assert_eq!(site.count_once_quiet(), 1);
    for secret in [alert.frame.name.as_bytes(), &alert.frame.digest[..], &alert.to_bytes()[..]] {
        assert!(!loot.bytes.windows(secret.len()).any(|window| window == secret));
    }
}

#[test]
fn neutral_a_night_read_twice_and_a_folder_below_give_the_same_line() {
    let observatory = Observatory::new("twice");
    let first = observatory.night();
    fs::write(observatory.frames.join("calibration").join("flat.fits"), "one more below").unwrap();
    assert_eq!(observatory.night(), first);
    assert_eq!(observatory.night().root(), first.root());
    assert_eq!(first.frames.len(), 5);
}

#[test]
fn neutral_a_proof_does_not_depend_on_the_clock_or_the_place_in_the_alert() {
    let observatory = Observatory::new("clock");
    let proof = observatory.proof_of(3);
    let later = Alert {
        seen_at_unix_seconds: 4_000_000_000,
        right_ascension_microdegrees: 1,
        ..observatory.alert_of(3)
    };
    proof.refuse_unless_it_proves(&later, &observatory.frame(3), &observatory.public_key).unwrap();
}

#[test]
fn inverse_an_alert_and_a_proof_come_back_from_what_was_written() {
    let observatory = Observatory::new("back");
    let alert = observatory.alert_of(2);
    assert_eq!(Alert::from_bytes(&alert.to_bytes()), Ok(alert.clone()));
    let southern = Alert {
        declination_microdegrees: -90_000_000,
        right_ascension_microdegrees: 359_999_999,
        ..alert
    };
    assert_eq!(Alert::from_bytes(&southern.to_bytes()), Ok(southern));
    let proof = observatory.proof_of(2);
    assert_eq!(FrameProof::from_text(&proof.to_text()), Ok(proof));
}

#[test]
fn derived_the_line_of_two_frames_is_the_one_computed_by_hand() {
    let observatory = Observatory::new("by-hand");
    for number in 2..5 {
        fs::remove_file(observatory.frame(number)).unwrap();
    }
    let leaf = |number: usize| {
        let digest = Sha256::digest(&fs::read(observatory.frame(number)).unwrap());
        assert_eq!(digest, digest_of_file(&observatory.frame(number)).unwrap());
        let text = format!("frame {number} of 2: frame-{number:03}.fits: {}", hex::encode(&digest));
        *Hash256::double_sha256(text.as_bytes()).as_bytes()
    };
    let by_hand = Hash256::double_sha256(&[leaf(0), leaf(1)].concat());
    assert_eq!(&observatory.night().root(), by_hand.as_bytes());
}

#[test]
fn derived_the_same_night_and_the_same_key_give_the_same_proof() {
    let observatory = Observatory::new("same");
    assert_eq!(observatory.proof_of(1).to_text(), observatory.proof_of(1).to_text());
    assert_eq!(observatory.proof_of(1).night, observatory.proof_of(4).night);
}

#[test]
fn derived_any_bit_changed_in_an_alert_gives_no_alert_or_another_receipt() {
    let observatory = Observatory::new("bits");
    let alert = observatory.alert_of(0);
    let bytes = alert.to_bytes();
    for bit in 0..bytes.len() * 8 {
        let mut changed = bytes.clone();
        changed[bit / 8] ^= 1 << (bit % 8);
        if let Ok(other) = Alert::from_bytes(&changed) {
            assert_ne!(other.receipt(), alert.receipt(), "bit {bit}");
        }
    }
}

#[test]
fn derived_the_demonstration_shows_each_refusal() {
    let observatory = Observatory::new("shown");
    let lines = demonstration::run(&observatory.frames).unwrap();
    let outcome_of =
        |start: &str| lines.iter().find(|line| line.starts_with(start)).unwrap()[34..].to_owned();
    assert_eq!(outcome_of("the telescope sends"), "heard by the site");
    assert_eq!(outcome_of("somebody listens"), "nothing of it can be read");
    assert!(
        outcome_of("they say the whole call again")
            .starts_with("heard once, and the copy is refused")
    );
    assert!(
        outcome_of("they send one with their key").starts_with("the other end does not let us in")
    );
    assert_eq!(outcome_of("morning"), "frame 3 of 5, signed");
    assert_eq!(outcome_of("somebody changes the frame"), Refusal::AnotherFrame.to_string());
    assert_eq!(
        outcome_of("they sign a night of their own"),
        "this night is not signed by the observatory"
    );
    assert_eq!(lines.len(), 10);
}

/// The smallest number of 32 bits has no opposite: a program that takes its absolute value stops, or finds a place near the pole.
#[test]
fn breaking_a_declination_without_an_opposite_is_out_of_the_sky() {
    /// The version, the hour and the right ascension come first.
    const DECLINATION: std::ops::Range<usize> = 13..17;
    let dome = Observatory::new("no-opposite");
    let mut bytes = dome.alert_of(2).to_bytes();
    bytes[DECLINATION].copy_from_slice(&i32::MIN.to_le_bytes());
    assert_eq!(Alert::from_bytes(&bytes), Err(Refusal::OutOfTheSky));
}

/// The disk of the partner is full. A telescope that was told "heard" forgets its alert: it must not be told.
#[test]
fn breaking_an_alert_that_did_not_stay_on_the_disk_is_not_said_to_be_heard() {
    let dome = Observatory::new("full-disk");
    let site = Site::open().unwrap();
    let telescope = site.friend("dome").unwrap();
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(site.folder.join("site.secret")).unwrap(),
        PeopleInFolder::new(site.folder.join("people")).unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        serve(&listener, &Arc::new(door.unwrap()), |_, telescope| {
            let full =
                |_: &Alert| -> Result<(), Box<dyn std::error::Error>> { Err("no room".into()) };
            hear_alert(&mut telescope.unwrap(), full).ok();
        })
    });
    assert_eq!(
        site.sends(address, &telescope, &dome.alert_of(2)),
        "the other end says no: no room"
    );
}
