use super::*;

pub(crate) fn tomorrow_next_prayer(
    settings: &Settings,
    now: DateTime<chrono_tz::Tz>,
) -> Option<(salah::prelude::Prayer, DateTime<chrono_tz::Tz>)> {
    let day = compute(settings, now.date_naive() + Duration::days(1)).ok()?;
    day.0
        .first()
        .map(|(prayer, time)| (*prayer, in_tz(*time, tz_of(settings))))
}

/// Clock time per settings: `12h` -> `05:44 PM`, otherwise `17:44`.
pub(crate) fn fmt_time(settings: &Settings, at: &DateTime<chrono_tz::Tz>) -> String {
    if settings.time_format == "12h" {
        at.format("%I:%M %p").to_string()
    } else {
        at.format("%H:%M").to_string()
    }
}

/// Month/day-name language for long date formats: the UI language when
/// hijridate supports it (en/ar/bn/tr), else the system locale when
/// supported, else English.
pub(super) fn calendar_names(settings: &Settings) -> CalendarNames {
    if let Some(names) = crate::language::load_calendar(&settings.language) {
        return names;
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(value) = std::env::var(var) {
            for part in value.split(':') {
                let code = part
                    .split(['_', '-', '.'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if let Some(names) = crate::language::load_calendar(&code) {
                    return names;
                }
            }
        }
    }
    crate::language::load_calendar("en").unwrap_or_default()
}

pub(super) fn pick_or<'a>(arr: &'a [String], idx: usize, fallback: &'a str) -> &'a str {
    arr.get(idx).map(|s| s.as_str()).unwrap_or(fallback)
}

pub(super) fn fmt_gregorian(
    settings: &Settings,
    date: chrono::NaiveDate,
    names: &CalendarNames,
) -> String {
    let wd_idx = date.weekday().num_days_from_monday() as usize;
    let weekday_full = date.format("%A").to_string();
    let weekday = pick_or(&names.weekdays, wd_idx, &weekday_full);
    let month_full_cow = date.format("%B").to_string();
    let month = pick_or(
        &names.gregorian_months,
        (date.month() - 1) as usize,
        &month_full_cow,
    );
    match settings.date_format.as_str() {
        "long" => format!("{}, {} {} {}", weekday, date.day(), month, date.year()),
        "long_abbrev" => {
            let wd_abbr = pick_or(&names.weekdays_abbr, wd_idx, weekday);
            let mon_abbr = pick_or(
                &names.gregorian_months_abbr,
                (date.month() - 1) as usize,
                month,
            );
            format!(
                "{}, {:02} {} {}",
                wd_abbr,
                date.day(),
                mon_abbr,
                date.year()
            )
        }
        "iso" => date.format("%Y-%m-%d").to_string(),
        "unpadded" => format!("{}/{}/{}", date.day(), date.month(), date.year()),
        _ => date.format("%d.%m.%Y").to_string(),
    }
}

pub(super) fn epoch_date() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(622, 7, 19).unwrap()
}

/// Tabular (civil) Islamic date for a Gregorian date, via Julian day count.
/// Epoch: 1 Muharram 1 AH = 19 July 622 (proleptic Gregorian).
pub(crate) fn tabular_hijri(date: chrono::NaiveDate) -> (i32, u8, u8) {
    let epoch = chrono::NaiveDate::from_ymd_opt(622, 7, 19)
        .unwrap()
        .num_days_from_ce();
    let days = date.num_days_from_ce() - epoch;
    let before_year = |y: i32| 354 * (y - 1) + (3 + 11 * y) / 30;
    let mut y = (30 * days) / 10631 + 1;
    while before_year(y + 1) <= days {
        y += 1;
    }
    while before_year(y) > days {
        y -= 1;
    }
    let leap = ((11 * y + 14) % 30) < 11;
    let mut rem = days - before_year(y);
    let mut m = 1u8;
    loop {
        let len = if m % 2 == 1 || (m == 12 && leap) {
            30
        } else {
            29
        };
        if rem < len {
            break;
        }
        rem -= len;
        m += 1;
    }
    (y, m, (rem + 1) as u8)
}

pub(super) fn fmt_hijri_parts(
    settings: &Settings,
    weekday: &str,
    year: i32,
    month: u8,
    day: u8,
    month_name: &str,
    month_abbr: &str,
) -> String {
    match settings.date_format.as_str() {
        "long" => format!("{}, {} {} {}", weekday, day, month_name, year),
        "long_abbrev" => format!("{}, {} {} {}", weekday, day, month_abbr, year),
        "iso" => format!("{year:04}-{month:02}-{day:02}"),
        "unpadded" => format!("{day}/{month}/{year}"),
        _ => format!("{day:02}.{month:02}.{year}"),
    }
}

/// Date per settings: calendar (Gregorian / Umm al-Qura Hijri / tabular
/// Hijri) crossed with date format (short/unpadded/long/long_abbrev/iso).
pub(crate) fn fmt_date(settings: &Settings, date: chrono::NaiveDate) -> String {
    let names = calendar_names(settings);
    let wd_idx = date.weekday().num_days_from_monday() as usize;
    let weekday_fb = date.format("%A").to_string();
    let weekday_name = pick_or(&names.weekdays, wd_idx, &weekday_fb).to_string();
    let greg = hijridate::Gregorian::new(date.year(), date.month() as u8, date.day() as u8);
    match settings.calendar.as_str() {
        "hijri" => match greg {
            Ok(g) => {
                let h = g.to_hijri();
                let (y, m, d) = h.datetuple();
                let en_months = hijridate::Language::English.hijri_month_names();
                let full = pick_or(
                    &names.hijri_months,
                    (m - 1) as usize,
                    en_months[(m - 1) as usize],
                );
                let abbr = pick_or(&names.hijri_months_abbr, (m - 1) as usize, full);
                fmt_hijri_parts(settings, &weekday_name, y, m, d, full, abbr)
            }
            Err(_) => fmt_gregorian(settings, date, &names),
        },
        "hijri_tabular" if date >= epoch_date() => {
            let (y, m, d) = tabular_hijri(date);
            let en_months = hijridate::Language::English.hijri_month_names();
            let full = pick_or(
                &names.hijri_months,
                (m - 1) as usize,
                en_months[(m - 1) as usize],
            );
            let abbr = pick_or(&names.hijri_months_abbr, (m - 1) as usize, full);
            fmt_hijri_parts(settings, &weekday_name, y, m, d, full, abbr)
        }
        _ => fmt_gregorian(settings, date, &names),
    }
}
