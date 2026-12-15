use include_dir::{include_dir, Dir};
use serde_json::Value;

static LANG_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/lang");

pub struct LangData(pub Value);
impl LangData {
    pub fn get(&self, path: &str) -> String {
        let mut cur = &self.0;
        for p in path.split('.') {
            match cur.get(p) {
                Some(v) => cur = v,
                None => return format!("{{{path}}}"),
            }
        }
        cur.as_str().unwrap_or("").to_string()
    }
    pub fn fmt(&self, path: &str, args: &[&str]) -> String {
        let mut s = self.get(path);
        for a in args {
            s = s.replacen("{}", a, 1);
        }
        s
    }
    pub fn name(&self) -> String {
        self.get("name")
    }
}

pub fn load_language(code: &str) -> Result<LangData, String> {
    let file = format!("{code}.json");
    let f = LANG_DIR
        .get_file(&file)
        .ok_or_else(|| format!("Language file not found: lang/{file}"))?;
    let v: Value = serde_json::from_slice(f.contents())
        .map_err(|e| format!("Invalid JSON file: lang/{file}: {e}"))?;
    Ok(LangData(v))
}

pub fn get_available_languages() -> Vec<(String, String)> {
    // Embedded lang files never change at runtime; parse them once.
    static CACHE: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    return CACHE.get_or_init(scan_languages).clone();

    #[allow(unreachable_code)]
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
            if let Ok(v) = serde_json::from_slice::<Value>(contents) {
                if let Some(n) = v.get("name").and_then(|x| x.as_str()) {
                    if !n.is_empty() {
                        out.push((stem.to_string(), n.to_string()));
                    }
                }
            }
        }
        out.sort();
        out
    }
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
        "menu.time_format",
        "menu.calendar",
        "menu.date_format",
        "menu.active_color",
        "menu.prayer_times",
        "menu.show_settings",
        "menu.exit",
        "prayers.fajr",
        "prayers.sunrise",
        "prayers.dhuhr",
        "prayers.asr",
        "prayers.maghrib",
        "prayers.isha",
        "messages.current_settings",
        "messages.location_label",
        "messages.location_updated",
        "messages.language_label",
        "messages.language_updated",
        "messages.method_label",
        "messages.method_updated",
        "messages.timezone_label",
        "messages.timezone_updated",
        "messages.time_label",
        "messages.resolving_timezone",
        "messages.select_timezone",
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
        "time.seconds_left",
        "time.minutes_left",
        "time.hours_left",
        "time.hours_minutes_left",
    ];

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
