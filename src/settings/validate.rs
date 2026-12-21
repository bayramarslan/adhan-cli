use super::{Settings, parse_hex_color};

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
