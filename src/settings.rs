use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "adhan-cli";
pub const ENV_CONFIG_PATH: &str = "ADHAN_CONFIG_PATH";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub country: String,
    pub city: String,
    pub district: String,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
}

fn default_madhab() -> String {
    "SHAFI".into()
}
fn default_time_format() -> String {
    "24h".into()
}
fn default_calendar() -> String {
    "gregorian".into()
}
fn default_date_format() -> String {
    "short".into()
}
fn default_high_latitude_rule() -> String {
    "middle_of_the_night".into()
}
fn default_rounding() -> String {
    "preset".into()
}
fn default_shafaq() -> String {
    "general".into()
}
fn default_fajr_angle() -> f64 {
    18.0
}
fn default_isha_angle() -> f64 {
    17.0
}
fn default_update_check() -> String {
    "daily".into()
}
fn default_active_color() -> String {
    "green".into()
}
fn default_icon_style() -> String {
    "emoji".into()
}
fn default_prayers() -> String {
    "fajr,sunrise,dhuhr,asr,maghrib,isha".into()
}

/// Per-prayer minute offsets added to the calculated times (salah
/// `TimeAdjustment`, distinct from a method's own adjustments).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PrayerAdjustments {
    #[serde(default)]
    pub fajr: i64,
    #[serde(default)]
    pub sunrise: i64,
    #[serde(default)]
    pub dhuhr: i64,
    #[serde(default)]
    pub asr: i64,
    #[serde(default)]
    pub maghrib: i64,
    #[serde(default)]
    pub isha: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub language: String,
    pub region: Region,
    pub method: String,
    #[serde(default = "default_madhab")]
    pub madhab: String,
    #[serde(default = "default_time_format")]
    pub time_format: String,
    #[serde(default = "default_calendar")]
    pub calendar: String,
    #[serde(default = "default_date_format")]
    pub date_format: String,
    #[serde(default = "default_high_latitude_rule")]
    pub high_latitude_rule: String,
    #[serde(default = "default_rounding")]
    pub rounding: String,
    #[serde(default = "default_shafaq")]
    pub shafaq: String,
    #[serde(default)]
    pub adjustments: PrayerAdjustments,
    #[serde(default = "default_fajr_angle")]
    pub fajr_angle: f64,
    #[serde(default = "default_isha_angle")]
    pub isha_angle: f64,
    #[serde(default)]
    pub maghrib_angle: f64,
    #[serde(default)]
    pub isha_interval: i64,
    #[serde(default = "default_prayers")]
    pub prayers: String,
    /// Directory for --save output; empty = ~/Documents.
    #[serde(default)]
    pub output_dir: String,
    #[serde(default = "default_icon_style")]
    pub icon_style: String,
    #[serde(default = "default_active_color")]
    pub active_color: String,
    /// How often to check for a newer release: off/hourly/daily/weekly/monthly.
    #[serde(default = "default_update_check")]
    pub update_check: String,
    /// Leading spaces prefixed to every text output line (0 = none).
    #[serde(default)]
    pub indent: usize,
    /// Extra CLI arguments (space-separated, e.g. "-t --indent=2")
    /// prepended to the actual command line at startup.
    #[serde(default)]
    pub default_args: String,
}

/// Language from the environment locale (`LC_ALL`, `LC_MESSAGES`, `LANG`,
/// `LANGUAGE`), e.g. `tr_TR.UTF-8` -> `tr`. Falls back to `en`.
fn detect_system_language() -> String {
    let available: Vec<String> = crate::language::get_available_languages()
        .into_iter()
        .map(|(code, _)| code)
        .collect();
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(value) = std::env::var(var) {
            for part in value.split(':') {
                if let Some(code) = language_code_from_locale(part)
                    && available.iter().any(|a| a == &code)
                {
                    return code;
                }
            }
        }
    }
    "en".into()
}

