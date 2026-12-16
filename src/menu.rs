use crate::language::{get_available_languages, load_language, LangData};
use crate::prayer::{compute, in_tz, now_in, tz_of, MADHABS, METHODS};
use crate::settings::{save_settings, Settings};
use crate::utils::{
    all_timezones, fold_tr, format_time_delta, fuzzy_score_tr, http_client, resolve_timezone_api,
};
use chrono::{DateTime, Datelike, Duration};
use console::{Key, Term};
use dialoguer::{theme::ColorfulTheme, Select};
use serde_json::Value;

fn theme() -> ColorfulTheme {
    ColorfulTheme::default()
}

/// (stored value, menu label) pairs for the Date/Calendar submenu.
const CALENDARS: &[(&str, &str)] = &[
    ("gregorian", "Gregorian"),
    ("hijri", "Hijri (Umm al-Qura)"),
    ("hijri_tabular", "Hijri (Tabular)"),
];
const DATE_FORMATS: &[(&str, &str)] = &[
    ("short", "Short"),
    ("unpadded", "Unpadded"),
    ("long", "Long"),
    ("long_abbrev", "Long Abbrev."),
    ("iso", "ISO"),
];

/// Style for the current prayer row/marker: bright green from the
/// terminal palette (ANSI 92), so it follows the user's theme.
fn active_style() -> console::Style {
    console::Style::new().green().bright()
}

fn select(prompt: &str, items: &[String], default: usize) -> Option<usize> {
    Select::with_theme(&theme())
        .with_prompt(prompt)
        .items(items)
        .default(default)
        .interact_opt()
        .ok()
        .flatten()
}
/// Turkish-aware fuzzy selector (dialoguer's matcher cannot fold U+0130 to `i`).
fn fuzzy(prompt: &str, items: &[String]) -> Option<usize> {
    fuzzy_with_default(prompt, items, 0)
}

