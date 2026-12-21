//! Self-update: periodically check the latest GitHub release and,
//! with the user's consent, download the platform asset and replace
//! the running binary. Check timing/state (last check, snooze,
//! skipped and pending versions) lives in `update-state.json` next
//! to the settings file so it survives restarts without polluting
//! the user-visible settings.

use crate::language::LangData;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API_LATEST: &str = "https://api.github.com/repos/bayramarslan/adhan-cli/releases/latest";
/// Days of silence after the user picks "remind me later".
const SNOOZE_DAYS: i64 = 7;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct UpdateState {
    last_check_unix: i64,
    snooze_until_unix: i64,
    skipped_version: String,
    pending_version: String,
}

pub fn interval_secs(kind: &str) -> Option<i64> {
    match kind {
        "off" => None,
        "hourly" => Some(3600),
        "weekly" => Some(7 * 86400),
        "monthly" => Some(30 * 86400),
        _ => Some(86400), // daily (default)
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn state_path(_config_file: Option<&PathBuf>) -> PathBuf {
    // Always next to the default settings file: update state is
    // global, and deriving it from a profile path would drop it
    // inside the profiles directory.
    let settings = crate::settings::get_settings_path(None);
    settings
        .parent()
        .map(|p| p.join("update-state.json"))
        .unwrap_or_else(|| PathBuf::from("update-state.json"))
}

fn load_state(config_file: Option<&PathBuf>) -> UpdateState {
    std::fs::read_to_string(state_path(config_file))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_state(config_file: Option<&PathBuf>, state: &UpdateState) {
    let path = state_path(config_file);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(state) {
        let _ = std::fs::write(&path, text + "\n");
    }
}

fn parse_version(v: &str) -> Option<Vec<u64>> {
    let v = v.strip_prefix('v').unwrap_or(v);
    v.split('.').map(|p| p.parse::<u64>().ok()).collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Release asset suffix for the running platform (see release.yml).
fn asset_suffix() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("windows", "x86_64") => Some("windows-x86_64.exe"),
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        _ => None,
    }
}

struct Latest {
    version: String,
    url: String,
    page_url: String,
    sha256: Option<String>,
    sha256_url: Option<String>,
}

fn parse_sha256_hex(raw: &str) -> Option<String> {
    let token = raw
        .trim()
        .strip_prefix("sha256:")
        .or_else(|| raw.trim().strip_prefix("SHA256:"))
        .unwrap_or(raw.trim())
        .split_whitespace()
        .next()?;
    if token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

fn fetch_latest() -> Option<Latest> {
    let resp = crate::utils::http_client()
        .get(API_LATEST)
        .header("User-Agent", "adhan-cli")
        .timeout(Duration::from_secs(3))
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().ok()?;
    let tag = json.get("tag_name")?.as_str()?.to_string();
    let version = tag.strip_prefix('v').unwrap_or(&tag).to_string();
    let page_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let suffix = asset_suffix()?;
    let wanted = format!("adhan-cli-{version}-{suffix}");
    let wanted_sha = format!("{wanted}.sha256");
    let assets = json.get("assets")?.as_array()?;
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(wanted.as_str()))?;
    let url = asset.get("browser_download_url")?.as_str()?.to_string();
    let sha256 = asset
        .get("digest")
        .and_then(|d| d.as_str())
        .and_then(parse_sha256_hex);
    let sha256_url = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(wanted_sha.as_str()))
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .map(str::to_string);
    Some(Latest {
        version,
        url,
        page_url,
        sha256,
        sha256_url,
    })
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let digest = Sha256::digest(&bytes);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn expected_sha256(latest: &Latest) -> Result<String, String> {
    if let Some(hex) = &latest.sha256 {
        return Ok(hex.clone());
    }
    let Some(url) = &latest.sha256_url else {
        return Err(format!(
            "No SHA-256 checksum published for this release ({})",
            latest.page_url
        ));
    };
    let resp = crate::utils::http_client()
        .get(url)
        .header("User-Agent", "adhan-cli")
        .timeout(Duration::from_secs(10))
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Checksum download failed: HTTP {}", resp.status()));
    }
    let text = resp.text().map_err(|e| e.to_string())?;
    parse_sha256_hex(&text).ok_or_else(|| "Invalid SHA-256 checksum file".to_string())
}

fn verify_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let actual = sha256_file_hex(path)?;
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch (expected {expected}, got {actual})"
        ));
    }
    Ok(())
}

