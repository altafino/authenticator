//! HOTP / TOTP / Steam code generation.
//!
//! Ported from GNOME Authenticator `src/models/otp.rs` (GPL-3.0-or-later),
//! with `ring::hmac` replaced by the RustCrypto `hmac` crate. The test vectors
//! at the bottom are copied verbatim from upstream.

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow};
use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::Algorithm;

#[derive(Debug, Zeroize, ZeroizeOnDrop)]
#[allow(clippy::upper_case_acronyms)]
pub struct OTP {
    secret: Vec<u8>,
    #[zeroize(skip)]
    algorithm: Algorithm,
    #[zeroize(skip)]
    digits: u32,
}

impl OTP {
    const STEAM_CHARS: &'static [u8] = b"23456789BCDFGHJKMNPQRTVWXY";
    pub const STEAM_DEFAULT_PERIOD: u32 = 30;
    pub const STEAM_DEFAULT_DIGITS: u32 = 5;
    pub const DEFAULT_COUNTER: u32 = 1;
    pub const DEFAULT_DIGITS: u32 = 6;
    pub const DEFAULT_PERIOD: u32 = 30;

    /// Validates if `secret` is a valid Base32 string.
    pub fn is_valid(secret: &str) -> bool {
        decode_secret(secret).is_ok()
    }

    pub fn time_based_counter_at(timestamp: u64, period: u32) -> u64 {
        timestamp / period.max(1) as u64
    }

    pub fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    pub fn from_str_steam(secret: &str) -> Result<Self> {
        Self::from_str(secret, Algorithm::SHA1, Self::STEAM_DEFAULT_DIGITS)
    }