fn fuzzy_with_default(prompt: &str, items: &[String], default: usize) -> Option<usize> {
    let term = Term::stderr();
    let folded_items: Vec<String> = items.iter().map(|s| fold_tr(s)).collect();
    let mut search = String::new();
    let mut sel = default;
    loop {
        let pattern = fold_tr(&search);
        let mut filtered: Vec<(usize, i64)> = folded_items
            .iter()
            .enumerate()
            .filter_map(|(i, f)| fuzzy_score_tr(f, &pattern).map(|s| (i, s)))
            .collect();
        filtered.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        if sel >= filtered.len() {
            sel = filtered.len().saturating_sub(1);
        }

        let _ = term.clear_screen();
        let _ = term.write_line(&format!("? {prompt} {search}_"));
        let rows = (term.size().0 as usize).saturating_sub(2).clamp(3, 15);
        // Keep the selected entry visible in the window.
        let start = if sel >= rows { sel + 1 - rows } else { 0 };
        for (vi, (idx, _)) in filtered.iter().enumerate().skip(start).take(rows) {
            let marker = if vi == sel { ">" } else { " " };
            let _ = term.write_line(&format!("{marker} {}", items[*idx]));
        }
        if filtered.is_empty() {
            let _ = term.write_line("  (no results)");
        }

        match term.read_key() {
            Ok(Key::Enter) => {
                let _ = term.clear_screen();
                return filtered.get(sel).map(|(i, _)| *i);
            }
            Ok(Key::Escape) => {
                let _ = term.clear_screen();
                return None;
            }
            Ok(Key::ArrowUp) => {
                sel = sel.saturating_sub(1);
            }
            Ok(Key::ArrowDown) => {
                if sel + 1 < filtered.len() {
                    sel += 1;
                }
            }
            Ok(Key::Backspace) => {
                search.pop();
                sel = 0;
            }
            Ok(Key::Char('\x03')) => {
                let _ = term.clear_screen();
                return None;
            }
            Ok(Key::Char(c)) => {
                search.push(c);
                sel = 0;
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

pub fn config_menu(settings: &mut Settings) {
    let mut lang = match load_language(&settings.language) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return;
        }
    };
    loop {
        let items: Vec<String> = [
            "menu.language",
            "menu.region",
            "menu.timezone",
            "menu.method",
            "menu.madhab",
            "menu.time_format",
            "menu.date_calendar",
            "menu.exit",
        ]
        .iter()
        .map(|k| lang.get(k))
        .collect();
        let Some(choice) = select(&lang.get("menu.settings"), &items, 0) else {
            break;
        };
        match choice {
            0 => {
                let avail = get_available_languages();
                let labels: Vec<String> = avail.iter().map(|(c, n)| format!("{c} - {n}")).collect();
                let cur = avail
                    .iter()
                    .position(|(c, _)| c == &settings.language)
                    .unwrap_or(0);
                if let Some(i) =
                    fuzzy_with_default(&lang.get("messages.select_language"), &labels, cur)
                {
                    settings.language = avail[i].0.clone();
                    save_settings(settings, None);
                    if let Ok(l) = load_language(&settings.language) {
                        println!("{}", l.get("messages.language_updated"));
                        lang = l;
                    }
                }
            }
            1 => select_region(settings, &lang),
            2 => {
                // Stay in the timezone submenu until Back/Esc; Esc inside
                // Manual Select returns here instead of the main menu.
                loop {
                    let sub = [
                        lang.get("menu.timezone_auto"),
                        lang.get("menu.timezone_manual"),
                        lang.get("menu.back"),
                    ];
                    match select(&lang.get("menu.timezone"), &sub, 0) {
                        Some(0) => {
                            println!("{}", lang.get("messages.resolving_timezone"));
                            match resolve_timezone_api(settings.region.lat, settings.region.lon) {
                                Some(timezone) => {
                                    settings.region.timezone = timezone;
                                    save_settings(settings, None);
                                    println!(
                                        "{}",
                                        lang.fmt(
                                            "messages.timezone_updated",
                                            &[&settings.region.timezone]
                                        )
                                    );
                                }
                                None => println!("{}", lang.get("messages.network_error")),
                            }
                        }
                        Some(1) => {
                            let zones = all_timezones();
                            if let Some(i) = fuzzy(&lang.get("messages.select_timezone"), &zones) {
                                settings.region.timezone = zones[i].clone();
                                save_settings(settings, None);
                                println!(
                                    "{}",
                                    lang.fmt(
                                        "messages.timezone_updated",
                                        &[&settings.region.timezone]
                                    )
                                );
                            }
                        }
                        _ => break,
                    }
                }
            }
            3 => {
                let items: Vec<String> = METHODS.iter().map(|(n, _)| n.to_string()).collect();
                let cur = items
                    .iter()
                    .position(|m| *m == settings.method)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("messages.select_method"), &items, cur) {
                    settings.method = items[i].clone();
                    save_settings(settings, None);
                    println!("{}", lang.get("messages.method_updated"));
                }
            }
            4 => {
                let items: Vec<String> = MADHABS.iter().map(|(n, _)| n.to_string()).collect();
                let cur = items
                    .iter()
                    .position(|m| *m == settings.madhab)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.madhab"), &items, cur) {
                    settings.madhab = items[i].clone();
                    save_settings(settings, None);
                }
            }
            5 => {
                let items = ["24h".to_string(), "12h".to_string()];
                let cur = items
                    .iter()
                    .position(|v| *v == settings.time_format)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.time_format"), &items, cur) {
                    settings.time_format = items[i].clone();
                    save_settings(settings, None);
                }
            }
            6 => {
                // Stay in this submenu until Back/Esc, so calendar and
                // format can be adjusted in sequence.
                loop {
                    let rows = [
                        lang.get("menu.calendar"),
                        lang.get("menu.date_format"),
                        lang.get("menu.back"),
                    ];
                    match select(&lang.get("menu.date_calendar"), &rows, 0) {
                        Some(0) => {
                            let labels: Vec<String> =
                                CALENDARS.iter().map(|(_, l)| l.to_string()).collect();
                            let cur = CALENDARS
                                .iter()
                                .position(|(v, _)| *v == settings.calendar)
                                .unwrap_or(0);
                            if let Some(i) = select(&lang.get("menu.calendar"), &labels, cur) {
                                settings.calendar = CALENDARS[i].0.to_string();
                                save_settings(settings, None);
                            }
                        }
                        Some(1) => {
                            let labels: Vec<String> =
                                DATE_FORMATS.iter().map(|(_, l)| l.to_string()).collect();
                            let cur = DATE_FORMATS
                                .iter()
                                .position(|(v, _)| *v == settings.date_format)
                                .unwrap_or(0);
                            if let Some(i) = select(&lang.get("menu.date_format"), &labels, cur) {
                                settings.date_format = DATE_FORMATS[i].0.to_string();
                                save_settings(settings, None);
                            }
                        }
                        _ => break,
                    }
                }
            }
            _ => break,
        }
    }
}

