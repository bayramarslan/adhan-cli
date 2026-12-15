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
];

pub const MADHABS: &[(&str, Madhab)] = &[("SHAFI", Madhab::Shafi), ("HANAFI", Madhab::Hanafi)];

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

pub struct DayTimes(pub [(Prayer, DateTime<Utc>); 6]);

const DAY_PRAYERS: [Prayer; 6] = [
    Prayer::Fajr,
    Prayer::Sunrise,
    Prayer::Dhuhr,
    Prayer::Asr,
    Prayer::Maghrib,
    Prayer::Isha,
];

pub fn compute(settings: &Settings, date: NaiveDate) -> Result<DayTimes, String> {
    let coords = Coordinates::new(settings.region.lat, settings.region.lon);
    let params = Configuration::with(
        salah_method(&settings.method)?,
        madhab_of(&settings.madhab)?,
    );
    let pt = PrayerSchedule::new()
        .on(date)
        .for_location(coords)
        .with_configuration(params)
        .calculate()
        .map_err(|e| e.to_string())?;
    Ok(DayTimes(DAY_PRAYERS.map(|p| (p, pt.time(p)))))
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