    pub fn from_str_with_defaults(secret: &str) -> Result<Self> {
        Ok(Self::from_bytes_with_defaults(decode_secret(secret)?))
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(secret: &str, algorithm: Algorithm, digits: u32) -> Result<Self> {
        Ok(Self::from_bytes(decode_secret(secret)?, algorithm, digits))
    }

    pub fn from_bytes_with_defaults(secret: impl AsRef<[u8]>) -> Self {
        Self::from_bytes(secret, Algorithm::default(), Self::DEFAULT_DIGITS)
    }

    pub fn from_bytes(secret: impl AsRef<[u8]>, algorithm: Algorithm, digits: u32) -> Self {
        Self {
            secret: secret.as_ref().to_owned(),
            algorithm,
            digits,
        }
    }

    pub fn digits(&self) -> u32 {
        self.digits
    }

    /// RFC 4226 HOTP.
    pub fn hotp(&self, counter: u64) -> Result<u32> {
        if self.digits == 0 || self.digits > 9 {
            anyhow::bail!("Unsupported number of digits: {}", self.digits);
        }
        let digest = encode_digest(&calc_digest(&self.secret, counter, self.algorithm))?;
        Ok(digest % 10_u32.pow(self.digits))
    }

    pub fn hotp_formatted(&self, counter: u64) -> Result<String> {
        self.hotp(counter).map(|d| format(d, self.digits as usize))
    }

    pub fn totp_at(&self, timestamp: u64, period: Option<u32>) -> Result<u32> {
        self.hotp(Self::time_based_counter_at(
            timestamp,
            period.unwrap_or(Self::DEFAULT_PERIOD),
        ))
    }

    pub fn totp_formatted_at(&self, timestamp: u64, period: Option<u32>) -> Result<String> {
        self.hotp_formatted(Self::time_based_counter_at(
            timestamp,
            period.unwrap_or(Self::DEFAULT_PERIOD),
        ))
    }

    pub fn totp_formatted(&self, period: Option<u32>) -> Result<String> {
        self.totp_formatted_at(Self::now(), period)
    }

    /// Steam Guard code. `counter = None` uses the current 30s window.
    pub fn steam(&self, counter: Option<u64>) -> Result<String> {
        let counter = counter.unwrap_or_else(|| {
            Self::time_based_counter_at(Self::now(), Self::STEAM_DEFAULT_PERIOD)
        });
        let mut full_token = encode_digest(&calc_digest(&self.secret, counter, Algorithm::SHA1))?;
        let total = Self::STEAM_CHARS.len() as u32;
        let mut code = String::new();
        for _ in 0..Self::STEAM_DEFAULT_DIGITS {
            code.push(Self::STEAM_CHARS[(full_token % total) as usize] as char);
            full_token /= total;
        }
        Ok(code)
    }

    /// Base32 (no padding) encoding of the secret, as upstream stores it.
    pub fn secret(&self) -> String {
        BASE32_NOPAD.encode(&self.secret)
    }
}

/// Decodes an RFC 4648 base32 secret (spaces ignored, case-insensitive).
pub fn decode_secret(secret: &str) -> Result<Vec<u8>> {
    let secret = secret.trim().replace(' ', "").to_ascii_uppercase();
    BASE32_NOPAD
        .decode(secret.as_bytes())
        .map_err(|_| anyhow!("Invalid Input"))
}

/// Groups digits in threes from the right: `123 456`, `01 234 567`.
pub fn format(code: u32, digits: usize) -> String {
    let padded = format!("{code:0digits$}");
    let mut out = String::new();
    for (idx, ch) in padded.chars().enumerate() {
        if (digits - idx).is_multiple_of(3) && (digits - idx) != 0 && idx != 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn calc_digest(secret: &[u8], counter: u64, algorithm: Algorithm) -> Vec<u8> {
    let msg = counter.to_be_bytes();
    macro_rules! sign {
        ($h:ty) => {{
            let mut mac = <Hmac<$h>>::new_from_slice(secret).expect("HMAC takes any key size");
            mac.update(&msg);
            mac.finalize().into_bytes().to_vec()
        }};
    }
    match algorithm {
        Algorithm::SHA1 => sign!(sha1::Sha1),
        Algorithm::SHA256 => sign!(sha2::Sha256),
        Algorithm::SHA512 => sign!(sha2::Sha512),
    }
}

fn encode_digest(digest: &[u8]) -> Result<u32> {
    let offset = match digest.last() {
        Some(x) => (*x & 0xf) as usize,
        None => anyhow::bail!("Invalid digest"),
    };
    let bytes: [u8; 4] = digest
        .get(offset..offset + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| anyhow!("Invalid digest"))?;
    Ok(u32::from_be_bytes(bytes) & 0x7fff_ffff)
}

// Vectors copied verbatim from upstream src/models/otp.rs (which credits andOTP).
#[cfg(test)]
mod tests {
    use super::{Algorithm, OTP, format};

    #[test]
    fn totp() {
        let secret_sha1 = b"12345678901234567890";
        let secret_sha256 = b"12345678901234567890123456789012";
        let secret_sha512 = b"1234567890123456789012345678901234567890123456789012345678901234";

        let otp1 = OTP::from_bytes(secret_sha1, Algorithm::SHA1, 8);
        let otp2 = OTP::from_bytes(secret_sha256, Algorithm::SHA256, 8);
        let otp3 = OTP::from_bytes(secret_sha512, Algorithm::SHA512, 8);

        let counter1 = 59 / OTP::DEFAULT_PERIOD as u64;
        assert_eq!(Some(94287082), otp1.hotp(counter1).ok());
        assert_eq!(Some(46119246), otp2.hotp(counter1).ok());
        assert_eq!(Some(90693936), otp3.hotp(counter1).ok());

        let counter2 = 1111111109 / OTP::DEFAULT_PERIOD as u64;
        assert_eq!(Some(7081804), otp1.hotp(counter2).ok());
        assert_eq!(Some(68084774), otp2.hotp(counter2).ok());
        assert_eq!(Some(25091201), otp3.hotp(counter2).ok());

        let counter3 = 1111111111 / OTP::DEFAULT_PERIOD as u64;
        assert_eq!(Some(14050471), otp1.hotp(counter3).ok());
        assert_eq!(Some(67062674), otp2.hotp(counter3).ok());
        assert_eq!(Some(99943326), otp3.hotp(counter3).ok());

        let counter4 = 1234567890 / OTP::DEFAULT_PERIOD as u64;
        assert_eq!(Some(89005924), otp1.hotp(counter4).ok());
        assert_eq!(Some(91819424), otp2.hotp(counter4).ok());
        assert_eq!(Some(93441116), otp3.hotp(counter4).ok());

        let counter5 = 2000000000 / OTP::DEFAULT_PERIOD as u64;
        assert_eq!(Some(69279037), otp1.hotp(counter5).ok());
        assert_eq!(Some(90698825), otp2.hotp(counter5).ok());
        assert_eq!(Some(38618901), otp3.hotp(counter5).ok());

        let counter6 = 20000000000 / OTP::DEFAULT_PERIOD as u64;
        assert_eq!(Some(65353130), otp1.hotp(counter6).ok());
        assert_eq!(Some(77737706), otp2.hotp(counter6).ok());
        assert_eq!(Some(47863826), otp3.hotp(counter6).ok());
    }

    #[test]
    fn hotp() {
        let otp = OTP::from_str_with_defaults("BASE32SECRET3232").unwrap();
        assert_eq!(otp.hotp(0).ok(), Some(260182));
        assert_eq!(otp.hotp(1).ok(), Some(55283));
        assert_eq!(otp.hotp(1401).ok(), Some(316439));

        let otp = OTP::from_bytes_with_defaults(b"12345678901234567890");
        assert_eq!(Some(755224), otp.hotp(0).ok(),);
        assert_eq!(Some(287082), otp.hotp(1).ok());
        assert_eq!(Some(359152), otp.hotp(2).ok());
        assert_eq!(Some(969429), otp.hotp(3).ok());
        assert_eq!(Some(338314), otp.hotp(4).ok());
        assert_eq!(Some(254676), otp.hotp(5).ok());
        assert_eq!(Some(287922), otp.hotp(6).ok());
        assert_eq!(Some(162583), otp.hotp(7).ok());
        assert_eq!(Some(399871), otp.hotp(8).ok());
        assert_eq!(Some(520489), otp.hotp(9).ok());
    }

    #[test]
    fn steam() {
        let token = OTP::from_str_steam("BASE32SECRET3232").unwrap();
        assert_eq!(token.steam(Some(0)).ok(), Some("2TC8B".into()));
        assert_eq!(token.steam(Some(1)).ok(), Some("YKKK4".into()));
    }

    #[test]
    fn otp_format() {
        assert_eq!(format(1234, 5), "01 234");
        assert_eq!(format(1234, 6), "001 234");
        assert_eq!(format(123456, 6), "123 456");
        assert_eq!(format(1234, 7), "0 001 234");
        assert_eq!(format(1234567, 8), "01 234 567");
        assert_eq!(format(12345678, 8), "12 345 678");
    }
}