/// Download with wget, then curl, then the built-in HTTP client.
/// Returns Err when no tool works so the caller can point the user
/// at the release page instead of failing silently.
fn download(url: &str, dest: &Path) -> Result<(), String> {
    let attempts: Vec<(&str, Vec<String>)> = vec![
        (
            "wget",
            vec![
                "-q".into(),
                "--timeout=15".into(),
                "--tries=2".into(),
                "-O".into(),
                dest.display().to_string(),
                url.into(),
            ],
        ),
        (
            "curl",
            vec![
                "-fsSL".into(),
                "--connect-timeout".into(),
                "15".into(),
                "--max-time".into(),
                "300".into(),
                "--retry".into(),
                "1".into(),
                "-o".into(),
                dest.display().to_string(),
                url.into(),
            ],
        ),
    ];
    for (tool, args) in attempts {
        if Command::new(tool)
            .args(&args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            && dest.metadata().map(|m| m.len() > 0).unwrap_or(false)
        {
            return Ok(());
        }
    }
    let resp = crate::utils::http_client()
        .get(url)
        .header("User-Agent", "adhan-cli")
        .timeout(Duration::from_secs(60))
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    std::fs::write(dest, &bytes).map_err(|e| e.to_string())
}

fn apply_update(lang: &LangData, latest: &Latest) -> Result<(), String> {
    let expected = expected_sha256(latest)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().unwrap_or(Path::new("."));
    // Download directly to a sibling temp file, verify SHA-256, and
    // rename atomically over the running binary so a failed download,
    // checksum mismatch, or rename cannot replace the working binary.
    // On Windows the running .exe cannot be overwritten; rename fails
    // and we report the manual URL.
    let staged = dir.join(".adhan-cli-new");
    if let Err(e) = download(&latest.url, &staged) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    if let Err(e) = verify_sha256(&staged, &expected) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
    }
    match std::fs::rename(&staged, &exe) {
        Ok(()) => {
            println!("{}", lang.fmt("messages.update_done", &[&latest.version]));
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&staged);
            Err(format!("{e} ({})", latest.page_url))
        }
    }
}

fn prompt_update(lang: &LangData, config_file: Option<&PathBuf>, prefetched: Option<Latest>) {
    let mut state = load_state(config_file);
    // Reuse the release fetched by the due-check when available so a
    // single startup does not hit the API twice.
    let Some(latest) = prefetched.or_else(fetch_latest) else {
        return;
    };
    if !is_newer(&latest.version, env!("CARGO_PKG_VERSION")) {
        return;
    }
    let headline = lang.fmt(
        "messages.update_available",
        &[env!("CARGO_PKG_VERSION"), &latest.version],
    );
    let items = [
        lang.get("messages.update_now"),
        lang.get("messages.update_later"),
        lang.get("messages.update_skip"),
    ];
    match crate::menu::select(&headline, &items, 0) {
        Some(0) => match apply_update(lang, &latest) {
            Ok(()) => {
                state.pending_version.clear();
                save_state(config_file, &state);
            }
            Err(e) => {
                eprintln!("{}", lang.fmt("messages.update_failed", &[&e]));
                println!(
                    "{}",
                    lang.fmt("messages.update_no_tool", &[&latest.page_url])
                );
            }
        },
        Some(1) => {
            state.snooze_until_unix = now_unix() + SNOOZE_DAYS * 86400;
            save_state(config_file, &state);
        }
        Some(2) => {
            state.skipped_version = latest.version.clone();
            save_state(config_file, &state);
        }
        _ => {}
    }
}

/// Refresh the pending version if the check interval elapsed.
fn refresh(settings: &Settings, config_file: Option<&PathBuf>, force: bool) -> Option<Latest> {
    let interval = interval_secs(&settings.update_check)?;
    let mut state = load_state(config_file);
    let now = now_unix();
    if !force && now - state.last_check_unix < interval {
        return None;
    }
    state.last_check_unix = now;
    match fetch_latest() {
        Some(latest) => {
            state.pending_version = latest.version.clone();
            save_state(config_file, &state);
            Some(latest)
        }
        None => {
            save_state(config_file, &state);
            None
        }
    }
}

