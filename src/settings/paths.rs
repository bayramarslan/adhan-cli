use super::{APP_NAME, ENV_CONFIG_PATH};
use std::path::PathBuf;

pub fn get_settings_path(override_path: Option<&PathBuf>) -> PathBuf {
    if let Some(p) = override_path {
        return p.clone();
    }
    if let Ok(p) = std::env::var(ENV_CONFIG_PATH)
        && !p.is_empty()
    {
        return PathBuf::from(shellexpand_tilde(&p));
    }
    let base = config_base(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("APPDATA"),
        &dirs_home(),
        cfg!(target_os = "macos"),
    );
    base.join(APP_NAME).join("settings.json")
}

/// Config root: `$XDG_CONFIG_HOME`, else `%APPDATA%` (Windows), else
/// `~/Library/Application Support` (macOS), else `$HOME/.config`.
pub(crate) fn config_base(
    xdg: Option<std::ffi::OsString>,
    appdata: Option<std::ffi::OsString>,
    home: &std::path::Path,
    is_macos: bool,
) -> PathBuf {
    for candidate in [xdg, appdata] {
        if let Some(value) = candidate.filter(|v| !v.is_empty()) {
            return PathBuf::from(value);
        }
    }
    if is_macos {
        home.join("Library").join("Application Support")
    } else {
        home.join(".config")
    }
}

pub(crate) fn dirs_home() -> PathBuf {
    // HOME on Unix/MSYS, USERPROFILE on native Windows.
    for var in ["HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            return PathBuf::from(value);
        }
    }
    PathBuf::new()
}

pub(crate) fn shellexpand_tilde(p: &str) -> String {
    // "~/..." (Unix) and "~\" (Windows), plus a bare "~".
    let rest = p
        .strip_prefix("~/")
        .or_else(|| p.strip_prefix("~\\"))
        .or_else(|| (p == "~").then_some(""));
    match rest {
        Some("") => dirs_home().to_string_lossy().into_owned(),
        Some(rest) => dirs_home().join(rest).to_string_lossy().into_owned(),
        None => p.to_string(),
    }
}
