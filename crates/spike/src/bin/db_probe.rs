//! M0: open a GNOME Authenticator DB read-only, print accounts joined to
//! providers (no secrets exist in the DB), and diff the schema against the
//! expected upstream DDL + migration rows. Exit code 1 on drift.
//!
//! Usage: db_probe <path-to-authenticator.db>   (run it on a copy)

use authenticator_core::db::Db;

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: db_probe <authenticator.db>"))?;
    let db = Db::open_read_only(&path)?;
    let report = db.schema_report()?;
    let providers = db.providers()?;
    let accounts = db.accounts()?;

    println!("db: {path}");
    println!("providers: {}", providers.len());
    println!("accounts: {}", accounts.len());
    for a in &accounts {
        let p = providers.iter().find(|p| p.id == a.provider_id);
        match p {
            Some(p) => println!(
                "  #{:<4} {:<28} {:<36} {} {} {}d {}s ctr={} token_id={}…",
                a.id,
                p.name,
                a.name,
                p.method,
                p.algorithm,
                p.digits,
                p.period,
                a.counter,
                &a.token_id[..a.token_id.len().min(32)]
            ),
            None => println!("  #{} {} ORPHAN provider_id={}", a.id, a.name, a.provider_id),
        }
    }
    println!("journal_mode: {}", report.journal_mode);
    println!("migrations (known, applied): {:?}", report.known_migrations);
    println!("migrations missing: {:?}", report.missing_migrations);
    println!("migrations unknown/newer: {:?}", report.unknown_migrations);
    if report.column_drift.is_empty() {
        println!("schema: OK (matches upstream DDL)");
    } else {
        for d in &report.column_drift {
            println!("schema DRIFT: {d}");
        }
    }
    if !report.is_compatible() {
        std::process::exit(1);
    }
    Ok(())
}