const API: &str = "https://lokasyon.vercel.app";

fn fetch_json(url: &str) -> Result<Value, String> {
    http_client()
        .get(url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())
}

fn label(o: &Value) -> String {
    match (
        o.get("name").and_then(|v| v.as_str()),
        o.get("iso2").and_then(|v| v.as_str()),
    ) {
        (Some(n), Some(i)) => format!("{n} ({i})"),
        (Some(n), _) => n.to_string(),
        _ => String::new(),
    }
}

fn pick_index(labels: &[String], prompt: &str) -> Option<usize> {
    fuzzy(prompt, labels)
}

fn select_region(settings: &mut Settings, lang: &LangData) {
    // Staged picker (country -> city -> district). Esc goes one stage
    // back: district -> city, city -> country, country -> main menu.
    // Fetched lists are cached so going back does not refetch them.
    let mut countries: Option<Vec<Value>> = None;
    let mut cities: Option<Vec<Value>> = None;
    let mut districts: Option<Vec<Value>> = None;
    let mut country_idx: Option<usize> = None;
    let mut city_idx: Option<usize> = None;

    loop {
        if country_idx.is_none() {
            if countries.is_none() {
                println!("{}", lang.get("messages.loading_countries"));
                match fetch_json(&format!("{API}/countries/index.json")) {
                    Ok(Value::Array(a)) => countries = Some(a),
                    _ => {
                        println!("{}", lang.get("messages.network_error"));
                        return;
                    }
                }
            }
            let list = countries.as_ref().unwrap();
            let names: Vec<String> = list.iter().map(label).collect();
            match pick_index(&names, &lang.get("messages.select_country")) {
                Some(i) => {
                    country_idx = Some(i);
                    cities = None;
                    city_idx = None;
                    districts = None;
                }
                None => return,
            }
            continue;
        }

        if city_idx.is_none() {
            if cities.is_none() {
                println!("{}", lang.get("messages.loading_cities"));
                let cid = countries.as_ref().unwrap()[country_idx.unwrap()]
                    .get("id")
                    .cloned();
                let Some(cid) = cid else {
                    country_idx = None;
                    continue;
                };
                match fetch_json(&format!("{API}/provinces/{cid}/index.json")) {
                    Ok(Value::Array(a)) => cities = Some(a),
                    _ => {
                        println!("{}", lang.get("messages.network_error"));
                        country_idx = None;
                        continue;
                    }
                }
            }
            let list = cities.as_ref().unwrap();
            let names: Vec<String> = list.iter().map(label).collect();
            match pick_index(&names, &lang.get("messages.select_city")) {
                Some(i) => {
                    city_idx = Some(i);
                    districts = None;
                }
                None => country_idx = None,
            }
            continue;
        }

        if districts.is_none() {
            println!("{}", lang.get("messages.loading_districts"));
            let city_id = cities.as_ref().unwrap()[city_idx.unwrap()]
                .get("id")
                .cloned();
            let Some(city_id) = city_id else {
                city_idx = None;
                continue;
            };
            match fetch_json(&format!("{API}/districts/{city_id}/index.json")) {
                Ok(Value::Array(a)) => districts = Some(a),
                _ => {
                    println!("{}", lang.get("messages.network_error"));
                    city_idx = None;
                    continue;
                }
            }
        }
        let list = districts.as_ref().unwrap();
        let names: Vec<String> = list
            .iter()
            .map(|d| {
                d.get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        let Some(district_idx) = pick_index(&names, &lang.get("messages.select_district")) else {
            city_idx = None;
            continue;
        };
        let district = &list[district_idx];
        let country = &countries.as_ref().unwrap()[country_idx.unwrap()];
        let city = &cities.as_ref().unwrap()[city_idx.unwrap()];

        let lat: f64 = district
            .get("latitude")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse().ok())
            .or_else(|| district.get("latitude").and_then(|v| v.as_f64()))
            .unwrap_or_default();
        let lon: f64 = district
            .get("longitude")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse().ok())
            .or_else(|| district.get("longitude").and_then(|v| v.as_f64()))
            .unwrap_or_default();
        let district_name = district
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // Timezone is intentionally not synced here; use Timezone > Auto Sync (or Manual Select).
        let timezone = settings.region.timezone.clone();
        settings.region = crate::settings::Region {
            country: label(country),
            city: label(city),
            district: district_name.clone(),
            lat,
            lon,
            timezone,
        };
        save_settings(settings, None);
        println!(
            "{}",
            lang.fmt(
                "messages.location_updated",
                &[&district_name, &label(city), &label(country)]
            )
        );
        // zone.tab hint: confidently resolve a clearly different zone,
        // otherwise leave the timezone alone and tell the user.
        match crate::utils::nearest_timezone(lat, lon) {
            Some(z) if z.name == settings.region.timezone => {}
            Some(z) if z.is_confident() => {
                settings.region.timezone = z.name;
                save_settings(settings, None);
                println!(
                    "{}",
                    lang.fmt("messages.timezone_updated", &[&settings.region.timezone])
                );
            }
            _ => println!("{}", lang.get("messages.timezone_maybe_changed")),
        }
        return;
    }
}

