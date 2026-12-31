//! An alert that names the frame it comes from, the frames of a night under one signed line, and the proof that a frame was in that night.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::{self, Display};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use bitcoin2050_primitives::{
    ByteReader, DecodeError, Hash256, MerkleProof, Sha256, Txid, compute_merkle_root, hex,
    write_compact_size,
};
use bitcoin2050_private_line::{CallError, KnownPeer};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

/// What both ends of a call give to `bitcoin2050-private-line`: another program, or another version of this one, is not let in.
pub const PURPOSE: &str = "night-alerts v1";
/// What the signature of a night is made for: a signature made for anything else does not pass for one.
const SEAL_CONTEXT: &[u8] = b"night-alerts night v1";
const ALERT_VERSION: u8 = 1;
const SHA256_BYTES: usize = 32;
const LONGEST_NAME_BYTES: usize = 255;
const LONGEST_LABEL_BYTES: usize = 100;
/// A frame of a large camera does not fit in memory: it is read by pieces.
const PIECE_BYTES: usize = 1 << 20;
const MICRODEGREES_IN_A_TURN: u32 = 360_000_000;
const MICRODEGREES_TO_A_POLE: u32 = 90_000_000;

/// Why an alert, a night or a proof is refused.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The bytes are not those of an alert.
    NotAnAlert(String),
    /// A place in the sky that does not exist.
    OutOfTheSky,
    /// A name or a label that is empty, too long, or has more than one line.
    BadName,
    /// The other end answered with the mark of another alert than the one that was sent.
    NotTheReceipt,
    /// The text is not that of a proof.
    NotAProof(String),
    /// No frame of this name was sealed.
    NoSuchFrame(String),
    /// The night has no frame, or more than one line can hold.
    NothingToSeal,
    /// The signature is not that of this night by this key.
    NotSigned(String),
    /// The frame is not the one that the alert names.
    AnotherFrame,
    /// The frame was not in this night, or it has changed since.
    NotInTheNight,
}

impl Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnAlert(why) => write!(formatter, "this is not an alert: {why}"),
            Self::OutOfTheSky => formatter.write_str("this place is not in the sky"),
            Self::BadName => {
                formatter.write_str("a name is one line of 1 to 255 bytes, and a label of 1 to 100")
            }
            Self::NotTheReceipt => formatter.write_str("the other end answered for another alert"),
            Self::NotAProof(why) => write!(formatter, "this is not a proof: {why}"),
            Self::NoSuchFrame(name) => write!(formatter, "{name}: no such frame was sealed"),
            Self::NothingToSeal => formatter.write_str("there is no frame to seal"),
            Self::NotSigned(why) => {
                write!(formatter, "this night is not signed by this key: {why}")
            }
            Self::AnotherFrame => formatter
                .write_str("this is not the frame that the alert names, or it has changed since"),
            Self::NotInTheNight => {
                formatter.write_str("this frame was not in the night that was signed")
            }
        }
    }
}

impl Error for Refusal {}

/// A frame, as a night keeps it: its name, and the SHA-256 of its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub name: String,
    pub digest: [u8; SHA256_BYTES],
}

/// What `sha256sum` prints for this file, in bytes.
pub fn digest_of_file(path: &Path) -> io::Result<[u8; SHA256_BYTES]> {
    let named =
        |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));
    let mut file = File::open(path).map_err(named)?;
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = file.read(&mut piece).map_err(named)?;
        if read == 0 {
            return Ok(hasher.finalize());
        }
        hasher.update(&piece[..read]);
    }
}

fn is_a_name(name: &str, longest_bytes: usize) -> bool {
    !name.is_empty() && name.len() <= longest_bytes && !name.contains(char::is_control)
}

/// Something new in the sky, and the frame that shows it. It leaves within the second, long before the night is sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    /// When the frame was taken, in seconds since 1970, by the clock of the telescope.
    pub seen_at_unix_seconds: u64,
    /// From 0 to 360 degrees, in millionths.
    pub right_ascension_microdegrees: u32,
    /// From -90 to 90 degrees, in millionths.
    pub declination_microdegrees: i32,
    pub frame: Frame,
}

