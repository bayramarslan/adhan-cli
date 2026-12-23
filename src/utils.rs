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

mod geo;
mod icons;
mod search;

pub use geo::{GeoLocation, detect_ip_location, geocode_city, nearest_timezone, reverse_geocode};
pub use icons::{ICONS, apply_icon_style, icon_emoji, marker_for_style};
pub use search::{fold_tr, fuzzy_score_tr};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remaining_time_rules() {
        let en = crate::language::load_language_with_style("en", "emoji").unwrap();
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
}