fn tomorrow_fajr(
    settings: &Settings,
    now: DateTime<chrono_tz::Tz>,
) -> Option<DateTime<chrono_tz::Tz>> {
    let day = compute(settings, now.date_naive() + Duration::days(1)).ok()?;
    Some(in_tz(day.0[0].1, tz_of(settings)))
}

/// Clock time per settings: `12h` -> `05:44 PM`, otherwise `17:44`.
fn fmt_time(settings: &Settings, at: &DateTime<chrono_tz::Tz>) -> String {
    if settings.time_format == "12h" {
        at.format("%I:%M %p").to_string()
    } else {
        at.format("%H:%M").to_string()
    }
}

/// Month/day-name language for long date formats: the UI language when
/// hijridate supports it (en/ar/bn/tr), else the system locale when
/// supported, else English.
fn date_language(settings: &Settings) -> hijridate::Language {
    use hijridate::Language;
    if let Some(lang) = Language::from_tag(&settings.language) {
        return lang;
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(value) = std::env::var(var) {
            for part in value.split(':') {
                if let Some(lang) = Language::from_tag(part) {
                    return lang;
                }
            }
        }
    }
    Language::English
}

fn fmt_gregorian(
    settings: &Settings,
    date: chrono::NaiveDate,
    lang: hijridate::Language,
) -> String {
    let g = hijridate::Gregorian::new(date.year(), date.month() as u8, date.day() as u8);
    match settings.date_format.as_str() {
        "long" | "long_abbrev" => match g {
            Ok(g) => {
                let weekday = g.day_name_in(lang);
                let month = g.month_name_in(lang);
                if settings.date_format == "long_abbrev" && lang == hijridate::Language::English {
                    format!(
                        "{:.3}, {:02} {:.3} {}",
                        weekday,
                        date.day(),
                        month,
                        date.year()
                    )
                } else {
                    format!("{}, {} {} {}", weekday, date.day(), month, date.year())
                }
            }
            Err(_) => date.format("%d %B %Y").to_string(),
        },
        "iso" => date.format("%Y-%m-%d").to_string(),
        "unpadded" => format!("{}/{}/{}", date.day(), date.month(), date.year()),
        _ => date.format("%d.%m.%Y").to_string(),
    }
}

