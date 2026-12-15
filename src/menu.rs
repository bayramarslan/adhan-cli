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

/// Selectable colors for the current prayer row (256-color codes; None = plain).
const ACTIVE_COLORS: &[(&str, Option<u8>)] = &[
    ("green", Some(82)),
    ("yellow", Some(220)),
    ("cyan", Some(45)),
    ("magenta", Some(201)),
    ("red", Some(196)),
    ("blue", Some(39)),
    ("white", Some(255)),
    ("none", None),
];

fn active_style(settings: &Settings) -> Option<console::Style> {
    ACTIVE_COLORS
        .iter()
        .find(|(name, _)| *name == settings.active_color)
        .and_then(|(_, code)| *code)
        .map(|code| console::Style::new().color256(code))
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
            "menu.calendar",
            "menu.date_format",
            "menu.active_color",
            "menu.prayer_times",
            "menu.show_settings",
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
                let sub = [
                    lang.get("menu.timezone_auto"),
                    lang.get("menu.timezone_manual"),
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
                                lang.fmt("messages.timezone_updated", &[&settings.region.timezone])
                            );
                        }
                    }
                    _ => {}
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
                let labels = ["Gregorian".to_string(), "Hijri".to_string()];
                let values = ["gregorian", "hijri"];
                let cur = values
                    .iter()
                    .position(|v| *v == settings.calendar)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.calendar"), &labels, cur) {
                    settings.calendar = values[i].to_string();
                    save_settings(settings, None);
                }
            }
            7 => {
                let items = ["short".to_string(), "long".to_string(), "iso".to_string()];
                let cur = items
                    .iter()
                    .position(|v| *v == settings.date_format)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.date_format"), &items, cur) {
                    settings.date_format = items[i].clone();
                    save_settings(settings, None);
                }
            }
            8 => {
                let items: Vec<String> = ACTIVE_COLORS.iter().map(|(n, _)| n.to_string()).collect();
                let cur = items
                    .iter()
                    .position(|v| *v == settings.active_color)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.active_color"), &items, cur) {
                    settings.active_color = items[i].clone();
                    save_settings(settings, None);
                }
            }
            9 => print!("{}", render_prayer_times(settings, &lang, true)),
            10 => {
                println!("\n{}", lang.get("messages.current_settings"));
                println!(
                    "{}",
                    lang.fmt(
                        "messages.location_label",
                        &[
                            &settings.region.district,
                            &settings.region.city,
                            &settings.region.country
                        ]
                    )
                );
                println!("{}", lang.fmt("messages.language_label", &[&lang.name()]));
                println!("{}", lang.fmt("messages.method_label", &[&settings.method]));
                println!("{}: {}", lang.get("menu.madhab"), settings.madhab);
                println!("{}: {}", lang.get("menu.time_format"), settings.time_format);
                println!("{}: {}", lang.get("menu.calendar"), settings.calendar);
                println!(
                    "{}: {}",
                    lang.get("menu.active_color"),
                    settings.active_color
                );
                println!(
                    "{}",
                    lang.fmt("messages.timezone_label", &[&settings.region.timezone])
                );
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
    println!("{}", lang.get("messages.loading_countries"));
    let countries = match fetch_json(&format!("{API}/countries/index.json")) {
        Ok(Value::Array(a)) => a,
        _ => {
            println!("{}", lang.get("messages.network_error"));
            return;
        }
    };
    let names: Vec<String> = countries.iter().map(label).collect();
    let Some(country_idx) = pick_index(&names, &lang.get("messages.select_country")) else {
        return;
    };
    let country = &countries[country_idx];
    let Some(cid) = country.get("id").cloned() else {
        return;
    };

    println!("{}", lang.get("messages.loading_cities"));
    let cities = match fetch_json(&format!("{API}/provinces/{cid}/index.json")) {
        Ok(Value::Array(a)) => a,
        _ => {
            println!("{}", lang.get("messages.network_error"));
            return;
        }
    };
    let names: Vec<String> = cities.iter().map(label).collect();
    let Some(city_idx) = pick_index(&names, &lang.get("messages.select_city")) else {
        return;
    };
    let city = &cities[city_idx];
    let Some(city_id) = city.get("id").cloned() else {
        return;
    };

    println!("{}", lang.get("messages.loading_districts"));
    let districts = match fetch_json(&format!("{API}/districts/{city_id}/index.json")) {
        Ok(Value::Array(a)) => a,
        _ => {
            println!("{}", lang.get("messages.network_error"));
            return;
        }
    };
    let names: Vec<String> = districts
        .iter()
        .map(|d| {
            d.get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect();
    let Some(district_idx) = pick_index(&names, &lang.get("messages.select_district")) else {
        return;
    };
    let district = &districts[district_idx];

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

fn fmt_gregorian(settings: &Settings, date: chrono::NaiveDate) -> String {
    match settings.date_format.as_str() {
        "long" => date.format("%d %B %Y").to_string(),
        "iso" => date.format("%Y-%m-%d").to_string(),
        _ => date.format("%d.%m.%Y").to_string(),
    }
}

/// Date per settings: calendar (Gregorian/Umm al-Qura Hijri) crossed with
/// date format — short `15.12.2026` / `06.07.1448 AH`, long
/// `15 December 2026` / `6 Rajab 1448 AH`, iso `2026-12-15` / `1448-07-06 AH`.
fn fmt_date(settings: &Settings, date: chrono::NaiveDate) -> String {
    if settings.calendar == "hijri" {
        match hijridate::Gregorian::new(date.year(), date.month() as u8, date.day() as u8) {
            Ok(g) => {
                let h = g.to_hijri();
                let (y, m, d) = h.datetuple();
                match settings.date_format.as_str() {
                    "long" => format!("{} {} {} AH", d, h.month_name(), y),
                    "iso" => format!("{y:04}-{m:02}-{d:02} AH"),
                    _ => format!("{d:02}.{m:02}.{y} AH"),
                }
            }
            Err(_) => fmt_gregorian(settings, date),
        }
    } else {
        fmt_gregorian(settings, date)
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
        let arrow = match active_style(settings) {
            Some(style) => style.apply_to("◀").to_string(),
            None => "◀".to_string(),
        };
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
        let style = active_style(settings);
        let marker = if Some(i) == current {
            match (color, &style) {
                (true, Some(s)) => format!(" {}", s.apply_to("◀")),
                _ => " ◀".to_string(),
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
                match style {
                    Some(s) => writeln!(out, "{}", s.apply_to(line)).unwrap(),
                    None => writeln!(out, "{line}").unwrap(),
                }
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
