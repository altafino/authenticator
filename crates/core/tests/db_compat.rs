//! M2: DB write-compatibility with GNOME Authenticator.
//!
//! Runs against (a) a fresh DB built from the embedded upstream migrations and
//! (b) if `AUTHENTICATOR_TEST_DB` points to a GNOME DB, a temp COPY of it.
//! The original file is never opened for writing.

use authenticator_core::{
    Algorithm, Method, OTP,
    backup::{self, ExportFormat, ImportOutcome},
    db::Db,
    secrets::{GNOME_APP_ID, SecretStore, memory::MemoryBackend},
};
use rusqlite::Connection;

fn mem_store() -> SecretStore {
    SecretStore::new(Box::new(MemoryBackend::default()), GNOME_APP_ID)
}

/// sqlite_master DDL + migration rows + journal mode: everything a write must not change.
fn fingerprint(path: &std::path::Path) -> (Vec<(String, String)>, Vec<String>, String) {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let ddl = c
        .prepare("SELECT name, coalesce(sql,'') FROM sqlite_master WHERE name != 'sqlite_sequence' ORDER BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mig = c
        .prepare("SELECT version FROM __diesel_schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let jm = c.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
    (ddl, mig, jm)
}

fn dbs() -> Vec<(String, tempfile::TempDir, std::path::PathBuf)> {
    let mut out = Vec::new();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("authenticator.db");
    Db::create(&p).unwrap();
    out.push(("fresh".into(), dir, p));
    if let Ok(src) = std::env::var("AUTHENTICATOR_TEST_DB") {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("authenticator.db");
        std::fs::copy(&src, &p).unwrap();
        out.push(("real-copy".into(), dir, p));
    }
    out
}

#[test]
fn fresh_db_matches_upstream_contract() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("authenticator.db");
    let db = Db::create(&p).unwrap();
    let r = db.schema_report().unwrap();
    assert!(r.is_compatible(), "{r:?}");
    assert_eq!(r.known_migrations.len(), 7);
    assert_eq!(r.journal_mode, "delete");
    let providers = db.providers().unwrap();
    assert!(providers.len() > 1000, "seeded providers: {}", providers.len());
    let steam = db.find_provider_by_name("Steam").unwrap().unwrap();
    assert_eq!((steam.method, steam.digits), (Method::Steam, 5));
    let gnome = db.find_provider_by_name("GNOME").unwrap().unwrap();
    assert_eq!(gnome.website.as_deref(), Some("https://sso.gnome.org"));
}

#[test]
fn writes_keep_schema_and_mirror_upstream() {
    for (label, _dir, path) in dbs() {
        let before = fingerprint(&path);
        let db = Db::open(&path).unwrap();
        assert!(!db.is_read_only(), "{label}");
        let n_accounts = db.accounts().unwrap().len();
        let store = mem_store();

        // New provider: written lowercase like upstream Display.
        let p = db
            .find_or_create_provider("Zz Test Co", Some(60), Method::HOTP, None, Algorithm::SHA256, Some(8), Some(5), None, None)
            .unwrap();
        let raw: (String, String) = Connection::open(&path)
            .unwrap()
            .query_row("SELECT method, algorithm FROM providers WHERE id = ?1", [p.id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(raw, ("hotp".into(), "sha256".into()), "{label}");

        // Existing provider is matched by name and patched in place (upstream find_or_create).
        let again = db
            .find_or_create_provider("Zz Test Co", None, Method::HOTP, Some("https://x".into()), Algorithm::SHA256, Some(7), None, None, None)
            .unwrap();
        assert_eq!(again.id, p.id);
        assert_eq!(again.digits, 7);
        assert_eq!(again.period, 60, "unspecified period kept");
        assert_eq!(again.website, None, "backup-restore patch leaves website untouched");

        // Account create / HOTP counter / rename / move / delete.
        let token_id = store.store_token("Zz Test Co - bob", "JBSWY3DPEHPK3PXP").unwrap();
        let a = db.create_account("bob", &token_id, None, &again).unwrap();
        assert_eq!(a.counter, 5, "{label}: defaults to provider.default_counter");
        assert_eq!(db.increment_counter(a.id).unwrap(), 6);
        db.rename_account(a.id, "bobby").unwrap();
        assert_eq!(db.account(a.id).unwrap().unwrap().name, "bobby");
        assert!(db.delete_provider(p.id).is_err(), "provider with accounts is protected");
        db.delete_account(a.id).unwrap();
        store.remove_token(&token_id).unwrap();
        db.delete_provider(p.id).unwrap();
        assert_eq!(db.accounts().unwrap().len(), n_accounts);
        drop(db);

        assert_eq!(fingerprint(&path), before, "{label}: schema/migrations/journal changed");
    }
}

#[test]
fn unknown_newer_migration_opens_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("authenticator.db");
    drop(Db::create(&p).unwrap());
    Connection::open(&p)
        .unwrap()
        .execute("INSERT INTO __diesel_schema_migrations (version) VALUES ('29990101000000')", [])
        .unwrap();
    let db = Db::open(&p).unwrap();
    assert!(db.is_read_only());
    assert!(db.rename_account(1, "x").is_err());
}

#[test]
fn export_import_roundtrip_dedupe_and_adopt() {
    // GNOME side: a DB with accounts whose secrets live in "their" store.
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("authenticator.db");
    let db = Db::create(&p).unwrap();
    let theirs = mem_store();
    let secrets = ["JBSWY3DPEHPK3PXP", "HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ", "BASE32SECRET3232"];
    for (i, s) in secrets.iter().enumerate() {
        let provider = if i == 2 { "Steam" } else { "GitLab" };
        let prov = db.find_provider_by_name(provider).unwrap().unwrap();
        let id = theirs.store_token("x", s).unwrap();
        db.create_account(&format!("user{i}"), &id, None, &prov).unwrap();
    }
    let rows_before = db.accounts().unwrap().len();

    // Their export (encrypted Aegis), as the GNOME app would produce it.
    let (entries, missing) = backup::export_entries(&db, &theirs).unwrap();
    assert_eq!((entries.len(), missing.len()), (3, 0));
    let file = backup::export(ExportFormat::Aegis, &entries, Some("pw")).unwrap();

    // Our side: same shared DB, empty store → every secret is ADOPTED, no new rows.
    let ours = mem_store();
    let (fmt, items) = backup::parse_auto(&file, Some("pw")).unwrap();
    assert_eq!(fmt, "aegis");
    let res = backup::import(&db, &ours, &items).unwrap();
    assert!(res.iter().all(|r| r.outcome == ImportOutcome::Adopted), "{res:?}");
    assert_eq!(db.accounts().unwrap().len(), rows_before);
    for a in db.accounts().unwrap() {
        assert!(ours.token(&a.token_id).unwrap().is_some());
    }
    // Codes identical to what their secrets give.
    let steam_row = db.accounts().unwrap().into_iter().find(|a| a.name == "user2").unwrap();
    let s = ours.token(&steam_row.token_id).unwrap().unwrap();
    assert_eq!(OTP::from_str_steam(&s).unwrap().steam(Some(0)).unwrap(), "2TC8B");

    // Importing again: dedupe → Skipped.
    let res = backup::import(&db, &ours, &items).unwrap();
    assert!(res.iter().all(|r| r.outcome == ImportOutcome::Skipped), "{res:?}");

    // Into a separate fresh DB: CREATED via upstream restore path.
    let dir2 = tempfile::tempdir().unwrap();
    let db2 = Db::create(dir2.path().join("a.db")).unwrap();
    let res = backup::import(&db2, &mem_store(), &items).unwrap();
    assert!(res.iter().all(|r| r.outcome == ImportOutcome::Created), "{res:?}");
    assert_eq!(db2.accounts().unwrap().len(), 3);

    // Plain formats parse back too.
    for f in [ExportFormat::Aegis, ExportFormat::AndOtp, ExportFormat::OtpauthList] {
        let data = backup::export(f, &entries, None).unwrap();
        let (_, back) = backup::parse_auto(&data, None).unwrap();
        assert_eq!(back.len(), 3, "{f:?}");
        let mut got: Vec<_> = back.iter().map(|i| i.secret.clone()).collect();
        got.sort();
        let mut want: Vec<_> = secrets.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(got, want, "{f:?}");
    }
}