/// Tabular (civil) Islamic date for a Gregorian date, via Julian day count.
/// Epoch: 1 Muharram 1 AH = 19 July 622 (proleptic Gregorian).
fn tabular_hijri(date: chrono::NaiveDate) -> (i32, u8, u8) {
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
        let len = if m == 12 && leap {
            30
        } else if m % 2 == 1 {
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

fn fmt_hijri_parts(
    settings: &Settings,
    lang: hijridate::Language,
    weekday: &str,
    year: i32,
    month: u8,
    day: u8,
    month_name: &str,
) -> String {
    const EN_MONTH_ABBR: [&str; 12] = [
        "Muh", "Saf", "Rab I", "Rab II", "Jum I", "Jum II", "Raj", "Sha", "Ram", "Shaw", "Dhu Q",
        "Dhu H",
    ];
    match settings.date_format.as_str() {
        "long" => format!("{}, {} {} {}", weekday, day, month_name, year),
        "long_abbrev" if lang == hijridate::Language::English => {
            format!(
                "{:.3}, {} {} {}",
                weekday,
                day,
                EN_MONTH_ABBR[(month - 1) as usize],
                year
            )
        }
        "long_abbrev" => format!("{}, {} {} {}", weekday, day, month_name, year),
        "iso" => format!("{year:04}-{month:02}-{day:02}"),
        "unpadded" => format!("{day}/{month}/{year}"),
        _ => format!("{day:02}.{month:02}.{year}"),
    }
}

/// Date per settings: calendar (Gregorian / Umm al-Qura Hijri / tabular
/// Hijri) crossed with date format (short/unpadded/long/long_abbrev/iso).
fn fmt_date(settings: &Settings, date: chrono::NaiveDate) -> String {
    let lang = date_language(settings);
    let greg = hijridate::Gregorian::new(date.year(), date.month() as u8, date.day() as u8);
    let weekday_name = greg
        .as_ref()
        .map(|g| g.day_name_in(lang))
        .unwrap_or_default();
    match settings.calendar.as_str() {
        "hijri" => match greg {
            Ok(g) => {
                let h = g.to_hijri();
                let (y, m, d) = h.datetuple();
                fmt_hijri_parts(
                    settings,
                    lang,
                    &weekday_name,
                    y,
                    m,
                    d,
                    h.month_name_in(lang),
                )
            }
            Err(_) => fmt_gregorian(settings, date, lang),
        },
        "hijri_tabular" => {
            let (y, m, d) = tabular_hijri(date);
            let month_name = lang.hijri_month_names()[(m - 1) as usize];
            fmt_hijri_parts(settings, lang, &weekday_name, y, m, d, month_name)
        }
        _ => fmt_gregorian(settings, date, lang),
    }
}

/// Emoji representing each prayer (used in the next-prayer view).
fn prayer_emoji(prayer: salah::prelude::Prayer) -> &'static str {
    use salah::prelude::Prayer::*;
    match prayer {
        Fajr | FajrTomorrow => "🌙",
        Sunrise => "🌅",
        Dhuhr => "☀️",
        Asr => "⛅️",
        Maghrib => "🌇",
        Isha => "🌃",
        Qiyam => "🌌",
    }
}

pub fn show_next_prayer(settings: &Settings, lang: &LangData) {
    let tz = tz_of(settings);
    let now = now_in(settings);
    let day = match compute(settings, now.date_naive()) {
        Ok(d) => d,
        Err(e) => {
            println!("Error calculating prayer time: {e}");
            return;
        }
    };
    type Row = (salah::prelude::Prayer, String, DateTime<chrono_tz::Tz>);
    let mut current: Option<Row> = None;
    let mut next: Option<Row> = None;
    for (prayer, t) in &day.0 {
        let local = in_tz(*t, tz);
        let row = (
            *prayer,
            lang.get(&format!("prayers.{}", prayer_key(*prayer))),
            local,
        );
        if local > now {
            next = Some(row);
            break;
        }
        current = Some(row);
    }
    if next.is_none() {
        if let Some(fajr) = tomorrow_fajr(settings, now) {
            next = Some((salah::prelude::Prayer::Fajr, lang.get("prayers.fajr"), fajr));
        }
    }
    let Some((next_prayer, next_name, next_at)) = next else {
        return;
    };
    // Both lines share the same emoji column and name width so the ':'
    // separators line up.
    let width = [
        current.as_ref().map(|(_, n, _)| n.as_str()),
        Some(next_name.as_str()),
    ]
    .into_iter()
    .flatten()
    .map(unicode_width::UnicodeWidthStr::width)
    .max()
    .unwrap_or(0);
    let pad = |name: &str| " ".repeat(width - unicode_width::UnicodeWidthStr::width(name));
    let clock_label = lang.get("messages.time_label");
    println!(
        "⏳️ {}{} : {}",
        clock_label,
        " ".repeat(
            width.saturating_sub(unicode_width::UnicodeWidthStr::width(clock_label.as_str()))
        ),
        fmt_time(settings, &now)
    );
    if let Some((cp, name, at)) = &current {
        let arrow = active_style().apply_to("◀").to_string();
        println!(
            "{} {}{} : {} {}",
            prayer_emoji(*cp),
            name,
            pad(name),
            fmt_time(settings, at),
            arrow
        );
    }
    let d = Duration::seconds((next_at - now).num_seconds());
    println!(
        "{} {}{} : {} ⏰️ {}",
        prayer_emoji(next_prayer),
        next_name,
        pad(&next_name),
        fmt_time(settings, &next_at),
        format_time_delta(d.to_std().unwrap_or_default(), lang)
    );
}

pub fn prayer_key(p: salah::prelude::Prayer) -> &'static str {
    use salah::prelude::Prayer::*;
    match p {
        Fajr | FajrTomorrow => "fajr",
        Sunrise => "sunrise",
        Dhuhr => "dhuhr",
        Asr => "asr",
        Maghrib => "maghrib",
        Isha => "isha",
        Qiyam => "qiyam",
    }
}

