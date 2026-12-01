//! Read/write access to GNOME Authenticator's `authenticator.db`.
//!
//! Contract (see docs/upstream-notes.md):
//! - Never add migrations, never alter schema or `__diesel_schema_migrations`.
//! - Never change `journal_mode` (upstream uses the default rollback journal).
//! - Writes mirror upstream diesel code in `src/models/{account,provider,providers}.rs`.
//! - A DB carrying a migration version newer than we know opens read-only.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, OptionalExtension, config::DbConfig, params};
use serde::Serialize;

use crate::{Algorithm, Method, OTP};

/// Upstream migrations, embedded verbatim (GNOME Authenticator `migrations/`).
pub const MIGRATIONS: &[(&str, &str)] = &[
    ("20190902103718", include_str!("../migrations/2019-09-02-103718_create_accounts/up.sql")),
    ("20190902123920", include_str!("../migrations/2019-09-02-123920_create_providers/up.sql")),
    ("20190902132153", include_str!("../migrations/2019-09-02-132153_fill_providers/up.sql")),
    ("20210123022153", include_str!("../migrations/2021-01-23-022153_steam_provider/up.sql")),
    ("20221227101550", include_str!("../migrations/2022-12-27-101550_update_providers/up.sql")),
    ("20221227120050", include_str!("../migrations/2022-12-27-120050_fix_nintendo_website/up.sql")),
    ("20250301145637", include_str!("../migrations/2025-03-01-145637_gnome_sso_provider/up.sql")),
];

/// The table diesel creates to track migrations (diesel_migrations 2.x).
const DIESEL_MIGRATIONS_DDL: &str = "CREATE TABLE IF NOT EXISTS __diesel_schema_migrations (
       version VARCHAR(50) PRIMARY KEY NOT NULL,
       run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);";

