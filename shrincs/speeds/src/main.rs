//! Signs a digest and checks its signature many times, with one scheme or another: the same work for each, on one thread.
//!
//! `shrincs-speeds make <scheme> <file>`: a key, and a signature that it made
//! `shrincs-speeds check <file> <times>`: checks the signature of this file
//! `shrincs-speeds sign <scheme> <times>`: makes a key, and as many signatures
//!
//! The schemes: `short-shrincs`, the first signature of a key that counts them; `shrincs`; `slh-dsa-128s`; `ml-dsa-44`; and `ed25519`, that a quantum
//! computer large enough would forge.

use std::error::Error;
use std::fs;
use std::process::ExitCode;

use bitcoin2050_shrincs::{
    FxmssStructure, SecretKey, StateRecord, TreeShape, generate_keys, sign_stateful,
    sign_stateless, verify,
};
use ml_dsa::MlDsa44;
use ml_dsa::signature::{Keypair as _, SignatureEncoding, Signer, Verifier};
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use slh_dsa::Sha2_128s;

const USAGE: &str =
    "usage: shrincs-speeds make <scheme> <file> | check <file> <times> | sign <scheme> <times>";
const CONTEXT: &[u8] = b"speeds v1";
/// Keys for a measure, worth nothing: the same ones each time.
const SEED: [u8; 48] = [7; 48];
/// The short signatures that a key of the page can make.
const SHORT_SIGNATURES: u8 = 255;

type Digest = [u8; 32];
type Outcome<T> = Result<T, Box<dyn Error>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scheme {
    ShortShrincs,
    Shrincs,
    SlhDsa128s,
    MlDsa44,
    Ed25519,
}

const SCHEMES: [(&str, Scheme); 5] = [
    ("short-shrincs", Scheme::ShortShrincs),
    ("shrincs", Scheme::Shrincs),
    ("slh-dsa-128s", Scheme::SlhDsa128s),
    ("ml-dsa-44", Scheme::MlDsa44),
    ("ed25519", Scheme::Ed25519),
];

/// What the one who checks has: a public key, and a signature of the digest 0.
#[derive(Debug, PartialEq, Eq)]
struct Signed {
    scheme: Scheme,
    public_key: Vec<u8>,
    signature: Vec<u8>,
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("shrincs-speeds: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str]) -> Outcome<String> {
    match words {
        ["make", scheme, file] => {
            let signed = scheme_called(scheme)?.sign(1)?;
            fs::write(file, signed.to_text(scheme)).map_err(|error| format!("{file}: {error}"))?;
            let (key, signature) = (signed.public_key.len(), signed.signature.len());
            Ok(format!("{scheme}: a public key of {key} bytes, a signature of {signature}"))
        }
        ["check", file, times] => {
            let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
            let signed = Signed::from_text(&text)?;
            signed.check(times.parse()?)?;
            Ok(format!("{times} good signatures"))
        }
        ["sign", scheme, times] => {
            scheme_called(scheme)?.sign(times.parse()?)?;
            Ok(format!("{times} signatures"))
        }
        _ => Err(USAGE.into()),
    }
}

fn scheme_called(name: &str) -> Outcome<Scheme> {
    let found = SCHEMES.iter().find(|(known, _)| *known == name);
    Ok(found.ok_or_else(|| format!("{name}: no scheme of this name. {USAGE}"))?.1)
}

/// Another one each time: the time of ML-DSA depends on what it signs.
fn digest_of(number: u32) -> Digest {
    let mut digest = [0; 32];
    digest[..4].copy_from_slice(&number.to_be_bytes());
    digest
}

impl Scheme {
    /// Makes a key, and `times` signatures. The first one is of the digest 0, and comes back.
    fn sign(self, times: u32) -> Outcome<Signed> {
        let (public_key, mut sign) = self.key()?;
        let signature = sign(&digest_of(0))?;
        for number in 1..times {
            std::hint::black_box(sign(&digest_of(number))?);
        }
        Ok(Signed { scheme: self, public_key, signature })
    }

