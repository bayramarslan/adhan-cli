use crate::settings::Settings;
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use salah::prelude::*;

/// (settings-file name, salah preset) pairs. salah's `Method` has no
/// name()/Display/FromStr and enums cannot be iterated, so the menu list
/// and the string->enum mapping both derive from this table. `Other` is
/// excluded: 0-degree defaults for manual configuration.
pub const METHODS: &[(&str, Method)] = &[
    ("MUSLIM_WORLD_LEAGUE", Method::MuslimWorldLeague),
    ("EGYPTIAN", Method::Egyptian),
    ("KARACHI", Method::Karachi),
    ("UMM_AL_QURA", Method::UmmAlQura),
    ("DUBAI", Method::Dubai),
    ("MOON_SIGHTING_COMMITTEE", Method::MoonsightingCommittee),
    ("NORTH_AMERICA", Method::NorthAmerica),
    ("KUWAIT", Method::Kuwait),
    ("QATAR", Method::Qatar),
    ("SINGAPORE", Method::Singapore),
    ("TEHRAN", Method::Tehran),
    ("TURKEY", Method::Turkey),
    ("OTHER", Method::Other),
];

pub const MADHABS: &[(&str, Madhab)] = &[("SHAFI", Madhab::Shafi), ("HANAFI", Madhab::Hanafi)];

pub const HIGH_LATITUDE_RULES: &[(&str, HighLatitudeRule)] = &[
    ("middle_of_the_night", HighLatitudeRule::MiddleOfTheNight),
    ("seventh_of_the_night", HighLatitudeRule::SeventhOfTheNight),
    ("twilight_angle", HighLatitudeRule::TwilightAngle),
];

/// Reachable rounding values: salah does not export its `Rounding`
/// type, so Up is borrowed from the Singapore preset (which uses it).
pub const ROUNDING_NAMES: &[&str] = &["nearest", "up"];

pub const ALL_PRAYER_KEYS: &[&str] = &[
    "fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha", "qiyam",
];

/// Tracked prayer keys from settings, in chronological order.
pub fn tracked_keys(settings: &Settings) -> Vec<&'static str> {
    let wanted: std::collections::HashSet<&str> =
        settings.prayers.split(',').map(str::trim).collect();
    ALL_PRAYER_KEYS
        .iter()
        .copied()
        .filter(|k| wanted.contains(k))
        .collect()
}

pub fn madhab_of(name: &str) -> Result<Madhab, String> {
    MADHABS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, m)| *m)
        .ok_or_else(|| format!("Unknown madhab: {name}"))
}

pub fn salah_method(name: &str) -> Result<Method, String> {
    METHODS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, m)| *m)
        .ok_or_else(|| format!("Unknown calculation method: {name}"))
}

pub struct DayTimes(pub Vec<(Prayer, DateTime<Utc>)>);

const DAY_PRAYERS: [Prayer; 7] = [
    Prayer::Fajr,
    Prayer::Sunrise,
    Prayer::Dhuhr,
    Prayer::Asr,
    Prayer::Maghrib,
    Prayer::Isha,
    Prayer::Qiyam,
];

fn prayer_key_of(prayer: Prayer) -> &'static str {
    match prayer {
        Prayer::Fajr | Prayer::FajrTomorrow => "fajr",
        Prayer::Sunrise => "sunrise",
        Prayer::Dhuhr => "dhuhr",
        Prayer::Asr => "asr",
        Prayer::Maghrib => "maghrib",
        Prayer::Isha => "isha",
        Prayer::Qiyam => "qiyam",
    }
}

/// Full salah parameters for these settings: preset or custom
/// (Method::Other angles/interval), then high-latitude rule,
/// rounding, shafaq and per-prayer adjustments.
fn parameters_for(settings: &Settings) -> Result<Parameters, String> {
    let method = salah_method(&settings.method)?;
    let madhab = madhab_of(&settings.madhab)?;
    let mut params = if method == Method::Other {
        let mut cfg = Configuration::new(settings.fajr_angle, settings.isha_angle);
        cfg.madhab(madhab).maghrib_angle(settings.maghrib_angle);
        if settings.isha_interval > 0 {
            cfg.isha_interval(settings.isha_interval as i32);
        }
        cfg.done()
    } else {
        Configuration::with(method, madhab)
    };
    params.high_latitude_rule = HIGH_LATITUDE_RULES
        .iter()
        .find(|(n, _)| *n == settings.high_latitude_rule)
        .map(|(_, r)| *r)
        .ok_or_else(|| {
            format!(
                "Unknown high latitude rule: {}",
                settings.high_latitude_rule
            )
        })?;
    match settings.rounding.as_str() {
        "nearest" => params.rounding = Method::Turkey.parameters().rounding,
        "up" => params.rounding = Method::Singapore.parameters().rounding,
        other => return Err(format!("Unknown rounding: {other}")),
    }
    // Shafaq selection is stored/validated but not applied: upstream
    // salah does not export the Shafaq type (even on main), so its
    // Ahmer/Abyad variants cannot be constructed yet.
    let a = &settings.adjustments;
    params.adjustments = TimeAdjustment::new(a.fajr, a.sunrise, a.dhuhr, a.asr, a.maghrib, a.isha);
    Ok(params)
}

pub fn compute(settings: &Settings, date: NaiveDate) -> Result<DayTimes, String> {
    let coords = Coordinates::new(settings.region.lat, settings.region.lon);
    let pt = PrayerSchedule::new()
        .on(date)
        .for_location(coords)
        .with_configuration(parameters_for(settings)?)
        .calculate()
        .map_err(|e| e.to_string())?;
    let tracked = tracked_keys(settings);
    Ok(DayTimes(
        DAY_PRAYERS
            .iter()
            .copied()
            .filter(|prayer| tracked.contains(&prayer_key_of(*prayer)))
            .map(|prayer| (prayer, pt.time(prayer)))
            .collect(),
    ))
}

pub fn tz_of(settings: &Settings) -> Tz {
    settings
        .region
        .timezone
        .parse()
        .unwrap_or(chrono_tz::Europe::Istanbul)
}

pub fn in_tz(dt: DateTime<Utc>, tz: Tz) -> DateTime<Tz> {
    dt.with_timezone(&tz)
}
pub fn now_in(settings: &Settings) -> DateTime<Tz> {
    Utc::now().with_timezone(&tz_of(settings))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_listed_method_resolves_and_names_are_unique() {
        for (name, method) in METHODS {
            assert_eq!(salah_method(name), Ok(*method));
        }
        let mut names: Vec<_> = METHODS.iter().map(|(n, _)| *n).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), METHODS.len());
        assert!(salah_method("UOIF").is_err());
        assert!(salah_method("").is_err());
    }
}

#[cfg(test)]
mod params_tests {
    use super::*;

    #[test]
    fn adjustments_shift_times() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let base = compute(&Settings::default(), date).unwrap();
        let mut adjusted = Settings::default();
        adjusted.adjustments.fajr = 5;
        let shifted = compute(&adjusted, date).unwrap();
        assert_eq!(shifted.0[0].1 - base.0[0].1, chrono::Duration::minutes(5));
    }

    #[test]
    fn tracked_prayers_filter_days() {
        let s = Settings {
            prayers: "fajr,asr".into(),
            ..Settings::default()
        };
        let day = compute(&s, NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()).unwrap();
        assert_eq!(day.0.len(), 2);
    }
}
