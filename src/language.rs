use include_dir::{Dir, include_dir};
use serde_json::Value;

static LANG_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/locales");

pub struct LangData {
    value: Value,
    icon_style: String,
}
impl LangData {
    pub fn get(&self, path: &str) -> String {
        let mut cur = &self.value;
        for p in path.split('.') {
            match cur.get(p) {
                Some(v) => cur = v,
                None => return format!("{{{path}}}"),
            }
        }
        let raw = cur.as_str().unwrap_or("").to_string();
        if self.icon_style == "emoji" {
            raw
        } else {
            crate::utils::apply_icon_style(&raw, &self.icon_style)
        }
    }
    pub fn fmt(&self, path: &str, args: &[&str]) -> String {
        let mut s = self.get(path);
        for a in args {
            s = s.replacen("{}", a, 1);
        }
        s
    }
}

static CALENDAR_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/locales/calendar");

/// Weekday and month names for one language (full and abbreviated),
/// used by long date formats.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CalendarNames {
    pub weekdays: Vec<String>,
    pub weekdays_abbr: Vec<String>,
    pub gregorian_months: Vec<String>,
    pub gregorian_months_abbr: Vec<String>,
    pub hijri_months: Vec<String>,
    pub hijri_months_abbr: Vec<String>,
}

/// Load and validate `locales/calendar/<code>.json`; `None` when the
/// file is missing or malformed.
pub fn load_calendar(code: &str) -> Option<CalendarNames> {
    let file = format!("{code}.json");
    let f = CALENDAR_DIR.get_file(&file)?;
    let v: Value = serde_json::from_slice(f.contents()).ok()?;
    let arr = |key: &str, len: usize| -> Option<Vec<String>> {
        let items = v.get(key)?.as_array()?;
        if items.len() != len {
            return None;
        }
        let mut out = Vec::with_capacity(len);
        for item in items {
            let s = item.as_str()?;
            if s.is_empty() {
                return None;
            }
            out.push(s.to_string());
        }
        Some(out)
    };
    Some(CalendarNames {
        weekdays: arr("weekdays", 7)?,
        weekdays_abbr: arr("weekdays_abbr", 7)?,
        gregorian_months: arr("gregorian_months", 12)?,
        gregorian_months_abbr: arr("gregorian_months_abbr", 12)?,
        hijri_months: arr("hijri_months", 12)?,
        hijri_months_abbr: arr("hijri_months_abbr", 12)?,
    })
}

#[allow(dead_code)] // used by tests
pub fn load_language(code: &str) -> Result<LangData, String> {
    load_language_with_style(code, "emoji")
}

pub fn load_language_with_style(code: &str, icon_style: &str) -> Result<LangData, String> {
    let file = format!("{code}.json");
    let f = LANG_DIR
        .get_file(&file)
        .ok_or_else(|| format!("Language file not found: lang/{file}"))?;
    let v: Value = serde_json::from_slice(f.contents())
        .map_err(|e| format!("Invalid JSON file: lang/{file}: {e}"))?;
    Ok(LangData {
        value: v,
        icon_style: icon_style.to_string(),
    })
}

pub fn get_available_languages() -> Vec<(String, String)> {
    // Embedded lang files never change at runtime; parse them once.
    static CACHE: std::sync::LazyLock<Vec<(String, String)>> =
        std::sync::LazyLock::new(scan_languages);
    CACHE.clone()
}

fn scan_languages() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in LANG_DIR.entries() {
        let name = e.path().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        if stem == "manifest" {
            continue;
        }
        let contents = match e {
            include_dir::DirEntry::File(f) => f.contents(),
            _ => continue,
        };
        if let Ok(v) = serde_json::from_slice::<Value>(contents)
            && let Some(n) = v.get("name").and_then(|x| x.as_str())
            && !n.is_empty()
        {
            out.push((stem.to_string(), n.to_string()));
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key the code looks up must exist, be non-empty, and have the
    /// same `{}` placeholder count as English, in every language file.
    const REQUIRED_KEYS: &[&str] = &[
        "name",
        "menu.settings",
        "menu.language",
        "menu.region",
        "menu.timezone",
        "menu.timezone_auto",
        "menu.timezone_manual",
        "menu.method",
        "menu.madhab",
        "madhabs.shafi",
        "madhabs.hanafi",
        "methods.muslim_world_league",
        "methods.egyptian",
        "methods.karachi",
        "methods.umm_al_qura",
        "methods.dubai",
        "methods.moon_sighting_committee",
        "methods.north_america",
        "methods.kuwait",
        "methods.qatar",
        "methods.singapore",
        "methods.tehran",
        "methods.turkey",
        "methods.other",
        "menu.prayers",
        "menu.fmt_short",
        "menu.fmt_unpadded",
        "menu.fmt_long",
        "menu.fmt_long_abbrev",
        "menu.fmt_iso",
        "menu.round_up",
        "menu.round_preset",
        "menu.round_nearest",
        "menu.hl_twilight",
        "menu.hl_seventh",
        "menu.hl_middle",
        "menu.custom_angles",
        "menu.adjustments",
        "menu.rounding",
        "menu.high_latitude_rule",
        "menu.time_format",
        "menu.calendar",
        "menu.date_format",
        "menu.date_calendar",
        "menu.exit",
        "menu.back",
        "menu.location_coords",
        "menu.location_ip",
        "menu.location_manual",
        "prayers.fajr",
        "prayers.sunrise",
        "prayers.dhuhr",
        "prayers.asr",
        "prayers.maghrib",
        "prayers.isha",
        "prayers.qiyam",
        "messages.location_updated",
        "messages.language_updated",
        "messages.method_updated",
        "messages.timezone_updated",
        "messages.time_label",
        "messages.resolving_timezone",
        "messages.select_timezone",
        "messages.invalid_value",
        "messages.enter_isha_interval",
        "messages.enter_value",
        "messages.invalid_coordinates",
        "messages.enter_longitude",
        "messages.enter_latitude",
        "messages.loading_countries",
        "messages.loading_cities",
        "messages.loading_districts",
        "messages.select_country",
        "messages.select_city",
        "messages.select_district",
        "messages.select_language",
        "messages.select_method",
        "messages.network_error",
        "messages.prayer_times_header",
        "messages.date_label",
        "messages.qibla",
        "messages.index_label",
        "time.seconds_left",
        "time.minutes_left",
        "time.hours_left",
        "time.hours_minutes_left",
        "messages.update_available",
        "messages.update_now",
        "messages.update_later",
        "messages.update_skip",
        "messages.update_done",
        "messages.update_failed",
        "messages.update_up_to_date",
        "messages.update_no_tool",
        "messages.update_check_failed",
    ];

    #[test]
    fn calendar_names_cover_all_languages() {
        for (code, _) in get_available_languages() {
            assert!(
                load_calendar(&code).is_some(),
                "{code}: calendar file missing/invalid"
            );
        }
    }

    #[test]
    fn all_languages_cover_required_keys() {
        let en = load_language("en").unwrap();
        for (code, _) in get_available_languages() {
            let lang = load_language(&code).unwrap();
            for key in REQUIRED_KEYS {
                let value = lang.get(key);
                assert!(
                    value != format!("{{{key}}}") && !value.is_empty(),
                    "{code}: missing or empty key '{key}'"
                );
                assert_eq!(
                    value.matches("{}").count(),
                    en.get(key).matches("{}").count(),
                    "{code}: placeholder count mismatch for '{key}'"
                );
            }
        }
    }
}