impl Alert {
    /// The alert of a frame that is on the disk: its fingerprint is taken now, so that the frame cannot be changed after the alert has left.
    pub fn of_frame(
        frame: &Path,
        seen_at_unix_seconds: u64,
        right_ascension_microdegrees: u32,
        declination_microdegrees: i32,
    ) -> Result<Self, Box<dyn Error>> {
        let name = frame.file_name().and_then(|name| name.to_str()).ok_or(Refusal::BadName)?;
        let frame = Frame { name: name.to_owned(), digest: digest_of_file(frame)? };
        let alert = Self {
            seen_at_unix_seconds,
            right_ascension_microdegrees,
            declination_microdegrees,
            frame,
        };
        alert.refuse_if_impossible()?;
        Ok(alert)
    }

    fn refuse_if_impossible(&self) -> Result<(), Refusal> {
        if !is_a_name(&self.frame.name, LONGEST_NAME_BYTES) {
            return Err(Refusal::BadName);
        }
        let is_in_the_sky = self.right_ascension_microdegrees < MICRODEGREES_IN_A_TURN
            && self.declination_microdegrees.unsigned_abs() <= MICRODEGREES_TO_A_POLE;
        if is_in_the_sky { Ok(()) } else { Err(Refusal::OutOfTheSky) }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![ALERT_VERSION];
        bytes.extend_from_slice(&self.seen_at_unix_seconds.to_le_bytes());
        bytes.extend_from_slice(&self.right_ascension_microdegrees.to_le_bytes());
        bytes.extend_from_slice(&self.declination_microdegrees.to_le_bytes());
        bytes.extend_from_slice(&self.frame.digest);
        write_compact_size(&mut bytes, self.frame.name.len() as u64);
        bytes.extend_from_slice(self.frame.name.as_bytes());
        bytes
    }

    /// Reads what another site sent. Nothing of it is believed: every length is checked, and nothing may follow.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Refusal> {
        let not_an_alert = |error: DecodeError| Refusal::NotAnAlert(error.to_string());
        let mut reader = ByteReader::new(bytes);
        let version = reader.read_u8().map_err(not_an_alert)?;
        if version != ALERT_VERSION {
            return Err(Refusal::NotAnAlert(format!(
                "version {version}, and this program reads version {ALERT_VERSION}"
            )));
        }
        let seen_at_unix_seconds = reader.read_u64_le().map_err(not_an_alert)?;
        let right_ascension_microdegrees = reader.read_u32_le().map_err(not_an_alert)?;
        let declination_microdegrees = reader.read_i32_le().map_err(not_an_alert)?;
        let digest = reader.read_array().map_err(not_an_alert)?;
        let name = reader.read_length_prefixed_bytes().map_err(not_an_alert)?;
        reader.expect_end().map_err(not_an_alert)?;
        let name = String::from_utf8(name.to_vec()).map_err(|_| Refusal::BadName)?;
        let alert = Self {
            seen_at_unix_seconds,
            right_ascension_microdegrees,
            declination_microdegrees,
            frame: Frame { name, digest },
        };
        alert.refuse_if_impossible()?;
        Ok(alert)
    }

    /// What the other end says back: it has this alert, to the last byte.
    pub fn receipt(&self) -> [u8; SHA256_BYTES] {
        Sha256::digest(&self.to_bytes())
    }
}

/// Sends one alert to a site that was called, and waits until that site says that it has it. The call hides it, proves who sends it, and
/// refuses a copy of it said again later: that is the work of `bitcoin2050-private-line`.
pub fn send_alert(site: &mut KnownPeer, alert: &Alert) -> Result<(), Box<dyn Error>> {
    site.say("alert", &alert.to_bytes())?;
    let receipt = site.hear("heard")?;
    if receipt != alert.receipt() {
        return Err(Refusal::NotTheReceipt.into());
    }
    Ok(())
}

/// Takes the alert of a telescope that was let in, and tells it so once `keep` has put it on the disk: a telescope that was told forgets it. One that
/// cannot be read, or that did not stay, is declined, and the telescope says it again.
pub fn hear_alert<Kept>(
    telescope: &mut KnownPeer,
    keep: impl FnOnce(&Alert) -> Result<Kept, Box<dyn Error>>,
) -> Result<(Alert, Kept), Box<dyn Error>> {
    let bytes = telescope.hear("alert")?;
    let heard: Result<_, Box<dyn Error>> = Alert::from_bytes(&bytes)
        .map_err(Into::into)
        .and_then(|alert| keep(&alert).map(|kept| (alert, kept)));
    match heard {
        Ok((alert, kept)) => {
            telescope.say("heard", &alert.receipt())?;
            Ok((alert, kept))
        }
        Err(refusal) => {
            let told: Result<(), CallError> = telescope.decline(&refusal.to_string());
            told.ok(); // they may be gone: the refusal stands all the same
            Err(refusal)
        }
    }
}

