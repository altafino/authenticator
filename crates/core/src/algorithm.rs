//! OTP method and HMAC algorithm enums.
//!
//! Ported from GNOME Authenticator `src/models/algorithm.rs` (GPL-3.0-or-later).
//! Parsing is case-insensitive (the shipped DB mixes `TOTP`/`totp`), and
//! `Display` writes lowercase exactly like upstream, so rows we write are
//! indistinguishable from rows the GNOME app writes.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Default, Eq, PartialEq, Clone, Copy, Hash)]
pub enum Method {
    #[default]
    TOTP,
    HOTP,
    Steam,
}

impl Method {
    pub fn is_time_based(self) -> bool {
        matches!(self, Self::TOTP | Self::Steam)
    }

    pub fn is_event_based(self) -> bool {
        matches!(self, Self::HOTP)
    }
}

impl FromStr for Method {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_ref() {
            "totp" | "otp" => Ok(Self::TOTP),
            "hotp" => Ok(Self::HOTP),
            "steam" => Ok(Self::Steam),
            _ => anyhow::bail!("Unsupported Method"),
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TOTP => "totp",
            Self::HOTP => "hotp",
            Self::Steam => "steam",
        })
    }
}

impl Serialize for Method {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Method {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::from_str(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Default, Eq, PartialEq, Clone, Copy, Hash)]
pub enum Algorithm {
    #[default]
    SHA1,
    SHA256,
    SHA512,
}

impl FromStr for Algorithm {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_ref() {
            "sha1" => Ok(Self::SHA1),
            "sha256" => Ok(Self::SHA256),
            "sha512" => Ok(Self::SHA512),
            _ => anyhow::bail!("Unsupported HMAC-algorithm"),
        }
    }
}

impl fmt::Display for Algorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SHA1 => "sha1",
            Self::SHA256 => "sha256",
            Self::SHA512 => "sha512",
        })
    }
}

impl Serialize for Algorithm {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Algorithm {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::from_str(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_case_from_shipped_db() {
        assert_eq!("TOTP".parse::<Method>().unwrap(), Method::TOTP);
        assert_eq!("totp".parse::<Method>().unwrap(), Method::TOTP);
        assert_eq!("steam".parse::<Method>().unwrap(), Method::Steam);
        assert_eq!("SHA1".parse::<Algorithm>().unwrap(), Algorithm::SHA1);
        assert_eq!(Method::TOTP.to_string(), "totp");
        assert_eq!(Algorithm::SHA512.to_string(), "sha512");
    }
}
