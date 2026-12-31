//! The signatures of GitHub and of Stripe. They use the same HMAC as Standard Webhooks, over another text, with the secret as it is written.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_primitives::{HmacSha256, hex};

use crate::webhooks::TOLERANCE_SECONDS;

const GITHUB_START: &str = "sha256=";

/// `signature` is the header `x-hub-signature-256`, and `secret` the text that you typed in the settings of the repository. GitHub signs no
/// time: keep the signatures that you took, and do nothing for one that comes again.
pub fn is_from_github(secret: &str, signature: &str, body: &[u8]) -> bool {
    let mut hmac = HmacSha256::new(secret.as_bytes());
    hmac.update(body);
    let given = signature.strip_prefix(GITHUB_START).and_then(|given| hex::decode(given).ok());
    is_a_secret(secret) && given.is_some_and(|given| hmac.matches(&given))
}

/// `header` is `stripe-signature`, `t=1492774577,v1=…`, and `secret` the whole text that Stripe shows, `whsec_` included. There are two `v1`
/// on the day when you change the secret.
pub fn is_from_stripe(secret: &str, header: &str, body: &[u8], now_seconds: u64) -> bool {
    let fields = || header.split(',').filter_map(|field| field.trim().split_once('='));
    let Some((_, time)) = fields().find(|(name, _)| *name == "t") else { return false };
    let is_of_now = time.parse().is_ok_and(|time: u64| {
        time.abs_diff(now_seconds) <= TOLERANCE_SECONDS // a message that is older was kept by somebody
    });
    let is_right = |given: &str| {
        let mut hmac = HmacSha256::new(secret.as_bytes());
        hmac.update(format!("{time}.").as_bytes());
        hmac.update(body);
        hex::decode(given).is_ok_and(|given| hmac.matches(&given))
    };
    is_a_secret(secret)
        && is_of_now
        && fields().any(|(name, given)| name == "v1" && is_right(given))
}

/// A setting that somebody forgot is an empty text, and everybody can sign with it.
fn is_a_secret(secret: &str) -> bool {
    !secret.trim().is_empty()
}
