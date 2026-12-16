use crate::language::LangData;
use std::time::Duration;

/// Shared HTTP client (connection pooling + one TLS setup per process,
/// instead of a fresh client per request).
pub fn http_client() -> &'static reqwest::blocking::Client {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(reqwest::blocking::Client::new)
}

/// Resolve the IANA timezone for coordinates via a lookup API.
/// Returns `None` on any network/parse failure (callers decide the fallback:
/// keep the current timezone, or pick manually from the built-in list).
pub fn resolve_timezone_api(lat: f64, lon: f64) -> Option<String> {
    let url = format!("https://timeapi.io/api/TimeZone/coordinate?latitude={lat}&longitude={lon}");
    let resp = http_client()
        .get(&url)
        .timeout(Duration::from_secs(3))
        .send()
        .ok()?;
    let json = resp.json::<serde_json::Value>().ok()?;
    json.get("timeZone")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// All IANA timezone names (built-in list, no network needed).
pub fn all_timezones() -> Vec<String> {
    chrono_tz::TZ_VARIANTS
        .iter()
        .map(|tz| tz.to_string())
        .collect()
}

/// Remaining-time rules (ceil minutes above 60s):
/// - under 60s: seconds only (floor)
/// - otherwise total minutes rounded up, split into hours+minutes;
///   when minutes are 0, hours only.
pub fn format_time_delta(d: Duration, lang: &LangData) -> String {
    let ms = d.as_millis() as u64;
    if ms < 60_000 {
        return lang.fmt("time.seconds_left", &[&format!("{}", ms / 1000)]);
    }
    let ceil_min = ms.div_ceil(60_000);
    let h = ceil_min / 60;
    let m = ceil_min % 60;
    if h > 0 && m > 0 {
        lang.fmt("time.hours_minutes_left", &[&h.to_string(), &m.to_string()])
    } else if h > 0 {
        lang.fmt("time.hours_left", &[&h.to_string()])
    } else {
        lang.fmt("time.minutes_left", &[&m.to_string()])
    }
}

/// Turkish-aware case folding for search. U+0130 lowercases to
/// `i` + combining dot (U+0307) in Rust, so plain `i` would never match
/// it; this maps it (and other Turkish letters) to their ASCII base.
pub fn fold_tr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let lc = match c {
            '\u{130}' => 'i',
            'I' => '\u{131}',
            _ => c,
        };
        for l in lc.to_lowercase() {
            out.push(match l {
                '\u{fc}' => 'u',
                '\u{f6}' => 'o',
                '\u{15f}' => 's',
                '\u{e7}' => 'c',
                '\u{11f}' => 'g',
                '\u{131}' => 'i',
                '\u{e2}' => 'a',
                '\u{ee}' => 'i',
                '\u{fb}' => 'u',
                other => other,
            });
        }
    }
    out
}