/// The frames of a night, in the order of their names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Night {
    pub label: String,
    pub frames: Vec<Frame>,
}

impl Night {
    /// Reads every file of a folder, in the order of their names. What is in a folder below is left out.
    pub fn of_folder(folder: &Path, label: &str) -> Result<Self, Box<dyn Error>> {
        if !is_a_name(label, LONGEST_LABEL_BYTES) {
            return Err(Refusal::BadName.into());
        }
        let named = |error: io::Error| format!("{}: {error}", folder.display());
        let mut names = Vec::new();
        for entry in fs::read_dir(folder).map_err(named)? {
            let entry = entry.map_err(named)?;
            if entry.file_type().map_err(named)?.is_file() {
                let name = entry.file_name().into_string().map_err(|_| Refusal::BadName)?;
                if !is_a_name(&name, LONGEST_NAME_BYTES) {
                    return Err(Refusal::BadName.into());
                }
                names.push(name);
            }
        }
        names.sort();
        let mut frames = Vec::with_capacity(names.len());
        for name in names {
            let digest = digest_of_file(&folder.join(&name))?;
            frames.push(Frame { name, digest });
        }
        if frames.is_empty() || u32::try_from(frames.len()).is_err() {
            return Err(Refusal::NothingToSeal.into());
        }
        Ok(Self { label: label.to_owned(), frames })
    }

    /// The leaf of a frame. Its place and the count are in it: a tree alone says neither, and a frame could pass for another, or two hashes of
    /// the tree side by side for a frame.
    fn leaf(frame: &Frame, place: usize, count: usize) -> Txid {
        let text =
            format!("frame {place} of {count}: {}: {}", frame.name, hex::encode(&frame.digest));
        Txid::from_hash(Hash256::double_sha256(text.as_bytes()))
    }

    fn leaves(&self) -> Vec<Txid> {
        let count = self.frames.len();
        self.frames
            .iter()
            .enumerate()
            .map(|(place, frame)| Self::leaf(frame, place, count))
            .collect()
    }

    /// The line that stands for the whole night: 32 bytes.
    pub fn root(&self) -> [u8; SHA256_BYTES] {
        *compute_merkle_root(&self.leaves()).root().as_hash().as_bytes()
    }

    /// Signs the night, once it is over. The signature is that of SHRINCS: it rests on SHA-256 alone.
    pub fn sign(&self, secret_key: &SecretKey) -> Result<SignedNight, Box<dyn Error>> {
        let count = u32::try_from(self.frames.len()).map_err(|_| Refusal::NothingToSeal)?;
        let mut signed = SignedNight {
            label: self.label.clone(),
            frame_count: count,
            root: self.root(),
            signature: Vec::new(),
        };
        signed.signature = sign_stateless(&signed.signed_bytes(), SEAL_CONTEXT, secret_key, None)?
            .as_bytes()
            .to_vec();
        Ok(signed)
    }

    /// What to give with a frame, to whoever has the signed night: the frame was in it, at this place.
    pub fn prove(&self, frame_name: &str, signed: &SignedNight) -> Result<FrameProof, Refusal> {
        let place = self.frames.iter().position(|frame| frame.name == frame_name);
        let place = place.ok_or_else(|| Refusal::NoSuchFrame(frame_name.to_owned()))?;
        let branch = MerkleProof::for_item(&self.leaves(), place).ok_or(Refusal::NothingToSeal)?;
        Ok(FrameProof {
            night: signed.clone(),
            place: branch.position(),
            branch: branch.siblings().to_vec(),
        })
    }
}

/// The line of a night, with its label, the count of its frames, and the signature of the observatory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedNight {
    pub label: String,
    pub frame_count: u32,
    pub root: [u8; SHA256_BYTES],
    pub signature: Vec<u8>,
}