fn language_code_from_locale(locale: &str) -> Option<String> {
    let code = locale
        .split(['_', '-', '.'])
        .next()?
        .trim()
        .to_ascii_lowercase();
    if code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(code)
    } else {
        None
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: detect_system_language(),
            region: Region {
                country: "T\u{fc}rkiye (TR)".into(),
                city: "\u{130}stanbul (34)".into(),
                district: "\u{130}stanbul".into(),
                lat: 41.00537020,
                lon: 28.68251620,
                timezone: "Europe/Istanbul".into(),
            },
            method: "TURKEY".into(),
            madhab: default_madhab(),
            time_format: default_time_format(),
            calendar: default_calendar(),
            date_format: default_date_format(),
            high_latitude_rule: default_high_latitude_rule(),
            rounding: default_rounding(),
            shafaq: default_shafaq(),
            adjustments: PrayerAdjustments::default(),
            fajr_angle: default_fajr_angle(),
            isha_angle: default_isha_angle(),
            maghrib_angle: 0.0,
            isha_interval: 0,
            prayers: default_prayers(),
            output_dir: String::new(),
            icon_style: default_icon_style(),
            active_color: default_active_color(),
            update_check: default_update_check(),
            indent: 0,
            default_args: String::new(),
        }
    }
}

/// Directory holding named profiles (`<name>.json` snapshots),
/// next to the default settings file.
pub fn profiles_dir() -> PathBuf {
    get_settings_path(None)
        .parent()
        .map(|p| p.join("profiles"))
        .unwrap_or_else(|| PathBuf::from("profiles"))
}

/// Valid profile names: 1-32 chars of lowercase letters, digits,
/// `-` or `_`, not starting with `-`/`_`. Returns the normalized
/// (lowercase) name.
pub fn normalize_profile_name(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let valid = !lower.is_empty()
        && lower.len() <= 32
        && lower
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && lower
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    valid.then_some(lower)
}

pub fn profile_path(name: &str) -> Option<PathBuf> {
    profile_path_in(&profiles_dir(), name)
}

pub fn profile_path_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let normalized = normalize_profile_name(name)?;
    Some(dir.join(format!("{normalized}.json")))
}

/// Sorted names of existing profiles.
pub fn list_profiles() -> Vec<String> {
    list_profiles_in(&profiles_dir())
}

pub fn list_profiles_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if path.extension().is_some_and(|x| x == "json")
                    && path.file_stem().and_then(|s| s.to_str()) != Some("update-state")
                {
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(normalize_profile_name)
                } else {
                    None
                }
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names.dedup();
    names
}

/// User icon overrides file (`icons.json` next to the default
/// settings file). Optional; missing entries fall back to the
/// built-in emoji/Nerd Font defaults.
pub fn icons_path() -> PathBuf {
    get_settings_path(None)
        .parent()
        .map(|p| p.join("icons.json"))
        .unwrap_or_else(|| PathBuf::from("icons.json"))
}

/// Parse `#RGB` or `#RRGGBB` (case-insensitive) into RGB components.
pub fn parse_hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.strip_prefix('#')?;
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match hex.len() {
        3 => {
            let d = |i: usize| {
                let v = u8::from_str_radix(&hex[i..i + 1], 16).ok()?;
                Some(v * 17)
            };
            Some((d(0)?, d(1)?, d(2)?))
        }
        6 => Some((pair(0)?, pair(2)?, pair(4)?)),
        _ => None,
    }
}

/// Add defaults for any built-in icons missing from an existing
/// `icons.json` document, preserving the user's existing entries
/// (and unknown keys) untouched. Returns `None` when nothing is
/// missing or the document is not a JSON object.
fn fill_missing_icons(text: &str) -> Option<String> {
    let serde_json::Value::Object(mut map) =
        serde_json::from_str::<serde_json::Value>(text).ok()?
    else {
        return None;
    };
    let mut changed = false;
    for icon in crate::utils::ICONS {
        if !map.contains_key(icon.name) {
            map.insert(
                icon.name.to_string(),
                serde_json::json!({
                    "emoji": icon.emoji,
                    "nerd": format!("{:x}", icon.nerd.chars().next().unwrap() as u32),
                }),
            );
            changed = true;
        }
    }
    changed.then(|| {
        let mut s = serde_json::to_string_pretty(&serde_json::Value::Object(map)).ok()?;
        s.push('\n');
        Some(s)
    })?
}

