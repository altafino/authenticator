//! Prints codes for fixed secrets and a fixed timestamp (M1 demo).
//! `cargo run -p authenticator-core --example demo`
use authenticator_core::{Algorithm, OTP};

fn main() {
    let t = 1_111_111_109u64;
    let sha1 = OTP::from_bytes(b"12345678901234567890", Algorithm::SHA1, 8);
    println!("TOTP sha1/8 @ {t}: {}", sha1.totp_formatted_at(t, Some(30)).unwrap());
    let six = OTP::from_str_with_defaults("JBSWY3DPEHPK3PXP").unwrap();
    println!("TOTP sha1/6 JBSWY3DPEHPK3PXP @ {t}: {}", six.totp_formatted_at(t, Some(30)).unwrap());
    let steam = OTP::from_str_steam("BASE32SECRET3232").unwrap();
    println!("Steam BASE32SECRET3232 counter 0: {}", steam.steam(Some(0)).unwrap());
}