/// Score of `pattern` as a subsequence of `item`; substring matches score higher.
pub fn fuzzy_score_tr(item_folded: &str, pattern_folded: &str) -> Option<i64> {
    if pattern_folded.is_empty() {
        return Some(0);
    }
    if let Some(pos) = item_folded.find(pattern_folded) {
        return Some(1000 - pos as i64 - item_folded.len() as i64 / 16);
    }
    let mut it = item_folded.chars();
    for pc in pattern_folded.chars() {
        match it.by_ref().find(|&c| c == pc) {
            Some(_) => {}
            None => return None,
        }
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remaining_time_rules() {
        let en = crate::language::load_language("en").unwrap();
        let at = |secs: u64, sub_ms: u32| Duration::new(secs, sub_ms * 1_000_000);
        // under 60s: floor seconds
        assert_eq!(format_time_delta(at(0, 0), &en), "in 0 sec");
        assert_eq!(format_time_delta(at(59, 900), &en), "in 59 sec");
        // minutes are rounded up: 61s -> 2 minutes, 2h47m59s -> 2h 48m
        assert_eq!(format_time_delta(at(61, 0), &en), "in 2 min");
        assert_eq!(
            format_time_delta(at(2 * 3600 + 47 * 60 + 59, 0), &en),
            "in 2 hr 48 min"
        );
        // exact hour boundary: minutes component is 0 -> hours only
        assert_eq!(format_time_delta(at(3600, 0), &en), "in 1 hr");
        // 59m30s ceils to a full hour
        assert_eq!(format_time_delta(at(59 * 60 + 30, 0), &en), "in 1 hr");
        // exact minutes stay exact
        assert_eq!(format_time_delta(at(120, 0), &en), "in 2 min");
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn nearest_zone_from_system_db() {
        let istanbul = nearest_timezone(41.0053702, 28.6825162).unwrap();
        assert_eq!(istanbul.name, "Europe/Istanbul");
        assert!(istanbul.is_confident());
        let phoenix = nearest_timezone(33.4484, -112.074).unwrap();
        assert_eq!(phoenix.name, "America/Phoenix");
        assert!(phoenix.is_confident());
        // Borderline: Denver vs Phoenix nearly tied -> not confident.
        let kayenta = nearest_timezone(36.9981, -109.0452).unwrap();
        assert!(!kayenta.is_confident());
    }
    #[test]
    fn turkish_fold() {
        assert_eq!(fold_tr("\u{130}stanbul"), "istanbul");
        assert_eq!(fold_tr("I\u{11f}d\u{131}r"), "igdir");
        assert_eq!(fold_tr("T\u{fc}rkiye"), "turkiye");
        assert_eq!(fold_tr("\u{15e}anl\u{131}urfa"), "sanliurfa");
        assert_eq!(fold_tr("\u{130}STANBUL"), "istanbul");
        assert_eq!(fold_tr("Ankara"), "ankara");
    }
    #[test]
    fn turkish_fuzzy_match() {
        assert!(fuzzy_score_tr(&fold_tr("\u{130}stanbul (34)"), &fold_tr("i")).is_some());
        assert!(fuzzy_score_tr(&fold_tr("\u{130}stanbul (34)"), &fold_tr("\u{130}ST")).is_some());
        assert!(
            fuzzy_score_tr(&fold_tr("I\u{11f}d\u{131}r"), &fold_tr("\u{131}\u{11f}")).is_some()
        );
        assert!(fuzzy_score_tr(&fold_tr("T\u{fc}rkiye (TR)"), &fold_tr("turkiye")).is_some());
        assert!(fuzzy_score_tr(&fold_tr("\u{15e}anl\u{131}urfa"), &fold_tr("sanli")).is_some());
        assert!(fuzzy_score_tr(&fold_tr("\u{130}stanbul"), &fold_tr("xyz")).is_none());
        let a = fuzzy_score_tr("istanbul", "ist").unwrap();
        let b = fuzzy_score_tr("i...s...t", "ist").unwrap();
        assert!(a > b);
    }
}

/// Nearest IANA zone from the system tz database (`zone.tab` /
/// `zone1979.tab`: principal-city coordinates per zone), with the
/// distance to the runner-up zone for confidence checks.
#[derive(Debug, Clone, PartialEq)]
pub struct NearestZone {
    pub name: String,
    pub distance: f64,
    pub second_distance: f64,
}

impl NearestZone {
    /// Confident when the nearest zone is close and clearly closer
    /// than the runner-up (e.g. not a borderline case like Kayenta,
    /// where Phoenix is only ~0.05 degrees farther than Denver).
    pub fn is_confident(&self) -> bool {
        self.distance <= 5.0 && self.second_distance - self.distance >= 1.0
    }
}

fn parse_zone_coord(token: &str, is_lon: bool) -> Option<f64> {
    let (sign, rest) = if let Some(r) = token.strip_prefix('-') {
        (-1.0, r)
    } else {
        (1.0, token.strip_prefix('+')?)
    };
    if !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    // Latitude: HHMM[SS]; longitude: HHHMM[SS] (deg digits by total length).
    let deg_digits = match (is_lon, rest.len()) {
        (_, 4) => 2,
        (false, 6) => 2,
        (true, 5) => 3,
        (true, 7) => 3,
        (true, 6) => 2,
        _ => return None,
    };
    let deg: f64 = rest[..deg_digits].parse().ok()?;
    let min: f64 = rest[deg_digits..deg_digits + 2].parse().ok()?;
    let sec: f64 = if rest.len() >= deg_digits + 4 {
        rest[deg_digits + 2..deg_digits + 4].parse().ok()?
    } else {
        0.0
    };
    Some(sign * (deg + min / 60.0 + sec / 3600.0))
}

/// Nearest zone by principal-city coordinates from the system tz
/// database. Returns `None` when no readable `zone.tab` exists
/// (e.g. native Windows).
pub fn nearest_timezone(lat: f64, lon: f64) -> Option<NearestZone> {
    let mut text = None;
    for path in [
        "/usr/share/zoneinfo/zone.tab",
        "/usr/share/zoneinfo/zone1979.tab",
    ] {
        if let Ok(t) = std::fs::read_to_string(path) {
            text = Some(t);
            break;
        }
    }
    let text = text?;
    let scaled_lon = |zone_lon: f64| (zone_lon - lon) * lat.to_radians().cos();
    let mut candidates: Vec<(f64, String)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 {
            continue;
        }
        let coords = fields[1];
        let Some(second_sign) = coords[1..].find(['+', '-']).map(|i| i + 1) else {
            continue;
        };
        let (Some(zlat), Some(zlon)) = (
            parse_zone_coord(&coords[..second_sign], false),
            parse_zone_coord(&coords[second_sign..], true),
        ) else {
            continue;
        };
        let dist = ((zlat - lat).powi(2) + scaled_lon(zlon).powi(2)).sqrt();
        candidates.push((dist, fields[2].to_string()));
    }
    candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let (distance, name) = candidates.first()?.clone();
    let second_distance = candidates.get(1).map(|c| c.0).unwrap_or(f64::INFINITY);
    Some(NearestZone {
        name,
        distance,
        second_distance,
    })
}