/// Startup hook: check when due, prompt only on an interactive TTY
/// and only when not snoozed/skipped. Non-TTY runs stay silent.
pub fn maybe_prompt(settings: &Settings, config_file: Option<&PathBuf>, lang: &LangData) {
    let Some(_interval) = interval_secs(&settings.update_check) else {
        return;
    };
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if !interactive {
        // Avoid stalling piped scripts / status bars on network checks.
        return;
    }
    let state = load_state(config_file);
    let now = now_unix();
    let fetched = refresh(settings, config_file, false);
    let pending = fetched
        .as_ref()
        .map(|l| l.version.clone())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| state.pending_version.clone());
    if pending.is_empty()
        || pending == state.skipped_version
        || now < state.snooze_until_unix
        || !is_newer(&pending, env!("CARGO_PKG_VERSION"))
    {
        return;
    }
    prompt_update(lang, config_file, fetched);
}

/// `--check-update` / `--update`: force a check now (the caller
/// exits afterwards, so `--update` does not keep running stale).
pub fn run_forced(config_file: Option<&PathBuf>, lang: &LangData, apply: bool) {
    let mut state = load_state(config_file);
    state.last_check_unix = now_unix();
    match fetch_latest() {
        Some(latest) => {
            state.pending_version = latest.version.clone();
            save_state(config_file, &state);
            if !is_newer(&latest.version, env!("CARGO_PKG_VERSION")) {
                println!(
                    "{}",
                    lang.fmt("messages.update_up_to_date", &[env!("CARGO_PKG_VERSION")])
                );
                return;
            }
            if apply {
                match apply_update(lang, &latest) {
                    Ok(()) => {
                        state.pending_version.clear();
                        save_state(config_file, &state);
                    }
                    Err(e) => {
                        eprintln!("{}", lang.fmt("messages.update_failed", &[&e]));
                        println!(
                            "{}",
                            lang.fmt("messages.update_no_tool", &[&latest.page_url])
                        );
                    }
                }
            } else {
                println!(
                    "{}",
                    lang.fmt(
                        "messages.update_available",
                        &[env!("CARGO_PKG_VERSION"), &latest.version]
                    )
                );
                use std::io::Write as _;
                let _ = std::io::stdout().flush();
            }
        }
        None => eprintln!("{}", lang.get("messages.update_check_failed")),
    }
    use std::io::Write as _;
    let _ = std::io::stdout().flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("v1.5.0", "1.4.0"));
        assert!(is_newer("1.4.1", "1.4.0"));
        assert!(!is_newer("1.4.0", "1.4.0"));
        assert!(!is_newer("1.3.9", "1.4.0"));
        assert!(!is_newer("garbage", "1.4.0"));
    }

    #[test]
    fn intervals() {
        assert_eq!(interval_secs("off"), None);
        assert_eq!(interval_secs("hourly"), Some(3600));
        assert_eq!(interval_secs("daily"), Some(86400));
        assert_eq!(interval_secs("weekly"), Some(7 * 86400));
        assert_eq!(interval_secs("monthly"), Some(30 * 86400));
        assert_eq!(interval_secs("bogus"), Some(86400));
    }

    #[test]
    fn parse_and_verify_sha256() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(
            parse_sha256_hex(&format!("sha256:{hash}")).as_deref(),
            Some(hash)
        );
        assert_eq!(
            parse_sha256_hex(&format!(
                "{}  adhan-cli-linux-x86_64\n",
                hash.to_uppercase()
            ))
            .as_deref(),
            Some(hash)
        );
        assert_eq!(parse_sha256_hex("not-a-hash"), None);
        assert_eq!(parse_sha256_hex(&hash[..32]), None);

        let path = std::env::temp_dir().join(format!("adhan-cli-sha-test-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        assert!(verify_sha256(&path, hash).is_ok());
        assert!(verify_sha256(&path, &"0".repeat(64)).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
