//! M0 Tier 2 spike (read-only, prints no secrets).
//!
//! Hypothesis (b): the GNOME secret portal (gnome-keyring) keeps the per-app
//! master secret in the *host* login keyring under `{app_id: <flatpak id>}`.
//! A host process can read it and unlock a COPY of the flatpak's
//! `default.keyring` with `oo7::file::UnlockedKeyring::load`, i.e. adopt the
//! existing secrets without a same-id flatpak.
//!
//! Usage: keyring_probe <copy-of-default.keyring> <copy-of-authenticator.db>

use std::collections::HashMap;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (keyring_path, db_path) = (&args[1], &args[2]);
    let app_id = "com.belmoussaoui.Authenticator";

    // 1. Look for the portal's per-app key in the host Secret Service.
    let service = oo7::dbus::Service::new().await?;
    let collection = service.default_collection().await?;
    let attrs = HashMap::from([("app_id", app_id)]);
    let items = collection.search_items(&attrs).await?;
    println!("host items with app_id={app_id}: {}", items.len());
    let Some(item) = items.first() else {
        println!("VERDICT(b): no portal key found in host keyring");
        return Ok(());
    };
    if item.is_locked().await? {
        item.unlock(None).await?;
    }
    let keys: Vec<String> = item.attributes().await?.into_keys().collect();
    let secret = item.secret().await?;
    println!(
        "portal key: label={:?} attribute keys={:?} secret_len={}",
        item.label().await?,
        keys,
        secret.len()
    );

    // 2. Unlock the COPY of the flatpak file keyring with it.
    let keyring = match oo7::file::UnlockedKeyring::load(keyring_path, secret).await {
        Ok(k) => k,
        Err(e) => {
            println!("VERDICT(b): load failed: {e}");
            return Ok(());
        }
    };
    let all = keyring.items().await?;
    let ok: Vec<&oo7::file::UnlockedItem> = all.iter().filter_map(|r| r.as_ref().ok()).map(|i| i.as_unlocked()).collect();
    println!("file keyring items: {} ({} decrypted OK)", all.len(), ok.len());

    // 3. Check decrypted tokens against DB token_ids (argon2 verify only).
    let conn = rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = conn.prepare("SELECT token_id FROM accounts")?;
    let ids: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut matched = 0;
    for id in &ids {
        let hit = ok.iter().find(|i| {
            i.attributes().get("type").map(|v| v.as_str()) == Some("token")
                && i.attributes().get("token_id") == Some(id)
        });
        if let Some(i) = hit {
            let secret = i.secret();
            let token = String::from_utf8(hex::decode(&*secret)?)?;
            if argon2::verify_encoded(id, token.as_bytes()).unwrap_or(false) {
                matched += 1;
            }
        }
    }
    println!("DB accounts: {}, tokens found + argon2-verified: {matched}", ids.len());
    println!(
        "VERDICT(b): {}",
        if matched == ids.len() { "WORKS — all secrets adoptable from host process" } else { "PARTIAL/FAILED" }
    );
    Ok(())
}