pub fn render_prayer_times(settings: &Settings, lang: &LangData, color: bool) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let tz = tz_of(settings);
    let now = now_in(settings);
    let day = match compute(settings, now.date_naive()) {
        Ok(d) => d,
        Err(e) => {
            return format!("Error calculating prayer times: {e}\n");
        }
    };
    let header = lang.get("messages.prayer_times_header");
    // Prayer names vary in length by language (e.g. Indonesian
    // "Matahari terbit"); pad to the widest name's display width so the
    // ':' separator stays aligned. Display width (not char count) keeps
    // wide CJK names aligned too.
    let rows: Vec<(String, DateTime<chrono_tz::Tz>)> = day
        .0
        .iter()
        .map(|(prayer, t)| {
            (
                lang.get(&format!("prayers.{}", prayer_key(*prayer))),
                in_tz(*t, tz),
            )
        })
        .collect();
    let width = rows
        .iter()
        .map(|(name, _)| unicode_width::UnicodeWidthStr::width(name.as_str()))
        .max()
        .unwrap_or(0);
    writeln!(out, "📍 {}", settings.region.district).unwrap();
    writeln!(
        out,
        "📅 {} {}",
        fmt_date(settings, now.date_naive()),
        fmt_time(settings, &now)
    )
    .unwrap();
    writeln!(out, "{header}").unwrap();
    // Rule spans the longest rendered row: one leading space + widest
    // name + " : " + time + the current-period marker suffix (" ◀").
    writeln!(out, "{}", "-".repeat(width + 11)).unwrap();
    // The period currently in progress (last prayer at or before now),
    // marked by a left-pointing arrow after its time.
    let current = rows.iter().rposition(|(_, local)| *local <= now);
    let mut marked = false;
    for (i, (name, local)) in rows.iter().enumerate() {
        let pad = " ".repeat(width - unicode_width::UnicodeWidthStr::width(name.as_str()));
        let style = active_style();
        let marker = if Some(i) == current {
            if color {
                format!(" {}", style.apply_to("◀"))
            } else {
                " ◀".to_string()
            }
        } else {
            String::new()
        };
        if *local > now && !marked {
            let d = Duration::seconds((*local - now).num_seconds());
            writeln!(
                out,
                " {name}{pad} : {} ⏰️ {}",
                fmt_time(settings, local),
                format_time_delta(d.to_std().unwrap_or_default(), lang)
            )
            .unwrap();
            marked = true;
        } else {
            let line = format!(" {name}{pad} : {}{marker}", fmt_time(settings, local));
            if color && Some(i) == current {
                writeln!(out, "{}", style.apply_to(line)).unwrap();
            } else {
                writeln!(out, "{line}").unwrap();
            }
        }
    }
    if !marked {
        if let Some(fajr) = tomorrow_fajr(settings, now) {
            writeln!(out).unwrap();
            let d = Duration::seconds((fajr - now).num_seconds());
            let fajr_name = lang.get("prayers.fajr");
            let fajr_pad =
                " ".repeat(width - unicode_width::UnicodeWidthStr::width(fajr_name.as_str()));
            writeln!(
                out,
                " {fajr_name}{fajr_pad} : {} ⏰️ {}",
                fmt_time(settings, &fajr),
                format_time_delta(d.to_std().unwrap_or_default(), lang)
            )
            .unwrap();
        }
    }
    out
}

