use crate::language::LangData;
use std::time::Duration;

/// Shared HTTP client (connection pooling + one TLS setup per process,
/// instead of a fresh client per request). A connect timeout bounds
/// dead-network stalls; every call site also sets a total timeout.
pub fn http_client() -> &'static reqwest::blocking::Client {
    static CLIENT: std::sync::LazyLock<reqwest::blocking::Client> =
        std::sync::LazyLock::new(|| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .build()
                .unwrap_or_else(|_| reqwest::blocking::Client::new())
        });
    &CLIENT
}

/// Resolve the IANA timezone for coordinates via a lookup API.
/// Returns `None` on any network/parse failure (callers decide the fallback:
/// keep the current timezone, or pick manually from the built-in list).
pub fn resolve_timezone_api(lat: f64, lon: f64) -> Option<String> {
    // Primary: Open-Meteo (keyless, reliable). Its forecast endpoint
    // reports the IANA zone for a position only with `timezone=auto`;
    // without it every coordinate comes back as GMT.
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&timezone=auto&current_weather=true"
    );
    if let Ok(resp) = http_client()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        && resp.status().is_success()
        && let Ok(json) = resp.json::<serde_json::Value>()
        && let Some(tz) = json
            .get("timezone")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && s.parse::<chrono_tz::Tz>().is_ok())
    {
        return Some(tz.to_string());
    }

    // Fallback: timeapi.io, which is intermittently flaky (502s) for
    // some coordinates — retry a few times with backoff.
    let url = format!("https://timeapi.io/api/TimeZone/coordinate?latitude={lat}&longitude={lon}");
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(400 * (1 << (attempt - 1))));
        }
        let resp = http_client()
            .get(&url)
            .timeout(Duration::from_secs(4))
            .send();
        if let Ok(resp) = resp
            && resp.status().is_success()
            && let Ok(json) = resp.json::<serde_json::Value>()
            && let Some(tz) = json
                .get("timeZone")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        {
            return Some(tz.to_string());
        }
    }
    None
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
    fn icon_style_none_and_nerd() {
        // none: emoji + following space removed, countdown keeps "·".
        assert_eq!(
            apply_icon_style("⏳️ Saat   : 15:19", "none"),
            "Saat   : 15:19"
        );
        assert_eq!(
            apply_icon_style("Akşam  : 17:44 ⏰️ 2 sa sonra", "none"),
            "Akşam  : 17:44 · 2 sa sonra"
        );
        // nerd: emoji replaced by glyph + two spaces (emoji are
        // two cells wide; this keeps text columns aligned).
        assert_eq!(apply_icon_style("🌐️ Dil", "nerd"), "\u{f0ac}  Dil");
        // emoji (default) and unknown styles pass through unchanged.
        assert_eq!(apply_icon_style("🌐️ Dil", "emoji"), "🌐️ Dil");
        assert_eq!(apply_icon_style("🌐️ Dil", "mono"), "🌐️ Dil");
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

/// A resolved geographic position with human-readable place names.
#[derive(Debug, Clone, PartialEq)]
pub struct GeoLocation {
    pub lat: f64,
    pub lon: f64,
    pub country: String,
    pub city: String,
    pub district: String,
}

fn get_json(url: &str) -> Option<serde_json::Value> {
    let resp = http_client()
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .ok()?;
    resp.json().ok()
}

/// Approximate location from the public IP address (no API key).
/// Used as a fallback when the region picker API is unavailable.
pub fn detect_ip_location() -> Option<GeoLocation> {
    let json = get_json("https://ipwho.is/")?;
    if json.get("success")?.as_bool() != Some(true) {
        return None;
    }
    let lat = json.get("latitude")?.as_f64()?;
    let lon = json.get("longitude")?.as_f64()?;
    let country = json.get("country")?.as_str()?.to_string();
    let region = json.get("region").and_then(|v| v.as_str()).unwrap_or("");
    let city = json.get("city").and_then(|v| v.as_str()).unwrap_or("");
    Some(GeoLocation {
        lat,
        lon,
        country,
        city: if region.is_empty() {
            city.to_string()
        } else {
            region.to_string()
        },
        district: city.to_string(),
    })
}

/// Place names for manual coordinates via reverse geocoding.
/// Falls back to a formatted coordinate label when unavailable.
pub fn reverse_geocode(lat: f64, lon: f64, lang: &str) -> GeoLocation {
    let url = format!(
        "https://api.bigdatacloud.net/data/reverse-geocode-client?latitude={lat}&longitude={lon}&localityLanguage={lang}"
    );
    let fallback = || GeoLocation {
        lat,
        lon,
        country: "Custom".to_string(),
        city: "Custom".to_string(),
        district: format!("{lat:.4}, {lon:.4}"),
    };
    let Some(json) = get_json(&url) else {
        return fallback();
    };
    let country = json
        .get("countryName")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let city = json.get("city").and_then(|v| v.as_str()).unwrap_or("");
    let locality = json.get("locality").and_then(|v| v.as_str()).unwrap_or("");
    if country.is_empty() && city.is_empty() && locality.is_empty() {
        return fallback();
    }
    GeoLocation {
        lat,
        lon,
        country: if country.is_empty() {
            "Custom".to_string()
        } else {
            country.to_string()
        },
        city: if city.is_empty() {
            locality.to_string()
        } else {
            city.to_string()
        },
        district: if locality.is_empty() {
            city.to_string()
        } else {
            locality.to_string()
        },
    }
}

/// Geocode a city name (optional country filter) via Open-Meteo's
/// free, keyless API. Returns the location plus its IANA timezone.
pub fn geocode_city(name: &str, country: Option<&str>) -> Option<(GeoLocation, Option<String>)> {
    let enc = |s: &str| {
        s.replace('%', "%25")
            .replace(' ', "%20")
            .replace('&', "%26")
    };
    let mut url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&format=json",
        enc(name)
    );
    let country_code = country.map(|c| {
        let u = c.to_uppercase();
        if u == "UK" { "GB".to_string() } else { u }
    });
    if let Some(c) = &country_code
        && c.len() == 2
    {
        url.push_str(&format!("&countryCode={c}"));
    }
    let json = get_json(&url)?;
    let results = json.get("results")?.as_array()?;
    let r = match country {
        // Full country names can't be sent as countryCode; take the
        // first result whose country name contains the query.
        Some(c) if c.len() > 2 => results
            .iter()
            .find(|r| {
                r.get("country")
                    .and_then(|v| v.as_str())
                    .is_some_and(|country| country.to_lowercase().contains(&c.to_lowercase()))
            })
            .or_else(|| results.first())?,
        _ => results.first()?,
    };
    let lat = r.get("latitude")?.as_f64()?;
    let lon = r.get("longitude")?.as_f64()?;
    let city_name = r.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let admin1 = r.get("admin1").and_then(|v| v.as_str()).unwrap_or("");
    let country_name = r.get("country").and_then(|v| v.as_str()).unwrap_or("");
    let timezone = r
        .get("timezone")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Some((
        GeoLocation {
            lat,
            lon,
            country: country_name.to_string(),
            city: if admin1.is_empty() {
                city_name.to_string()
            } else {
                admin1.to_string()
            },
            district: city_name.to_string(),
        },
        timezone,
    ))
}