/// Create `icons.json` with the built-in defaults on first run so
/// users can discover and edit it. Existing files keep their
/// entries; only icons added in later versions are appended.
pub fn ensure_icons_file() {
    let path = icons_path();
    if path.exists() {
        if let Ok(text) = fs::read_to_string(&path)
            && let Some(filled) = fill_missing_icons(&text)
        {
            let _ = fs::write(&path, filled);
        }
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // Write nerd glyphs as bare hex codepoints ("f0ac"): raw
    // Private-Use characters are invisible/untypable in editors.
    let escape = |s: &str| -> String {
        match s.chars().count() {
            1 => format!("\"{:x}\"", s.chars().next().unwrap() as u32),
            _ => serde_json::to_string(s).unwrap_or_default(),
        }
    };
    let entries: Vec<(&str, &str, &str)> = crate::utils::ICONS
        .iter()
        .map(|icon| (icon.name, icon.emoji, icon.nerd))
        .collect();
    let mut text = String::from("{\n");
    for (i, (name, emoji, glyph)) in entries.iter().enumerate() {
        text.push_str(&format!(
            "  {}: {{ \"emoji\": {}, \"nerd\": {} }}{}\n",
            serde_json::to_string(name).unwrap_or_default(),
            serde_json::to_string(emoji).unwrap_or_default(),
            escape(glyph),
            if i + 1 < entries.len() { "," } else { "" }
        ));
    }
    text.push_str("}\n");
    let _ = fs::write(&path, text);
}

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
fn config_base(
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

fn dirs_home() -> PathBuf {
    // HOME on Unix/MSYS, USERPROFILE on native Windows.
    for var in ["HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            return PathBuf::from(value);
        }
    }
    PathBuf::new()
}

fn shellexpand_tilde(p: &str) -> String {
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

pub fn validate(s: &Settings) -> Result<(), String> {
    if s.language.trim().is_empty() {
        return Err("Invalid language setting".into());
    }
    if s.method.trim().is_empty() {
        return Err("Invalid calculation method".into());
    }
    for (k, v) in [
        ("country", &s.region.country),
        ("city", &s.region.city),
        ("district", &s.region.district),
        ("timezone", &s.region.timezone),
    ] {
        if v.trim().is_empty() {
            return Err(format!("Invalid region {k}"));
        }
    }
    if s.indent > 40 {
        return Err("Invalid indent".into());
    }
    if !(-90.0..=90.0).contains(&s.region.lat) {
        return Err("Invalid latitude".into());
    }
    if !(-180.0..=180.0).contains(&s.region.lon) {
        return Err("Invalid longitude".into());
    }
    if !["SHAFI", "HANAFI"].contains(&s.madhab.as_str()) {
        return Err("Invalid madhab".into());
    }
    if !["24h", "12h"].contains(&s.time_format.as_str()) {
        return Err("Invalid time format".into());
    }
    if !["gregorian", "hijri", "hijri_tabular"].contains(&s.calendar.as_str()) {
        return Err("Invalid calendar".into());
    }
    if !["short", "long", "unpadded", "long_abbrev", "iso"].contains(&s.date_format.as_str()) {
        return Err("Invalid date format".into());
    }
    if !["emoji", "nerd", "none"].contains(&s.icon_style.as_str()) {
        return Err("Invalid icon style".into());
    }
    if !matches!(
        s.active_color.as_str(),
        "green" | "yellow" | "cyan" | "magenta" | "red" | "blue" | "white" | "none"
    ) && parse_hex_color(&s.active_color).is_none()
    {
        return Err("Invalid active color".into());
    }
    if !["off", "hourly", "daily", "weekly", "monthly"].contains(&s.update_check.as_str()) {
        return Err("Invalid update check interval".into());
    }
    if s.region.timezone.parse::<chrono_tz::Tz>().is_err() {
        return Err("Invalid timezone".into());
    }
    if ![
        "middle_of_the_night",
        "seventh_of_the_night",
        "twilight_angle",
    ]
    .contains(&s.high_latitude_rule.as_str())
    {
        return Err("Invalid high latitude rule".into());
    }
    if !["preset", "nearest", "up"].contains(&s.rounding.as_str()) {
        return Err("Invalid rounding".into());
    }
    if !["general", "ahmer", "abyad"].contains(&s.shafaq.as_str()) {
        return Err("Invalid shafaq".into());
    }
    let adj = &s.adjustments;
    if [
        adj.fajr,
        adj.sunrise,
        adj.dhuhr,
        adj.asr,
        adj.maghrib,
        adj.isha,
    ]
    .iter()
    .any(|v| !(-120..=120).contains(v))
    {
        return Err("Invalid prayer adjustment".into());
    }
    // Twilight angles beyond ~25° stop being meaningful (the sun's
    // depression at astronomical twilight); Maghrib uses a small
    // angle or sunset itself. Isha interval presets use <= 120 min.
    if !(0.0..=25.0).contains(&s.fajr_angle)
        || !(0.0..=25.0).contains(&s.isha_angle)
        || !(0.0..=10.0).contains(&s.maghrib_angle)
        || !(0..=180).contains(&s.isha_interval)
    {
        return Err("Invalid custom angle or interval".into());
    }
    let known = [
        "fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha", "qiyam",
    ];
    let mut seen = std::collections::HashSet::new();
    for part in s.prayers.split(',') {
        let part = part.trim();
        if !known.contains(&part) || !seen.insert(part.to_string()) {
            return Err("Invalid prayers list".into());
        }
    }
    if seen.is_empty() {
        return Err("Invalid prayers list".into());
    }
    Ok(())
}

/// Effective --save directory: the configured `output_dir`
/// (tilde-expanded) or `~/Documents` when unset/empty.
pub fn resolved_output_dir(s: &Settings) -> PathBuf {
    let raw = s.output_dir.trim();
    if raw.is_empty() {
        dirs_home().join("Documents")
    } else {
        PathBuf::from(shellexpand_tilde(raw))
    }
}

pub fn load_settings(override_path: Option<&PathBuf>) -> Settings {
    let path = get_settings_path(override_path);
    match fs::read_to_string(&path) {
        Ok(text) => {
            if let Ok(s) = serde_json::from_str::<Settings>(&text)
                && validate(&s).is_ok()
            {
                return s;
            }
            // Keep the user's file intact for manual repair instead of
            // silently overwriting it with defaults.
            eprintln!(
                "Warning: settings file {} is invalid; using defaults (file left unchanged)",
                path.display()
            );
            Settings::default()
        }
        Err(_) => {
            let s = Settings::default();
            let _ = save_settings(&s, override_path);
            s
        }
    }
}

pub fn save_settings(s: &Settings, override_path: Option<&PathBuf>) -> bool {
    if let Err(e) = validate(s) {
        eprintln!("Could not save settings: {e}");
        return false;
    }
    let data = s;
    let mut path = get_settings_path(override_path);
    // The settings file may be a symlink to a profile (see
    // --set-default-profile). Rename would replace the link itself,
    // so write through to its target instead.
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
        && let Ok(target) = fs::read_link(&path)
    {
        path = if target.is_absolute() {
            target
        } else {
            path.parent().map(|p| p.join(&target)).unwrap_or(target)
        };
    }
    if let Some(parent) = path.parent()
        && let Err(e) = fs::create_dir_all(parent)
    {
        eprintln!("Could not save settings: {e}");
        return false;
    }
    let tmp = path.with_extension("json.tmp");
    let text = match serde_json::to_string_pretty(&data) {
        Ok(t) => t + "\n",
        Err(e) => {
            eprintln!("Could not save settings: {e}");
            return false;
        }
    };
    if let Err(e) = fs::write(&tmp, text) {
        eprintln!("Could not save settings: {e}");
        return false;
    }
    fs::rename(&tmp, &path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let dir = std::env::temp_dir().join("adhan-cli-test");
        let path = dir.join("settings.json");
        let mut s = Settings {
            language: "en".into(),
            ..Settings::default()
        };
        s.region.lat = 51.5074;
        s.region.lon = -0.1278;
        assert!(save_settings(&s, Some(&path)));
        assert_eq!(load_settings(Some(&path)), s);
    }
    #[test]
    fn fill_missing_icons_preserves_existing() {
        // Custom values and unknown keys survive; missing icons (all
        // but "language" here) are filled with built-in defaults.
        let text = r#"{"language": {"emoji": "🌎", "nerd": "f0ac"}, "custom": {"emoji": "★"}}"#;
        let filled = fill_missing_icons(text).expect("should fill");
        let v: serde_json::Value = serde_json::from_str(&filled).unwrap();
        assert_eq!(v["language"]["emoji"], "🌎");
        assert_eq!(v["custom"]["emoji"], "★");
        assert_eq!(v["marker"]["emoji"], "◀");
        assert_eq!(v["time_format"]["nerd"], "f017");
        // Already complete -> no rewrite; malformed -> left alone.
        assert!(fill_missing_icons(&filled).is_none());
        assert!(fill_missing_icons("{invalid").is_none());
        assert!(fill_missing_icons("[]").is_none());
    }
    #[test]
    fn locale_code_parsing() {
        assert_eq!(language_code_from_locale("tr_TR.UTF-8"), Some("tr".into()));
        assert_eq!(language_code_from_locale("en_US"), Some("en".into()));
        assert_eq!(language_code_from_locale("de-DE"), Some("de".into()));
        assert_eq!(language_code_from_locale("C"), None);
        assert_eq!(language_code_from_locale(""), None);
    }
    #[test]
    fn config_base_priority() {
        let home = PathBuf::from("/home/test");
        let xdg = Some(std::ffi::OsString::from("/xdg"));
        let appdata = Some(std::ffi::OsString::from(
            "C:\\Users\\test\\AppData\\Roaming",
        ));
        assert_eq!(
            config_base(xdg.clone(), appdata.clone(), &home, false),
            PathBuf::from("/xdg")
        );
        assert_eq!(
            config_base(None, appdata, &home, false),
            PathBuf::from("C:\\Users\\test\\AppData\\Roaming")
        );
        assert_eq!(config_base(None, None, &home, false), home.join(".config"));
        assert_eq!(
            config_base(None, None, &home, true),
            home.join("Library").join("Application Support")
        );
        // XDG still wins on macOS when explicitly set.
        assert_eq!(config_base(xdg, None, &home, true), PathBuf::from("/xdg"));
        assert_eq!(
            config_base(Some(std::ffi::OsString::new()), None, &home, false),
            home.join(".config")
        );
    }
    #[test]
    fn tilde_expansion() {
        let home = dirs_home().to_string_lossy().into_owned();
        if home.is_empty() {
            return; // no HOME/USERPROFILE in this environment
        }
        assert_eq!(shellexpand_tilde("~"), home);
        assert_eq!(
            shellexpand_tilde("~/x/settings.json"),
            PathBuf::from(&home)
                .join("x/settings.json")
                .to_string_lossy()
        );
        assert_eq!(shellexpand_tilde("/abs/path.json"), "/abs/path.json");
        assert_eq!(shellexpand_tilde("~other/path"), "~other/path");
    }
    #[test]
    fn invalid_file_is_preserved() {
        let dir = std::env::temp_dir().join("adhan-cli-test-preserve");
        let path = dir.join("settings.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "{invalid json").unwrap();
        let loaded = load_settings(Some(&path));
        assert_eq!(loaded.language, Settings::default().language);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{invalid json");
    }
    #[test]
    fn invalid_new_fields_rejected() {
        for mutate in [
            (|s: &mut Settings| s.calendar = "julian".into()) as fn(&mut Settings),
            (|s: &mut Settings| s.date_format = "wide".into()),
            (|s: &mut Settings| s.high_latitude_rule = "half".into()),
            (|s: &mut Settings| s.rounding = "bankers".into()),
            (|s: &mut Settings| s.shafaq = "blue".into()),
            (|s: &mut Settings| s.prayers = "fajr,unknown".into()),
            (|s: &mut Settings| s.fajr_angle = 120.0),
        ] {
            let mut s = Settings::default();
            mutate(&mut s);
            assert!(validate(&s).is_err());
        }
    }
    #[test]
    fn profile_name_rules() {
        assert_eq!(normalize_profile_name("ev").as_deref(), Some("ev"));
        assert_eq!(normalize_profile_name("Is").as_deref(), Some("is"));
        assert_eq!(
            normalize_profile_name("sancaktepe-2").as_deref(),
            Some("sancaktepe-2")
        );
        assert_eq!(normalize_profile_name("a/b"), None);
        assert_eq!(normalize_profile_name(".."), None);
        assert_eq!(normalize_profile_name("-ev"), None);
        assert_eq!(normalize_profile_name(""), None);
        assert_eq!(normalize_profile_name(&"x".repeat(33)), None);
        assert!(profile_path("ev").unwrap().ends_with("profiles/ev.json"));
    }
    #[test]
    fn list_profiles_in_temp_dir() {
        let dir = std::env::temp_dir().join("adhan-cli-profiles-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for f in [
            "ev.json",
            "is.json",
            "update-state.json",
            "notes.txt",
            "Bad Name.json",
        ] {
            fs::write(dir.join(f), "{}").unwrap();
        }
        // Sorted, valid names only; update-state is not a profile.
        assert_eq!(list_profiles_in(&dir), ["ev", "is"]);
        assert_eq!(profile_path_in(&dir, "EV").unwrap(), dir.join("ev.json"));
        assert_eq!(profile_path_in(&dir, "../x"), None);
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn hex_color_parsing() {
        assert_eq!(parse_hex_color("#00ff88"), Some((0, 255, 136)));
        assert_eq!(parse_hex_color("#0F8"), Some((0, 255, 136)));
        assert_eq!(parse_hex_color("#FFFFFF"), Some((255, 255, 255)));
        assert_eq!(parse_hex_color("00ff88"), None);
        assert_eq!(parse_hex_color("#00ff8"), None);
        assert_eq!(parse_hex_color("#gggggg"), None);
        assert_eq!(parse_hex_color("green"), None);
        // validate() accepts hex and rejects garbage
        let mut s = Settings {
            active_color: "#123456".into(),
            ..Settings::default()
        };
        assert!(validate(&s).is_ok());
        s.active_color = "#12xz56".into();
        assert!(validate(&s).is_err());
    }
    #[test]
    fn default_args_missing_is_empty() {
        assert!(Settings::default().default_args.is_empty());
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        v.as_object_mut().unwrap().remove("default_args");
        let s: Settings = serde_json::from_value(v).unwrap();
        assert!(s.default_args.is_empty());
    }
    #[test]
    fn indent_limit() {
        assert!(
            validate(&Settings {
                indent: 40,
                ..Settings::default()
            })
            .is_ok()
        );
        assert!(
            validate(&Settings {
                indent: 41,
                ..Settings::default()
            })
            .is_err()
        );
    }
    #[test]
    fn invalid_range_rejected() {
        let mut s = Settings::default();
        s.region.lat = 200.0;
        assert!(validate(&s).is_err());
    }
    #[test]
    fn adjustment_and_angle_limits() {
        // Boundary values are accepted.
        let mut s = Settings::default();
        s.adjustments.fajr = 120;
        s.adjustments.isha = -120;
        s.fajr_angle = 25.0;
        s.isha_angle = 25.0;
        s.maghrib_angle = 10.0;
        s.isha_interval = 180;
        assert!(validate(&s).is_ok());
        // One step past each limit is rejected.
        for mutate in [
            (|s: &mut Settings| s.adjustments.fajr = 121) as fn(&mut Settings),
            (|s: &mut Settings| s.adjustments.isha = -121),
            (|s: &mut Settings| s.fajr_angle = 25.1),
            (|s: &mut Settings| s.isha_angle = 25.1),
            (|s: &mut Settings| s.maghrib_angle = 10.1),
            (|s: &mut Settings| s.isha_interval = 181),
        ] {
            let mut s = Settings::default();
            mutate(&mut s);
            assert!(validate(&s).is_err());
        }
    }
}