    fn key(self) -> Outcome<(Vec<u8>, Sign)> {
        Ok(match self {
            Self::ShortShrincs => {
                let key = shrincs_key()?;
                let mut state = StateRecord::new(&key)?;
                let public_key = key.public_key().to_bytes().to_vec();
                let sign = move |digest: &Digest| -> Outcome<Vec<u8>> {
                    let number = state.reserve(&key)?;
                    Ok(sign_stateful(digest, CONTEXT, &key, number)?.as_bytes().to_vec())
                };
                (public_key, Box::new(sign))
            }
            Self::Shrincs => {
                let key = shrincs_key()?;
                let public_key = key.public_key().to_bytes().to_vec();
                let sign = move |digest: &Digest| -> Outcome<Vec<u8>> {
                    Ok(sign_stateless(digest, CONTEXT, &key, None)?.as_bytes().to_vec())
                };
                (public_key, Box::new(sign))
            }
            Self::SlhDsa128s => {
                let (first, rest) = SEED.split_at(16);
                let (second, third) = rest.split_at(16);
                let key =
                    slh_dsa::SigningKey::<Sha2_128s>::slh_keygen_internal(first, second, third);
                let public_key = key.verifying_key().to_bytes().to_vec();
                let sign = move |digest: &Digest| -> Outcome<Vec<u8>> {
                    Ok(key.try_sign(digest)?.to_bytes().to_vec())
                };
                (public_key, Box::new(sign))
            }
            Self::MlDsa44 => {
                let key = ml_dsa_key();
                let public_key = key.verifying_key().encode().to_vec();
                let sign = move |digest: &Digest| -> Outcome<Vec<u8>> {
                    Ok(key.try_sign(digest)?.to_bytes().to_vec())
                };
                (public_key, Box::new(sign))
            }
            Self::Ed25519 => {
                let key = Ed25519KeyPair::from_seed_unchecked(&SEED[..32]);
                let key = key.map_err(|error| error.to_string())?;
                let public_key = key.public_key().as_ref().to_vec();
                let sign = move |digest: &Digest| -> Outcome<Vec<u8>> {
                    Ok(key.sign(digest).as_ref().to_vec())
                };
                (public_key, Box::new(sign))
            }
        })
    }
}

type Sign = Box<dyn FnMut(&Digest) -> Outcome<Vec<u8>>>;

fn shrincs_key() -> Outcome<SecretKey> {
    Ok(generate_keys(&SEED, FxmssStructure::new(TreeShape::Unbalanced, SHORT_SIGNATURES)?))
}

fn ml_dsa_key() -> ml_dsa::SigningKey<MlDsa44> {
    let mut seed = ml_dsa::Seed::default();
    seed.copy_from_slice(&SEED[..32]);
    ml_dsa::KeyInit::new(&seed)
}

impl Signed {
    /// Checks the signature so many times. A key that can be prepared once, for all the checks, is.
    fn check(&self, times: u32) -> Outcome<()> {
        let digest = digest_of(0);
        let (key, signature) = (self.public_key.as_slice(), self.signature.as_slice());
        match self.scheme {
            Scheme::ShortShrincs | Scheme::Shrincs => {
                repeat(times, || Ok(verify(&digest, signature, CONTEXT, key).map(|_| ())?))
            }
            Scheme::SlhDsa128s => {
                let key = slh_dsa::VerifyingKey::<Sha2_128s>::try_from(key)?;
                repeat(
                    times,
                    || Ok(key.verify(&digest, &slh_dsa::Signature::try_from(signature)?)?),
                )
            }
            Scheme::MlDsa44 => {
                let key = ml_dsa::VerifyingKey::<MlDsa44>::decode(&key.try_into()?);
                repeat(times, || Ok(key.verify(&digest, &ml_dsa::Signature::try_from(signature)?)?))
            }
            Scheme::Ed25519 => {
                let key = UnparsedPublicKey::new(&ED25519, key);
                repeat(times, || {
                    Ok(key.verify(&digest, signature).map_err(|_| "a bad signature")?)
                })
            }
        }
    }

    fn to_text(&self, scheme: &str) -> String {
        format!("{scheme} {} {}\n", in_digits(&self.public_key), in_digits(&self.signature))
    }

    fn from_text(text: &str) -> Outcome<Self> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let [scheme, public_key, signature] = words.as_slice() else {
            return Err("this is not a file that `make` wrote".into());
        };
        let (public_key, signature) = (from_digits(public_key)?, from_digits(signature)?);
        Ok(Self { scheme: scheme_called(scheme)?, public_key, signature })
    }
}

fn repeat(times: u32, mut check: impl FnMut() -> Outcome<()>) -> Outcome<()> {
    (0..times).try_for_each(|_| check())
}

fn in_digits(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut digits, byte| {
        write!(digits, "{byte:02x}").ok(); // nothing fails in a text
        digits
    })
}

fn from_digits(digits: &str) -> Outcome<Vec<u8>> {
    let pairs = digits.as_bytes().chunks(2).map(|pair| str::from_utf8(pair).unwrap_or_default());
    Ok(pairs.map(|pair| u8::from_str_radix(pair, 16)).collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests;