impl SignedNight {
    /// What is signed: each length first, so that no part lends its last bytes to the next one.
    fn signed_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_compact_size(&mut bytes, self.label.len() as u64);
        bytes.extend_from_slice(self.label.as_bytes());
        bytes.extend_from_slice(&self.frame_count.to_le_bytes());
        bytes.extend_from_slice(&self.root);
        bytes
    }

    /// Whether the observatory that has this public key signed this night, with this label and this count.
    pub fn refuse_if_not_signed_by(&self, public_key: &[u8]) -> Result<(), Refusal> {
        verify(&self.signed_bytes(), &self.signature, SEAL_CONTEXT, public_key)
            .map(drop)
            .map_err(|error| Refusal::NotSigned(error.to_string()))
    }
}

/// The proof of one frame: the signed night, the place of the frame, and the hashes beside its way up to the line of the night.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameProof {
    pub night: SignedNight,
    pub place: u32,
    pub branch: Vec<Hash256>,
}

impl FrameProof {
    /// Whether this frame, as it is on the disk now, is the one that the alert named, and was in the night that this key signed. The three must
    /// hold: the signature, the fingerprint in the alert, and the way up to the line.
    pub fn refuse_unless_it_proves(
        &self,
        alert: &Alert,
        frame: &Path,
        public_key: &[u8],
    ) -> Result<(), Box<dyn Error>> {
        self.night.refuse_if_not_signed_by(public_key)?;
        let found = Frame { name: alert.frame.name.clone(), digest: digest_of_file(frame)? };
        if found.digest != alert.frame.digest {
            return Err(Refusal::AnotherFrame.into());
        }
        let branch = MerkleProof::from_parts(self.place, self.branch.clone())
            .ok_or(Refusal::NotInTheNight)?;
        let leaf = Night::leaf(&found, self.place as usize, self.night.frame_count as usize);
        let is_under_the_line = branch.root_from(&leaf).as_hash().as_bytes() == &self.night.root;
        if self.place < self.night.frame_count && is_under_the_line {
            Ok(())
        } else {
            Err(Refusal::NotInTheNight.into())
        }
    }

    /// A text of a few lines, to send by any way: it holds no secret.
    pub fn to_text(&self) -> String {
        let branch: Vec<String> =
            self.branch.iter().map(|hash| hex::encode(hash.as_bytes())).collect();
        format!(
            "night {}\nframes {}\nline {}\nplace {}\nbranch {}\nsignature {}\n",
            self.night.label,
            self.night.frame_count,
            hex::encode(&self.night.root),
            self.place,
            branch.join(" "),
            hex::encode(&self.night.signature)
        )
    }

    pub fn from_text(text: &str) -> Result<Self, Refusal> {
        let mut lines = text.lines();
        let mut value_of = |word: &str| -> Result<&str, Refusal> {
            let line = lines
                .next()
                .ok_or_else(|| Refusal::NotAProof(format!("the line `{word}` is missing")))?;
            let value = line
                .strip_prefix(word)
                .and_then(|rest| rest.strip_prefix(' ').or(rest.is_empty().then_some("")));
            value.ok_or_else(|| {
                Refusal::NotAProof(format!("`{word}` was expected, and not `{line}`"))
            })
        };
        let hash_of = |text: &str| -> Result<[u8; SHA256_BYTES], Refusal> {
            let bytes = hex::decode(text).map_err(|error| Refusal::NotAProof(error.to_string()))?;
            bytes
                .try_into()
                .map_err(|_| Refusal::NotAProof("a hash has 64 hexadecimal digits".to_owned()))
        };
        let number_of = |text: &str| {
            text.parse::<u32>().map_err(|error| Refusal::NotAProof(format!("{text}: {error}")))
        };
        let label = value_of("night")?.to_owned();
        let frame_count = number_of(value_of("frames")?)?;
        let root = hash_of(value_of("line")?)?;
        let place = number_of(value_of("place")?)?;
        let branch = value_of("branch")?
            .split_whitespace()
            .map(|hash| hash_of(hash).map(Hash256::from_bytes));
        let branch = branch.collect::<Result<Vec<_>, _>>()?;
        let signature = hex::decode(value_of("signature")?)
            .map_err(|error| Refusal::NotAProof(error.to_string()))?;
        if !is_a_name(&label, LONGEST_LABEL_BYTES) {
            return Err(Refusal::BadName);
        }
        Ok(Self { night: SignedNight { label, frame_count, root, signature }, place, branch })
    }
}
