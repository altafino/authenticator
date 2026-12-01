//! Core logic for altafino/authenticator: a Tauri port of GNOME Authenticator
//! that is data-compatible with it. No UI code lives here.
//!
//! Copyright notice: large parts are ported from GNOME Authenticator
//! (<https://gitlab.gnome.org/World/Authenticator>, GPL-3.0-or-later). See NOTICE.

pub mod algorithm;
pub mod backup;
pub mod db;
pub mod otp;
pub mod otp_uri;
pub mod secrets;

pub use algorithm::{Algorithm, Method};
pub use otp::OTP;
pub use otp_uri::OTPUri;
