use crate::settings::Settings;
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use salah::prelude::*;

/// (settings-file name, salah preset) pairs. salah's `Method` has no
/// name()/Display/FromStr and enums cannot be iterated, so the menu list
/// and the string->enum mapping both derive from this table. `OTHER`
/// uses 0-degree defaults unless custom angles/interval are configured.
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
pub const ROUNDING_NAMES: &[&str] = &["preset", "nearest", "up"];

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
        // Keep whatever the method preset (or OTHER) built.
        "preset" => {}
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

pub fn filter_tracked(all: &DayTimes, settings: &Settings) -> DayTimes {
    let tracked = tracked_keys(settings);
    DayTimes(
        all.0
            .iter()
            .copied()
            .filter(|(prayer, _)| tracked.contains(&prayer_key_of(*prayer)))
            .collect(),
    )
}

pub fn compute(settings: &Settings, date: NaiveDate) -> Result<DayTimes, String> {
    let all = compute_all(settings, date)?;
    Ok(filter_tracked(&all, settings))
}

/// Approximate Maghrib sunset delay for the custom `OTHER` method.
/// salah stores `maghrib_angle` without applying it; ~4/cos(lat) min
/// per degree, clamped near the poles so extreme latitudes stay bounded.
fn maghrib_delay_for(method: &str, maghrib_angle: f64, lat: f64) -> chrono::Duration {
    if method == "OTHER" && maghrib_angle > 0.0 {
        let cos_lat = lat.to_radians().cos().abs().max(0.05);
        let minutes = (maghrib_angle * 4.0 / cos_lat).clamp(0.0, 180.0);
        chrono::Duration::minutes(minutes.round() as i64)
    } else {
        chrono::Duration::zero()
    }
}

