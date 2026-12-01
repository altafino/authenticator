//! M4 real-data check (prints no secrets):
//! 1. adopt the GNOME flatpak secrets (portal key + COPY of default.keyring) into a memory store,
//!    against a COPY of the real DB → expect every account adopted;
//! 2. export everything as password-encrypted Aegis;
//! 3. auto-detect + import that file into a brand-new DB with an empty store → expect all created;
//! 4. write {id, secret, algorithm, digits, period, ts, code} for 20 random accounts as JSON to
//!    stdout of a pipe (consumed by an independent HMAC checker, never shown).
//!
//! Usage: real_roundtrip <db-copy> <workdir>   (JSON for the checker goes to <workdir>/check.json, mode 600)
use authenticator_core::{
    Method, OTP,
    backup::{self, ExportFormat, ImportOutcome},
    db::Db,
    secrets::{GNOME_APP_ID, SecretStore, gnome_flatpak, memory::MemoryBackend},
};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (db_copy, work) = (&args[1], std::path::Path::new(&args[2]));
    let db = Db::open(db_copy)?;
    let ours = SecretStore::new(Box::new(MemoryBackend::default()), GNOME_APP_ID);
    let report = gnome_flatpak::adopt(&db, &ours, true)?;
    println!("adopt: {report:?}");

    let (entries, missing) = backup::export_entries(&db, &ours)?;
    println!("export entries: {}, missing: {}", entries.len(), missing.len());
    let file = backup::export(ExportFormat::Aegis, &entries, Some("roundtrip-pw"))?;
    let (fmt, items) = backup::parse_auto(&file, Some("roundtrip-pw"))?;
    println!("re-parsed {} items as {fmt}", items.len());

    let fresh_path = work.join("fresh.db");
    let _ = std::fs::remove_file(&fresh_path);
    let fresh = Db::create(&fresh_path)?;
    let store2 = SecretStore::new(Box::new(MemoryBackend::default()), GNOME_APP_ID);
    let res = backup::import(&fresh, &store2, &items)?;
    let count = |o| res.iter().filter(|r| r.outcome == o).count();
    println!(
        "import into fresh DB: created {}, adopted {}, skipped {}, failed {}",
        count(ImportOutcome::Created), count(ImportOutcome::Adopted), count(ImportOutcome::Skipped), count(ImportOutcome::Failed)
    );
    for r in res.iter().filter(|r| r.outcome == ImportOutcome::Failed) {
        println!("  failed: {:?}", r.error);
    }

    // 20 pseudo-random accounts from the fresh DB, codes from OUR engine.
    let accounts = fresh.accounts()?;
    let providers = fresh.providers()?;
    let tokens: std::collections::HashMap<_, _> = store2.all_tokens()?.into_iter().collect();
    let ts = OTP::now();
    let mut out = Vec::new();
    let mut seed = ts;
    let mut picked = std::collections::BTreeSet::new();
    while picked.len() < 20.min(accounts.len()) {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        picked.insert((seed >> 33) as usize % accounts.len());
    }
    for i in picked {
        let a = &accounts[i];
        let p = providers.iter().find(|p| p.id == a.provider_id).unwrap();
        let secret = &tokens[&a.token_id];
        let code = match p.method {
            Method::Steam => OTP::from_str_steam(secret)?.steam(Some(ts / 30))?,
            Method::HOTP => OTP::from_str(secret, p.algorithm, p.digits)?.hotp(a.counter as u64)?.to_string(),
            Method::TOTP => OTP::from_str(secret, p.algorithm, p.digits)?.totp_at(ts, Some(p.period))?.to_string(),
        };
        out.push(serde_json::json!({"id": a.id, "secret": secret, "method": p.method.to_string(),
            "algorithm": p.algorithm.to_string(), "digits": p.digits, "period": p.period,
            "counter": a.counter, "ts": ts, "code": code}));
    }
    let path = work.join("check.json");
    {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?;
        f.write_all(serde_json::to_string(&out)?.as_bytes())?;
    }
    println!("wrote {} samples for the independent checker", out.len());
    Ok(())
}
