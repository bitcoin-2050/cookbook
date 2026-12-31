//! What a browser says that it opens.

#![allow(dead_code, reason = "each program takes what it needs")]

/// `gzip, zstd` accepts it, and `gzip, zstd;q=0` refuses it. It is in the header `Accept-Encoding`.
pub fn accepts_zstd(accept_encoding: &str) -> bool {
    accept_encoding.to_ascii_lowercase().split(',').any(|choice| {
        let (name, weight) = choice.split_once(';').unwrap_or((choice, ""));
        let weight = weight.trim().strip_prefix("q=").and_then(|weight| weight.parse::<f32>().ok());
        name.trim() == "zstd" && weight.is_none_or(|weight| weight > 0.0)
    })
}
