use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::path::PathBuf;

pub const APP_NAME: &str = "adhan-cli";
pub const ENV_CONFIG_PATH: &str = "ADHAN_CONFIG_PATH";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub country: String,
    pub city: String,
    pub district: String,
    #[serde(deserialize_with = "de_f64_lenient")]
    pub lat: f64,
    #[serde(deserialize_with = "de_f64_lenient")]
    pub lon: f64,
    pub timezone: String,
}

fn de_f64_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    // Accept both numeric and string coordinates.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Num {
        N(f64),
        S(String),
    }
    match Num::deserialize(d)? {
        Num::N(n) => Ok(n),
        Num::S(s) => s.parse().map_err(serde::de::Error::custom),
    }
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
        }
    }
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
    if ![
        "green", "yellow", "cyan", "magenta", "red", "blue", "white", "none",
    ]
    .contains(&s.active_color.as_str())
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
            if let Ok(mut s) = serde_json::from_str::<Settings>(&text) {
                // `mono` was removed; migrate stored values to emoji.
                if s.icon_style == "mono" {
                    s.icon_style = "emoji".into();
                }
                if validate(&s).is_ok() {
                    return s;
                }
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
    let path = get_settings_path(override_path);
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
    fn roundtrip_and_string_coords() {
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
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("51.5074", "\"51.5074\"");
        fs::write(&path, text).unwrap();
        assert_eq!(load_settings(Some(&path)).region.lat, 51.5074);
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