/// Multi-day table: `# | Fajr | Sunrise | Dhuhr | Asr | Maghrib | Isha | Date`
/// (prayer and date headers localized), one row per day starting today.
pub fn build_table(settings: &Settings, lang: &LangData, days: u32) -> Result<String, String> {
    use std::fmt::Write as _;
    let tz = tz_of(settings);
    let today = now_in(settings).date_naive();
    let mut header: Vec<String> = vec!["#".to_string()];
    for p in ["fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha"] {
        header.push(lang.get(&format!("prayers.{p}")));
    }
    header.push(lang.get("messages.date_label"));

    let mut rows: Vec<Vec<String>> = Vec::new();
    for offset in 0..days {
        let date = today + Duration::days(offset as i64);
        let day = compute(settings, date)?;
        let mut row = vec![format!("{}", offset + 1)];
        for (_, t) in &day.0 {
            row.push(fmt_time(settings, &in_tz(*t, tz)));
        }
        row.push(fmt_date(settings, date));
        rows.push(row);
    }

    let cols = header.len();
    let widths: Vec<usize> = (0..cols)
        .map(|c| {
            std::iter::once(header[c].as_str())
                .chain(rows.iter().map(|r| r[c].as_str()))
                .map(unicode_width::UnicodeWidthStr::width)
                .max()
                .unwrap_or(0)
        })
        .collect();
    let render = |cells: &[String]| -> String {
        cells
            .iter()
            .enumerate()
            .map(|(c, cell)| {
                format!(
                    "{}{}",
                    cell,
                    " ".repeat(widths[c] - unicode_width::UnicodeWidthStr::width(cell.as_str()))
                )
            })
            .collect::<Vec<_>>()
            .join(" | ")
    };
    let mut out = String::new();
    writeln!(out, "{}", render(&header)).unwrap();
    writeln!(
        out,
        "{}",
        widths
            .iter()
            .map(|w| "-".repeat(*w))
            .collect::<Vec<_>>()
            .join("-+-")
    )
    .unwrap();
    for row in &rows {
        writeln!(out, "{}", render(row)).unwrap();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabular_conversion_known_dates() {
        assert_eq!(
            tabular_hijri(chrono::NaiveDate::from_ymd_opt(622, 7, 19).unwrap()),
            (1, 1, 1)
        );
        assert_eq!(
            tabular_hijri(chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()),
            (1448, 7, 5)
        );
    }

    #[test]
    fn date_format_variants() {
        let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let mut s = Settings::default();
        s.language = "en".into();
        s.calendar = "gregorian".into();
        s.date_format = "long".into();
        assert_eq!(fmt_date(&s, date), "Monday, 14 December 2026");
        s.date_format = "long_abbrev".into();
        assert_eq!(fmt_date(&s, date), "Mon, 14 Dec 2026");
        s.calendar = "hijri".into();
        s.date_format = "unpadded".into();
        assert_eq!(fmt_date(&s, date), "5/7/1448");
        s.language = "tr".into();
        s.date_format = "long".into();
        assert!(fmt_date(&s, date).contains("Recep"));
    }
}
