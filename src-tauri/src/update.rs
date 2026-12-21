//! About-dialog facts (how the app was installed) and the update check against GitHub's latest release.
//!
//! The check sends one anonymous GET to GitHub's public API; nothing about the user or their accounts is sent.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::state::{err, CmdResult};

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/altafino/authenticator/releases/latest";

/// How this copy of the app was installed; decides how it can be updated.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InstallKind {
    Appimage,
    Flatpak,
    /// Arch/Manjaro package built from `packaging/arch/PKGBUILD` (or `make install`).
    Arch,
    Deb,
    Rpm,
    Dmg,
    Msi,
    /// Run from a cargo `target/` directory.
    Dev,
    Other,
}

#[derive(Serialize)]
pub struct AboutInfo {
    version: String,
    install_kind: InstallKind,
    os: &'static str,
    arch: &'static str,
}

#[tauri::command]
pub fn about_info(app: AppHandle) -> AboutInfo {
    AboutInfo {
        version: app.package_info().version.to_string(),
        install_kind: install_kind(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    }
}

fn install_kind() -> InstallKind {
    static KIND: OnceLock<InstallKind> = OnceLock::new();
    *KIND.get_or_init(|| {
        let exe = std::env::current_exe().ok();
        let flatpak = std::env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists();
        let appimage = std::env::var_os("APPIMAGE").is_some();
        let dev = exe.as_deref().is_some_and(is_cargo_target);
        let package = if cfg!(target_os = "linux") && !flatpak && !appimage && !dev {
            exe.as_deref().and_then(owning_package)
        } else {
            None
        };
        classify(std::env::consts::OS, appimage, flatpak, dev, package)
    })
}

/// Pure decision, kept separate from the probing so it can be tested.
fn classify(os: &str, appimage: bool, flatpak: bool, dev: bool, package: Option<InstallKind>) -> InstallKind {
    if dev {
        return InstallKind::Dev;
    }
    match os {
        "linux" if flatpak => InstallKind::Flatpak,
        "linux" if appimage => InstallKind::Appimage,
        "linux" => package.unwrap_or(InstallKind::Other),
        "macos" => InstallKind::Dmg,
        "windows" => InstallKind::Msi,
        _ => InstallKind::Other,
    }
}

fn is_cargo_target(exe: &Path) -> bool {
    let parts: Vec<_> = exe.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    parts.windows(2).any(|w| w[0] == "target" && (w[1] == "debug" || w[1] == "release"))
}

/// Asks the system package managers which one owns the running binary.
fn owning_package(exe: &Path) -> Option<InstallKind> {
    let owns = |cmd: &str, args: &[&str]| {
        std::process::Command::new(cmd)
            .args(args)
            .arg(exe)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if owns("pacman", &["-Qqo"]) {
        Some(InstallKind::Arch)
    } else if owns("dpkg", &["-S"]) {
        Some(InstallKind::Deb)
    } else if owns("rpm", &["-qf"]) {
        Some(InstallKind::Rpm)
    } else {
        None
    }
}

// ---------------------------------------------------------------- update check

#[derive(Serialize, Debug, PartialEq)]
pub struct UpdateCheck {
    current: String,
    latest: String,
    /// The latest release is newer than the running version.
    newer: bool,
    /// The release page on GitHub.
    url: String,
    /// RFC 3339 timestamp, when GitHub gives one.
    published_at: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    published_at: Option<String>,
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> CmdResult<UpdateCheck> {
    let current = app.package_info().version.to_string();
    let client = reqwest::Client::builder()
        .user_agent(concat!("altafino-authenticator/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(err)?;
    let resp = client
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Couldn't reach GitHub: {e}"))?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err("No published release was found on GitHub".into());
    }
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("GitHub is limiting requests right now; try again later".into());
    }
    if !status.is_success() {
        return Err(format!("GitHub answered {status}"));
    }
    let body = resp.text().await.map_err(err)?;
    evaluate(&current, &body)
}

fn evaluate(current: &str, body: &str) -> CmdResult<UpdateCheck> {
    let rel: GhRelease = serde_json::from_str(body).map_err(|e| format!("Unexpected answer from GitHub: {e}"))?;
    let latest = rel.tag_name.trim_start_matches('v').to_string();
    let newer = parse_version(&latest).ok_or_else(|| format!("Unrecognised release tag {:?}", rel.tag_name))?
        > parse_version(current).ok_or_else(|| format!("Unrecognised app version {current:?}"))?;
    Ok(UpdateCheck { current: current.to_string(), latest, newer, url: rel.html_url, published_at: rel.published_at })
}

/// `1.2.3`, `v1.2.3` or `1.2.3-rc.1` → (1, 2, 3). Pre-release suffixes are ignored: GitHub's
/// "latest release" never points at a pre-release.
fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare_numerically() {
        assert_eq!(parse_version("0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("v1.10.3"), Some((1, 10, 3)));
        assert_eq!(parse_version("1.2.3-rc.1"), Some((1, 2, 3)));
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("one.two.three"), None);
    }

    fn release(tag: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/altafino/authenticator/releases/tag/{tag}","published_at":"2026-12-21T07:02:55Z","body":"notes","assets":[]}}"#
        )
    }

    #[test]
    fn newer_release_is_reported() {
        let r = evaluate("0.2.0", &release("v0.3.0")).unwrap();
        assert!(r.newer);
        assert_eq!(r.latest, "0.3.0");
        assert_eq!(r.url, "https://github.com/altafino/authenticator/releases/tag/v0.3.0");
        assert_eq!(r.published_at.as_deref(), Some("2026-12-21T07:02:55Z"));
    }

    #[test]
    fn same_or_older_release_is_not_an_update() {
        assert!(!evaluate("0.2.0", &release("v0.2.0")).unwrap().newer);
        assert!(!evaluate("0.3.0", &release("v0.2.0")).unwrap().newer);
    }

    #[test]
    fn bad_answers_are_errors_not_updates() {
        assert!(evaluate("0.2.0", "not json").is_err());
        assert!(evaluate("0.2.0", &release("nightly")).is_err());
    }

    #[test]
    fn install_kind_rules() {
        use InstallKind::*;
        assert_eq!(classify("linux", false, false, true, Some(Arch)), Dev);
        assert_eq!(classify("linux", false, true, false, None), Flatpak);
        assert_eq!(classify("linux", true, false, false, None), Appimage);
        assert_eq!(classify("linux", false, false, false, Some(Deb)), Deb);
        assert_eq!(classify("linux", false, false, false, None), Other);
        assert_eq!(classify("macos", false, false, false, None), Dmg);
        assert_eq!(classify("windows", false, false, false, None), Msi);
    }

    #[test]
    fn cargo_target_paths_are_dev_builds() {
        assert!(is_cargo_target(Path::new("/home/u/src/app/target/debug/authenticator")));
        assert!(is_cargo_target(Path::new("/home/u/src/app/target/release/authenticator")));
        assert!(!is_cargo_target(Path::new("/usr/bin/altafino-authenticator")));
    }
}
