//! Real OS secret-store round trip. Ignored by default (needs a session keyring);
//! CI runs it with `--ignored` on Linux (gnome-keyring), macOS and Windows.
//! Uses its own `application` value, so it never touches real Authenticator items.
use authenticator_core::secrets::SecretStore;

#[test]
#[ignore]
fn platform_store_roundtrip() {
    let s = SecretStore::platform_with_application("com.altafino.authenticator.ci-test").unwrap();
    println!("backend: {}", s.backend_name());
    let id = s.store_token("CI - roundtrip", "JBSWY3DPEHPK3PXP").unwrap();
    assert_eq!(s.token(&id).unwrap().as_deref(), Some("JBSWY3DPEHPK3PXP"));
    assert!(s.token_exists("JBSWY3DPEHPK3PXP").unwrap());
    assert!(s.all_tokens().unwrap().iter().any(|(t, _)| t == &id));
    s.remove_token(&id).unwrap();
    assert_eq!(s.token(&id).unwrap(), None);

    s.set_password("ci-pw").unwrap();
    assert!(s.is_current_password("ci-pw").unwrap());
    s.reset_password().unwrap();
    assert!(!s.has_password().unwrap());
}