/// Expected `PRAGMA table_info` (name, type, notnull, default, pk) per table.
pub const EXPECTED_COLUMNS: &[(&str, &[(&str, &str, bool, Option<&str>, bool)])] = &[
    (
        "accounts",
        &[
            ("id", "INTEGER", true, None, true),
            ("name", "VARCHAR", true, None, false),
            ("counter", "INTEGER", false, Some("1"), false),
            ("token_id", "TEXT", true, None, false),
            ("provider_id", "INTEGER", true, None, false),
        ],
    ),
    (
        "providers",
        &[
            ("id", "INTEGER", true, None, true),
            ("name", "VARCHAR", true, None, false),
            ("website", "VARCHAR", false, None, false),
            ("help_url", "VARCHAR", false, None, false),
            ("image_uri", "VARCHAR", false, None, false),
            ("digits", "INTEGER", false, Some("6"), false),
            ("period", "INTEGER", false, Some("30"), false),
            ("default_counter", "INTEGER", false, Some("1"), false),
            ("algorithm", "VARCHAR", false, Some("\"SHA1\""), false),
            ("method", "VARCHAR", false, Some("\"TOTP\""), false),
        ],
    ),
    (
        "__diesel_schema_migrations",
        &[
            ("version", "VARCHAR(50)", true, None, true),
            ("run_on", "TIMESTAMP", true, Some("CURRENT_TIMESTAMP"), false),
        ],
    ),
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ProviderRow {
    pub id: i64,
    pub name: String,
    pub website: Option<String>,
    pub help_url: Option<String>,
    pub image_uri: Option<String>,
    pub period: u32,
    pub digits: u32,
    pub default_counter: u32,
    pub algorithm: Algorithm,
    pub method: Method,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AccountRow {
    pub id: i64,
    pub name: String,
    pub counter: u32,
    pub token_id: String,
    pub provider_id: i64,
}

/// Mirrors upstream `ProviderPatch`.
#[derive(Debug, Clone)]
pub struct ProviderPatch {
    pub name: String,
    pub website: Option<String>,
    pub help_url: Option<String>,
    pub image_uri: Option<String>,
    pub period: u32,
    pub digits: u32,
    pub default_counter: u32,
    pub algorithm: Algorithm,
    pub method: Method,
    /// Upstream: when restoring a backup, website/help_url/image_uri are left untouched.
    pub is_backup_restore: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SchemaReport {
    pub column_drift: Vec<String>,
    pub known_migrations: Vec<String>,
    pub missing_migrations: Vec<String>,
    pub unknown_migrations: Vec<String>,
    pub journal_mode: String,
}

impl SchemaReport {
    /// Schema matches and every known migration is applied (unknown newer ones are allowed, read-only).
    pub fn is_compatible(&self) -> bool {
        self.column_drift.is_empty() && self.missing_migrations.is_empty()
    }
}

pub struct Db {
    conn: Connection,
    path: PathBuf,
    read_only: bool,
}

/// `$XDG_DATA_HOME/authenticator/authenticator.db` (upstream DB_PATH).
pub fn default_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("authenticator").join("authenticator.db"))
}

/// The Flathub GNOME Authenticator's DB on Linux.
pub fn flatpak_path() -> Option<PathBuf> {
    home_dir().map(|h| {
        h.join(".var/app/com.belmoussaoui.Authenticator/data/authenticator/authenticator.db")
    })
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn data_dir() -> Option<PathBuf> {
    if let Some(x) = std::env::var_os("XDG_DATA_HOME").filter(|x| !x.is_empty()) {
        return Some(PathBuf::from(x));
    }
    #[cfg(target_os = "macos")]
    return home_dir().map(|h| h.join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    return std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    home_dir().map(|h| h.join(".local/share"))
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    // Upstream SQL uses double-quoted string literals ("SHA1"); allow them
    // even if the bundled SQLite was built with SQLITE_DQS=0.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML, true)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DDL, true)?;
    Ok(())
}

fn row_to_provider(r: &rusqlite::Row<'_>) -> rusqlite::Result<ProviderRow> {
    let algorithm: Option<String> = r.get("algorithm")?;
    let method: Option<String> = r.get("method")?;
    Ok(ProviderRow {
        id: r.get("id")?,
        name: r.get("name")?,
        website: r.get("website")?,
        help_url: r.get("help_url")?,
        image_uri: r.get("image_uri")?,
        period: r
            .get::<_, Option<i64>>("period")?
            .map(|v| v as u32)
            .unwrap_or(OTP::DEFAULT_PERIOD),
        digits: r
            .get::<_, Option<i64>>("digits")?
            .map(|v| v as u32)
            .unwrap_or(OTP::DEFAULT_DIGITS),
        default_counter: r
            .get::<_, Option<i64>>("default_counter")?
            .map(|v| v as u32)
            .unwrap_or(OTP::DEFAULT_COUNTER),
        algorithm: algorithm.and_then(|a| a.parse().ok()).unwrap_or_default(),
        method: method.and_then(|m| m.parse().ok()).unwrap_or_default(),
    })
}

fn row_to_account(r: &rusqlite::Row<'_>) -> rusqlite::Result<AccountRow> {
    Ok(AccountRow {
        id: r.get("id")?,
        name: r.get("name")?,
        counter: r
            .get::<_, Option<i64>>("counter")?
            .map(|v| v as u32)
            .unwrap_or(OTP::DEFAULT_COUNTER),
        token_id: r.get("token_id")?,
        provider_id: r.get("provider_id")?,
    })
}

const PROVIDER_COLS: &str =
    "id, name, website, help_url, image_uri, period, digits, default_counter, algorithm, method";

impl Db {
    /// Open an existing GNOME Authenticator DB. Fails if the schema drifted;
    /// opens read-only if it carries migrations newer than we know.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if !path.exists() {
            bail!("{} does not exist", path.display());
        }
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("opening {}", path.display()))?;
        configure(&conn)?;
        let mut db = Self {
            conn,
            path,
            read_only: false,
        };
        let report = db.schema_report()?;
        if !report.is_compatible() {
            bail!(
                "{} is not a compatible GNOME Authenticator database: {:?}",
                db.path.display(),
                report
            );
        }
        db.read_only = !report.unknown_migrations.is_empty();
        Ok(db)
    }

    /// Open strictly read-only (used by probes and on copies).
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&conn)?;
        Ok(Self {
            conn,
            path,
            read_only: true,
        })
    }

    /// Create a fresh DB exactly as upstream's diesel migrations would.
    pub fn create(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if path.exists() {
            bail!("{} already exists", path.display());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(&path)?;
        configure(&conn)?;
        conn.execute_batch(DIESEL_MIGRATIONS_DDL)?;
        for (version, sql) in MIGRATIONS {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)
                .with_context(|| format!("migration {version}"))?;
            tx.execute(
                "INSERT INTO __diesel_schema_migrations (version) VALUES (?1)",
                [version],
            )?;
            tx.commit()?;
        }
        drop(conn);
        Self::open(path)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn writable(&self) -> Result<()> {
        if self.read_only {
            bail!("database is open read-only (unknown newer migrations or read-only mode)");
        }
        Ok(())
    }

    pub fn schema_report(&self) -> Result<SchemaReport> {
        let mut report = SchemaReport::default();
        for (table, cols) in EXPECTED_COLUMNS {
            let mut stmt = self.conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
            let actual: Vec<(String, String, bool, Option<String>, bool)> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)? != 0,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, i64>(5)? != 0,
                    ))
                })?
                .collect::<rusqlite::Result<_>>()?;
            if actual.is_empty() {
                report.column_drift.push(format!("missing table {table}"));
                continue;
            }
            let expected: Vec<_> = cols
                .iter()
                .map(|(n, t, nn, d, pk)| {
                    (n.to_string(), t.to_string(), *nn, d.map(str::to_string), *pk)
                })
                .collect();
            if actual != expected {
                report
                    .column_drift
                    .push(format!("{table}: expected {expected:?}, got {actual:?}"));
            }
        }
        let applied: Vec<String> = if report
            .column_drift
            .iter()
            .any(|d| d.contains("__diesel_schema_migrations"))
        {
            vec![]
        } else {
            let mut stmt = self
                .conn
                .prepare("SELECT version FROM __diesel_schema_migrations ORDER BY version")?;
            stmt.query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let known: Vec<&str> = MIGRATIONS.iter().map(|(v, _)| *v).collect();
        report.known_migrations = applied
            .iter()
            .filter(|v| known.contains(&v.as_str()))
            .cloned()
            .collect();
        report.missing_migrations = known
            .iter()
            .filter(|v| !applied.iter().any(|a| a == *v))
            .map(|v| v.to_string())
            .collect();
        report.unknown_migrations = applied
            .iter()
            .filter(|v| !known.contains(&v.as_str()))
            .cloned()
            .collect();
        report.journal_mode = self
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        Ok(report)
    }

    // ---- providers -------------------------------------------------------

    pub fn providers(&self) -> Result<Vec<ProviderRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {PROVIDER_COLS} FROM providers ORDER BY id"))?;
        Ok(stmt
            .query_map([], row_to_provider)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn provider(&self, id: i64) -> Result<Option<ProviderRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {PROVIDER_COLS} FROM providers WHERE id = ?1"),
                [id],
                row_to_provider,
            )
            .optional()?)
    }

    /// Upstream `ProvidersModel::find_by_name`: exact, case-sensitive, first match in id order.
    pub fn find_provider_by_name(&self, name: &str) -> Result<Option<ProviderRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {PROVIDER_COLS} FROM providers WHERE name = ?1 ORDER BY id LIMIT 1"),
                [name],
                row_to_provider,
            )
            .optional()?)
    }

    /// Upstream `Provider::create`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_provider(
        &self,
        name: &str,
        period: u32,
        algorithm: Algorithm,
        website: Option<String>,
        method: Method,
        digits: u32,
        default_counter: u32,
        help_url: Option<String>,
        image_uri: Option<String>,
    ) -> Result<ProviderRow> {
        self.writable()?;
        self.conn.execute(
            "INSERT INTO providers (name, period, method, website, algorithm, digits, default_counter, help_url, image_uri)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                name,
                period,
                method.to_string(),
                website,
                algorithm.to_string(),
                digits,
                default_counter,
                help_url,
                image_uri
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.provider(id)?.context("inserted provider vanished")
    }

    /// Upstream `Provider::update`: no-op when nothing changed; when restoring
    /// a backup, website/help_url/image_uri are not written.
    pub fn update_provider(&self, id: i64, patch: &ProviderPatch) -> Result<ProviderRow> {
        self.writable()?;
        let current = self.provider(id)?.context("provider not found")?;
        if patch.name == current.name
            && patch.website == current.website
            && patch.help_url == current.help_url
            && patch.image_uri == current.image_uri
            && patch.period == current.period
            && patch.digits == current.digits
            && patch.default_counter == current.default_counter
            && patch.algorithm == current.algorithm
            && patch.method == current.method
        {
            return Ok(current);
        }
        self.conn.execute(
            "UPDATE providers SET algorithm = ?1, method = ?2, digits = ?3, period = ?4, default_counter = ?5, name = ?6 WHERE id = ?7",
            params![
                patch.algorithm.to_string(),
                patch.method.to_string(),
                patch.digits,
                patch.period,
                patch.default_counter,
                patch.name,
                id
            ],
        )?;
        if !patch.is_backup_restore {
            self.conn.execute(
                "UPDATE providers SET image_uri = ?1, website = ?2, help_url = ?3 WHERE id = ?4",
                params![patch.image_uri, patch.website, patch.help_url, id],
            )?;
        }
        self.provider(id)?.context("provider vanished")
    }

    /// Upstream sets only `image_uri` after a favicon lookup.
    pub fn set_provider_image_uri(&self, id: i64, uri: Option<&str>) -> Result<()> {
        self.writable()?;
        self.conn
            .execute("UPDATE providers SET image_uri = ?1 WHERE id = ?2", params![uri, id])?;
        Ok(())
    }

    /// Upstream `Provider::delete` (UI only offers it for providers without accounts).
    pub fn delete_provider(&self, id: i64) -> Result<()> {
        self.writable()?;
        let n: i64 = self.conn.query_row(
            "SELECT count(*) FROM accounts WHERE provider_id = ?1",
            [id],
            |r| r.get(0),
        )?;
        if n > 0 {
            bail!("provider still has {n} account(s)");
        }
        self.conn.execute("DELETE FROM providers WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Upstream `ProvidersModel::find_or_create`. Matches by name only and
    /// patches the existing provider in place (that is upstream behaviour:
    /// restoring an account with different digits/period changes the shared
    /// provider row).
    #[allow(clippy::too_many_arguments)]
    pub fn find_or_create_provider(
        &self,
        name: &str,
        period: Option<u32>,
        method: Method,
        website: Option<String>,
        algorithm: Algorithm,
        digits: Option<u32>,
        default_counter: Option<u32>,
        help_url: Option<String>,
        image_uri: Option<String>,
    ) -> Result<ProviderRow> {
        match self.find_provider_by_name(name)? {
            Some(p) => self.update_provider(
                p.id,
                &ProviderPatch {
                    name: name.to_owned(),
                    website,
                    help_url,
                    image_uri,
                    period: period.unwrap_or(p.period),
                    digits: digits.unwrap_or(p.digits),
                    default_counter: default_counter.unwrap_or(p.default_counter),
                    algorithm,
                    method,
                    is_backup_restore: true,
                },
            ),
            None => self.create_provider(
                name,
                period.unwrap_or(OTP::DEFAULT_PERIOD),
                algorithm,
                website,
                method,
                digits.unwrap_or(OTP::DEFAULT_DIGITS),
                default_counter.unwrap_or(OTP::DEFAULT_COUNTER),
                help_url,
                image_uri,
            ),
        }
    }

    // ---- accounts --------------------------------------------------------

    pub fn accounts(&self) -> Result<Vec<AccountRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, counter, token_id, provider_id FROM accounts ORDER BY id")?;
        Ok(stmt
            .query_map([], row_to_account)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn account(&self, id: i64) -> Result<Option<AccountRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, name, counter, token_id, provider_id FROM accounts WHERE id = ?1",
                [id],
                row_to_account,
            )
            .optional()?)
    }

    /// Upstream `Account::create` (DB half; the caller stores the secret first
    /// and passes its token_id, like upstream).
    pub fn create_account(
        &self,
        name: &str,
        token_id: &str,
        counter: Option<u32>,
        provider: &ProviderRow,
    ) -> Result<AccountRow> {
        self.writable()?;
        self.conn.execute(
            "INSERT INTO accounts (name, token_id, provider_id, counter) VALUES (?1, ?2, ?3, ?4)",
            params![
                name,
                token_id,
                provider.id,
                counter.unwrap_or(provider.default_counter)
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.account(id)?.context("inserted account vanished")
    }

    pub fn rename_account(&self, id: i64, name: &str) -> Result<()> {
        self.writable()?;
        self.conn
            .execute("UPDATE accounts SET name = ?1 WHERE id = ?2", params![name, id])?;
        Ok(())
    }

    pub fn set_counter(&self, id: i64, counter: u32) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "UPDATE accounts SET counter = ?1 WHERE id = ?2",
            params![counter, id],
        )?;
        Ok(())
    }

    /// Upstream `Account::increment_counter`. Done as one UPDATE so a
    /// concurrent writer cannot make us lose an increment.
    pub fn increment_counter(&self, id: i64) -> Result<u32> {
        self.writable()?;
        self.conn.execute(
            "UPDATE accounts SET counter = counter + 1 WHERE id = ?1",
            [id],
        )?;
        Ok(self.account(id)?.context("account not found")?.counter)
    }

    pub fn set_account_provider(&self, id: i64, provider_id: i64) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "UPDATE accounts SET provider_id = ?1 WHERE id = ?2",
            params![provider_id, id],
        )?;
        Ok(())
    }

    /// Upstream `Account::delete` (DB half; caller removes the secret).
    pub fn delete_account(&self, id: i64) -> Result<()> {
        self.writable()?;
        self.conn.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        Ok(())
    }
}
