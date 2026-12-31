//! A calibration that two engineers out of three released: how it is written, how each of them signs it, and what a controller checks.
//! The check allocates nothing: it is the same, line for line, as `controller.c`.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};

use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

/// Ties a signature to the calibrations of this maker: nothing else that these keys sign is taken for one. Write your own, here and in
/// `controller.c`.
pub const CONTEXT: &[u8] = b"calibration of my-company v1";
const MARK: &[u8; 8] = b"CALIB v1";
/// The name of the kind of controller, completed with zeros.
const UNIT_BYTES: usize = 16;
/// The mark, the unit, the version and the length.
const HEAD_BYTES: usize = 32;
pub const PUBLIC_KEY_BYTES: usize = 48;
const SIGNATURE_BYTES: usize = 5_777;
/// The number of the engineer, then their signature.
const SIGNED_BYTES: usize = 1 + SIGNATURE_BYTES;
/// How many of the engineers must sign.
pub const NEEDED: usize = 2;
pub const MOST_CALIBRATION_BYTES: usize = 4 << 20;

/// The public keys in the controller. The place of a key is the number of the engineer.
pub type Team = [[u8; PUBLIC_KEY_BYTES]; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Cut, or something else than a calibration.
    NotACalibration,
    AnotherUnit,
    /// A signature that is not that of this engineer, on these bytes.
    BadSignature {
        engineer: u8,
    },
    TooFewEngineers {
        signed: usize,
    },
    NotNewer {
        version: u32,
        installed: u32,
    },
}

impl Display for Refusal {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotACalibration => write!(text, "this is no calibration, or it was cut"),
            Self::AnotherUnit => write!(text, "it is for another kind of controller"),
            Self::BadSignature { engineer } => {
                write!(text, "engineer {engineer} did not sign this, as it is here")
            }
            Self::TooFewEngineers { signed } => {
                write!(text, "{NEEDED} engineers must sign it, and {signed} did")
            }
            Self::NotNewer { version, installed } => {
                write!(text, "it is version {version}, and version {installed} is installed")
            }
        }
    }
}

/// What a controller may use.
#[derive(Debug, PartialEq, Eq)]
pub struct Calibration<'image> {
    pub version: u32,
    pub content: &'image [u8],
}

/// Writes a calibration that nobody has signed yet. Engineers read `content` in their own tool, and sign what this gives.
pub fn prepare(unit: &str, version: u32, content: &[u8]) -> Result<Vec<u8>, String> {
    let is_plain = |letter: u8| letter.is_ascii_alphanumeric() || letter == b'-';
    if unit.is_empty() || unit.len() > UNIT_BYTES || !unit.bytes().all(is_plain) {
        return Err(format!("{unit:?}: a unit has {UNIT_BYTES} letters, digits and - at most"));
    }
    if content.is_empty() || content.len() > MOST_CALIBRATION_BYTES {
        return Err(format!("a calibration has 1 to {MOST_CALIBRATION_BYTES} bytes"));
    }
    let length = u32::try_from(content.len()).map_err(|error| error.to_string())?;
    let mut name = [0; UNIT_BYTES];
    name[..unit.len()].copy_from_slice(unit.as_bytes());
    Ok([MARK.as_slice(), &name, &version.to_le_bytes(), &length.to_le_bytes(), content].concat())
}

/// Adds the signature of an engineer, by their number in the team.
pub fn sign(image: &mut Vec<u8>, team: &Team, engineer: u8, key: &SecretKey) -> Result<(), String> {
    let parts = parts_of(image).ok_or("this is no calibration, or it was cut")?;
    if team.get(usize::from(engineer)) != Some(&key.public_key().to_bytes()) {
        return Err(format!("this is not the key of engineer {engineer} of this team"));
    }
    if signatures(parts.signatures).any(|(signer, _)| signer == engineer) {
        return Err(format!("engineer {engineer} has signed it already: another one is needed"));
    }
    let signature = sign_stateless(parts.signed, CONTEXT, key, None);
    let signature = signature.map_err(|error| error.to_string())?;
    image.push(engineer);
    image.extend_from_slice(signature.as_bytes());
    Ok(())
}

/// What the controller does before it writes anything, and again each time it starts. `newer_than` is the version that it has.
pub fn check<'image>(
    image: &'image [u8],
    unit: &str,
    team: &Team,
    newer_than: Option<u32>,
) -> Result<Calibration<'image>, Refusal> {
    let parts = parts_of(image).ok_or(Refusal::NotACalibration)?;
    let mut has_signed = [false; 3];
    for (engineer, signature) in signatures(parts.signatures) {
        let place = usize::from(engineer);
        let key = team.get(place).ok_or(Refusal::BadSignature { engineer })?;
        verify(parts.signed, signature, CONTEXT, key)
            .map_err(|_| Refusal::BadSignature { engineer })?;
        // The same engineer twice counts once.
        has_signed[place] = true;
    }
    let signed = has_signed.iter().filter(|has_signed| **has_signed).count();
    if signed < NEEDED {
        return Err(Refusal::TooFewEngineers { signed });
    }
    // Only now is the head believed.
    if parts.unit.strip_prefix(unit.as_bytes()).is_none_or(|rest| rest.iter().any(|end| *end != 0))
    {
        return Err(Refusal::AnotherUnit);
    }
    if let Some(installed) = newer_than.filter(|installed| parts.version <= *installed) {
        return Err(Refusal::NotNewer { version: parts.version, installed });
    }
    Ok(Calibration { version: parts.version, content: parts.content })
}

struct Parts<'image> {
    /// The head and the calibration.
    signed: &'image [u8],
    unit: &'image [u8],
    version: u32,
    content: &'image [u8],
    signatures: &'image [u8],
}

fn parts_of(image: &[u8]) -> Option<Parts<'_>> {
    let head = image.first_chunk::<HEAD_BYTES>()?;
    let (mark, rest) = head.split_at(MARK.len());
    let (unit, numbers) = rest.split_at(UNIT_BYTES);
    let version = u32::from_le_bytes(*numbers.first_chunk()?);
    let length = usize::try_from(u32::from_le_bytes(*numbers.last_chunk()?)).ok()?;
    if mark != MARK || length == 0 || length > MOST_CALIBRATION_BYTES {
        return None;
    }
    let (signed, signatures) = image.split_at_checked(HEAD_BYTES + length)?;
    let is_whole = signatures.len() % SIGNED_BYTES == 0 && signatures.len() <= 3 * SIGNED_BYTES;
    let content = &signed[HEAD_BYTES..];
    is_whole.then_some(Parts { signed, unit, version, content, signatures })
}

fn signatures(bytes: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    bytes.as_chunks::<SIGNED_BYTES>().0.iter().map(|one| (one[0], &one[1..]))
}