/// Emoji -> Nerd Font (Font Awesome) glyph replacements. Only glyphs
/// verified present in common Nerd Fonts are mapped; unmapped emojis
/// are kept as-is.
pub const NERD_ICONS: &[(&str, &str)] = &[
    ("🌐", "\u{f0ac}"),
    ("📍", "\u{f041}"),
    ("🕌", "\u{eed3}"),
    ("📏", "\u{f0e97}"),
    ("📐", "\u{ee31}"),
    ("📿", "\u{eeda}"),
    ("🎨", "\u{f1fc}"),
    ("📡", "\u{f017}"),
    ("📖", "\u{eedc}"),
    ("🧭", "\u{f14e}"),
    ("🔢", "\u{f162}"),
    ("🔧", "\u{f1de}"),
    ("⏱️", "\u{f2f2}"),
    ("📅", "\u{f073}"),
    ("🗓️", "\u{f073}"),
    ("🔙", "\u{f060}"),
    ("🔄", "\u{f01e}"),
    ("✋", "\u{f256}"),
    ("📁", "\u{f07b}"),
    ("⏳️", "\u{f017}"),
    ("⏰️", "\u{f0f3}"),
    ("⚖️", "\u{f24e}"),
    ("🌙", "\u{f186}"),
    ("🌅", "\u{f185}"),
    ("☀️", "\u{f185}"),
    ("⛅️", "\u{f185}"),
    ("🌇", "\u{f185}"),
    ("🌃", "\u{f186}"),
    ("🌌", "\u{f005}"),
];

/// Apply an icon style to rendered text: `nerd` swaps known emojis
/// for Nerd Font glyphs, `none` strips them, otherwise unchanged.
pub fn apply_icon_style(text: &str, style: &str) -> String {
    match style {
        "nerd" => {
            let mut out = text.to_string();
            for (emoji, glyph) in NERD_ICONS {
                // Emoji occupy two terminal cells; Nerd Font glyphs
                // one. Keep two spaces where the emoji had its
                // trailing space so text columns stay aligned
                // across icon styles.
                let wide = format!("{glyph}  ");
                let plain = format!("{glyph} ");
                out = out.replace(&format!("{emoji}\u{fe0f} "), &wide);
                out = out.replace(&format!("{emoji} "), &wide);
                out = out.replace(&format!("{emoji}\u{fe0f}"), &plain);
                out = out.replace(emoji, &plain);
            }
            out
        }
        "none" => {
            let mut out = text.to_string();
            // Keep a visible separator where the countdown alarm icon was.
            out = out.replace("⏰\u{fe0f} ", "· ");
            out = out.replace("⏰ ", "· ");
            for (emoji, _) in NERD_ICONS {
                // Remove the emoji together with one following space so
                // no stray gap remains where the icon used to be.
                out = out.replace(&format!("{emoji}\u{fe0f} "), "");
                out = out.replace(&format!("{emoji} "), "");
                out = out.replace(&format!("{emoji}\u{fe0f}"), "");
                out = out.replace(emoji, "");
            }
            out
        }
        _ => text.to_string(),
    }
}