/// Guard against upstream `salah` panicking inside `SolarTime::new`
/// (`solar.rs:154`) when the sun never rises or sets (polar day/night
/// or exact poles). Release builds use `panic = "abort"`, so check
/// mathematically before invoking `salah`.
fn check_polar_bounds(lat: f64, date: NaiveDate) -> Result<(), String> {
    use chrono::Datelike;
    if !lat.is_finite() || lat.abs() >= 89.5 {
        return Err(format!(
            "Prayer times cannot be calculated at latitude {lat}° (polar region)"
        ));
    }
    if lat.abs() < 65.0 {
        return Ok(());
    }
    let lat_rad = lat.to_radians();
    // Standard sunrise/sunset solar altitude used by salah (-50 arcmin).
    let sin_alt = (-50.0_f64 / 60.0).to_radians().sin();
    // Check yesterday through date + 2 because PrayerTimes::new builds
    // SolarTime for both `date` and `date + 1` (each reading ±1 day).
    // Keep a small safety margin around Meeus solar declination so
    // salah's sunrise/sunset/transit hour-angle math never produces NaN/None.
    for offset in [-1i64, 0, 1, 2] {
        let d = date + chrono::Duration::days(offset);
        let jd = d.num_days_from_ce() as f64 - 730_120.5; // days since J2000.0
        let g = (357.529 + 0.985_600_28 * jd).to_radians();
        let l =
            (280.459 + 0.985_647_36 * jd + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
        let eps = (23.439 - 0.000_000_36 * jd).to_radians();
        let decl_rad = (eps.sin() * l.sin()).asin();
        let term1 = sin_alt - (lat_rad.sin() * decl_rad.sin());
        let term2 = lat_rad.cos() * decl_rad.cos();
        if term2.abs() < 1e-6 || (term1 / term2).abs() >= 0.98 {
            return Err(format!(
                "Prayer times cannot be calculated for latitude {lat}° on {date} (polar day/night)"
            ));
        }
    }
    Ok(())
}

/// Full prayer schedule for a day, regardless of which prayers are
/// included in the tracked-prayers setting.
pub fn compute_all(settings: &Settings, date: NaiveDate) -> Result<DayTimes, String> {
    check_polar_bounds(settings.region.lat, date)?;
    let coords = Coordinates::new(settings.region.lat, settings.region.lon);
    let pt = PrayerSchedule::new()
        .on(date)
        .for_location(coords)
        .with_configuration(parameters_for(settings)?)
        .calculate()
        .map_err(|e| e.to_string())?;
    let maghrib_delay = maghrib_delay_for(
        &settings.method,
        settings.maghrib_angle,
        settings.region.lat,
    );
    Ok(DayTimes(
        DAY_PRAYERS
            .iter()
            .copied()
            .map(|prayer| {
                let t = pt.time(prayer);
                if prayer == Prayer::Maghrib {
                    (prayer, t + maghrib_delay)
                } else {
                    (prayer, t)
                }
            })
            .collect(),
    ))
}

/// Return the current prayer only when it is in the tracked list.
///
/// An untracked prayer still ends the previous prayer period. For example,
/// after Isha begins, Maghrib is no longer the current prayer even if Isha
/// is absent from the tracked-prayers setting.
pub fn current_tracked(tracked: &DayTimes, all: &DayTimes, now: DateTime<Utc>) -> Option<Prayer> {
    let current = all
        .0
        .iter()
        .rfind(|(_, time)| *time <= now)
        .map(|(p, _)| *p)?;
    tracked
        .0
        .iter()
        .find(|(p, _)| *p == current)
        .map(|(p, _)| *p)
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

    fn time_of(day: &DayTimes, prayer: Prayer) -> DateTime<Utc> {
        day.0
            .iter()
            .find(|(p, _)| *p == prayer)
            .map(|(_, t)| *t)
            .unwrap()
    }

    #[test]
    fn each_adjustment_shifts_only_its_prayer() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let base = compute(&Settings::default(), date).unwrap();
        let mut adjusted = Settings::default();
        adjusted.adjustments.fajr = -3;
        adjusted.adjustments.sunrise = 2;
        adjusted.adjustments.dhuhr = 4;
        adjusted.adjustments.asr = -7;
        adjusted.adjustments.maghrib = 6;
        adjusted.adjustments.isha = -1;
        let shifted = compute(&adjusted, date).unwrap();
        for (prayer, delta) in [
            (Prayer::Fajr, -3),
            (Prayer::Sunrise, 2),
            (Prayer::Dhuhr, 4),
            (Prayer::Asr, -7),
            (Prayer::Maghrib, 6),
            (Prayer::Isha, -1),
        ] {
            assert_eq!(
                time_of(&shifted, prayer) - time_of(&base, prayer),
                chrono::Duration::minutes(delta),
                "{prayer:?}"
            );
        }
    }

    fn other_settings() -> Settings {
        Settings {
            method: "OTHER".into(),
            ..Settings::default()
        }
    }

    #[test]
    fn fajr_angle_shifts_only_fajr() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let mut wide = other_settings();
        wide.fajr_angle = 18.0;
        let mut narrow = other_settings();
        narrow.fajr_angle = 15.0;
        let wide_day = compute(&wide, date).unwrap();
        let narrow_day = compute(&narrow, date).unwrap();
        // Smaller depression angle -> sun reaches it later -> Fajr later.
        let delta = time_of(&narrow_day, Prayer::Fajr) - time_of(&wide_day, Prayer::Fajr);
        assert!(
            delta >= chrono::Duration::minutes(5),
            "fajr delta {delta:?}"
        );
        for prayer in [
            Prayer::Sunrise,
            Prayer::Dhuhr,
            Prayer::Asr,
            Prayer::Maghrib,
            Prayer::Isha,
        ] {
            assert_eq!(
                time_of(&narrow_day, prayer),
                time_of(&wide_day, prayer),
                "{prayer:?}"
            );
        }
    }

    #[test]
    fn isha_angle_shifts_only_isha() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let mut wide = other_settings();
        wide.isha_angle = 17.0;
        let mut narrow = other_settings();
        narrow.isha_angle = 15.0;
        let wide_day = compute(&wide, date).unwrap();
        let narrow_day = compute(&narrow, date).unwrap();
        // Smaller depression angle -> Isha earlier.
        let delta = time_of(&wide_day, Prayer::Isha) - time_of(&narrow_day, Prayer::Isha);
        assert!(
            delta >= chrono::Duration::minutes(5),
            "isha delta {delta:?}"
        );
        for prayer in [
            Prayer::Fajr,
            Prayer::Sunrise,
            Prayer::Dhuhr,
            Prayer::Asr,
            Prayer::Maghrib,
        ] {
            assert_eq!(
                time_of(&narrow_day, prayer),
                time_of(&wide_day, prayer),
                "{prayer:?}"
            );
        }
    }

    #[test]
    fn maghrib_angle_delays_maghrib_approximately() {
        // salah ignores maghrib_angle; compute() applies an
        // approximate sunset delay (see there). 5° at Istanbul's
        // latitude is roughly 26 minutes.
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let plain = compute(&other_settings(), date).unwrap();
        let mut angled = other_settings();
        angled.maghrib_angle = 5.0;
        let shifted = compute(&angled, date).unwrap();
        let delta = time_of(&shifted, Prayer::Maghrib) - time_of(&plain, Prayer::Maghrib);
        assert!(
            delta >= chrono::Duration::minutes(20) && delta <= chrono::Duration::minutes(32),
            "maghrib delta {delta:?}"
        );
        for prayer in [
            Prayer::Fajr,
            Prayer::Sunrise,
            Prayer::Dhuhr,
            Prayer::Asr,
            Prayer::Isha,
        ] {
            assert_eq!(
                time_of(&shifted, prayer),
                time_of(&plain, prayer),
                "{prayer:?}"
            );
        }
    }

    #[test]
    fn maghrib_angle_polar_latitude_is_bounded() {
        for lat in [90.0, -90.0, 89.9, -89.9] {
            let delta = maghrib_delay_for("OTHER", 5.0, lat);
            assert!(
                delta >= chrono::Duration::zero() && delta <= chrono::Duration::minutes(180),
                "lat {lat}: delta {delta:?}"
            );
        }
        assert_eq!(
            maghrib_delay_for("TURKEY", 5.0, 41.0),
            chrono::Duration::zero()
        );
        assert_eq!(
            maghrib_delay_for("OTHER", 0.0, 41.0),
            chrono::Duration::zero()
        );
    }

    #[test]
    fn polar_latitudes_return_error_instead_of_panicking() {
        let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        for lat in [
            64.1, 66.5, 69.6, 75.0, 80.0, 85.0, 89.9, 90.0, -66.5, -75.0, -90.0,
        ] {
            let mut s = Settings::default();
            s.region.lat = lat;
            s.region.lon = 0.0;
            for offset in 0..365 {
                let date = start + chrono::Duration::days(offset);
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    compute_all(&s, date)
                }));
                assert!(res.is_ok(), "panicked at lat={lat}, date={date}");
            }
        }
        // Reykjavik (64.1°N) must remain valid year-round.
        let mut reykjavik = Settings::default();
        reykjavik.region.lat = 64.1466;
        reykjavik.region.lon = -21.9426;
        for offset in 0..365 {
            let date = start + chrono::Duration::days(offset);
            assert!(
                compute_all(&reykjavik, date).is_ok(),
                "Reykjavik failed on {date}"
            );
        }
        // Exact poles must return Err.
        let mut pole = Settings::default();
        pole.region.lat = 90.0;
        assert!(compute_all(&pole, start).is_err());
    }

    #[test]
    fn isha_interval_is_relative_to_maghrib() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let mut interval = other_settings();
        interval.isha_interval = 90;
        let by_interval = compute(&interval, date).unwrap();
        let gap = time_of(&by_interval, Prayer::Isha) - time_of(&by_interval, Prayer::Maghrib);
        assert!(
            (gap - chrono::Duration::minutes(90)).abs() <= chrono::Duration::minutes(1),
            "isha-maghrib gap {gap:?}"
        );
        // And it must differ from the purely angle-based Isha.
        let by_angle = compute(&other_settings(), date).unwrap();
        assert_ne!(
            time_of(&by_interval, Prayer::Isha),
            time_of(&by_angle, Prayer::Isha)
        );
    }

    #[test]
    fn preset_rounding_keeps_method_rounding() {
        // Singapore's preset rounds up; "preset" must keep that, an
        // explicit "nearest" overrides it.
        let mut s = Settings {
            method: "SINGAPORE".into(),
            rounding: "preset".into(),
            ..Settings::default()
        };
        assert_eq!(
            parameters_for(&s).unwrap().rounding,
            Method::Singapore.parameters().rounding
        );
        s.rounding = "nearest".into();
        assert_eq!(
            parameters_for(&s).unwrap().rounding,
            Method::Turkey.parameters().rounding
        );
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

    #[test]
    fn untracked_next_prayer_ends_tracked_current_period() {
        use chrono::TimeZone;

        let maghrib = Utc.with_ymd_and_hms(2026, 12, 15, 18, 0, 0).unwrap();
        let isha = Utc.with_ymd_and_hms(2026, 12, 15, 20, 0, 0).unwrap();
        let tracked = DayTimes(vec![(Prayer::Maghrib, maghrib)]);
        let all = DayTimes(vec![(Prayer::Maghrib, maghrib), (Prayer::Isha, isha)]);

        let before_isha = Utc.with_ymd_and_hms(2026, 12, 15, 19, 0, 0).unwrap();
        assert_eq!(
            current_tracked(&tracked, &all, before_isha),
            Some(Prayer::Maghrib)
        );

        let after_isha = Utc.with_ymd_and_hms(2026, 12, 15, 21, 0, 0).unwrap();
        assert_eq!(current_tracked(&tracked, &all, after_isha), None);
    }
}
