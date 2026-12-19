use crate::language::{CalendarNames, LangData, get_available_languages};
use crate::prayer::{
    ALL_PRAYER_KEYS, HIGH_LATITUDE_RULES, MADHABS, METHODS, ROUNDING_NAMES, compute, compute_all,
    current_tracked, in_tz, now_in, tracked_keys, tz_of,
};
use crate::settings::{Settings, save_settings};
use crate::utils::{
    GeoLocation, all_timezones, detect_ip_location, fold_tr, format_time_delta, fuzzy_score_tr,
    http_client, resolve_timezone_api, reverse_geocode,
};
use chrono::{DateTime, Datelike, Duration, Utc};
use console::{Key, Term};
use dialoguer::{Select, theme::ColorfulTheme};
use serde_json::Value;

#[allow(clippy::field_reassign_with_default)]
fn theme() -> ColorfulTheme {
    let mut theme = ColorfulTheme::default();
    // Our prompts are headings/information, not questions: drop
    // dialoguer's default "?" prompt prefix. A single space keeps
    // the heading aligned with the item text column ("❯ item" /
    // "  item"), since dialoguer adds its own separator space.
    theme.prompt_prefix = console::Style::new().apply_to(" ".to_string());
    theme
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

/// Style for the current prayer row/marker from the `active_color`
/// setting (bright terminal-palette color; `none` disables it).
/// Configurable only via the settings file, not the menu.
fn active_style(settings: &Settings) -> Option<console::Style> {
    let style = console::Style::new();
    Some(match settings.active_color.as_str() {
        "yellow" => style.yellow().bright(),
        "cyan" => style.cyan().bright(),
        "magenta" => style.magenta().bright(),
        "red" => style.red().bright(),
        "blue" => style.blue().bright(),
        "white" => style.white().bright(),
        "none" => return None,
        _ => style.green().bright(),
    })
}

/// Lowercase the first letter when a sentence-initial phrase follows
/// another word (e.g. "Güneş Değer girin" -> "Güneş değer girin").
/// German keeps the capital: nouns stay capitalized mid-sentence.
/// Scripts without letter case are unaffected.
fn mid_sentence(text: &str, lang_code: &str) -> String {
    if lang_code == "de" {
        return text.to_string();
    }
    let mut chars = text.chars();
    match chars.next() {
        None => text.to_string(),
        Some(first) => {
            let lower = match first {
                // Turkish dotted/dotless I fold correctly.
                'İ' if matches!(lang_code, "tr" | "az") => "i".to_string(),
                'I' if matches!(lang_code, "tr" | "az") => "ı".to_string(),
                _ => first.to_lowercase().collect(),
            };
            lower + chars.as_str()
        }
    }
}

/// Current location as shown at the top of the Location submenu.
fn current_location_label(settings: &Settings) -> String {
    let parts: Vec<&str> = [
        settings.region.district.as_str(),
        settings.region.city.as_str(),
        settings.region.country.as_str(),
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty())
    .collect();
    if parts.is_empty() {
        format!("{:.2}, {:.2}", settings.region.lat, settings.region.lon)
    } else {
        parts.join(", ")
    }
}

pub fn select(prompt: &str, items: &[String], default: usize) -> Option<usize> {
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
        let _ = term.write_line(&format!("  {prompt} {search}_"));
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
                // Wrap around: first entry -> last entry.
                sel = if sel == 0 {
                    filtered.len().saturating_sub(1)
                } else {
                    sel - 1
                };
            }
            Ok(Key::ArrowDown) => {
                // Wrap around: last entry -> first entry.
                sel = if sel + 1 < filtered.len() { sel + 1 } else { 0 };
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

#[derive(Clone, Copy, PartialEq)]
enum NumericKind {
    Int,
    Float,
}

impl NumericKind {
    fn allows(&self, c: char, at_start: bool) -> bool {
        match self {
            NumericKind::Int => c.is_ascii_digit() || (c == '-' && at_start),
            NumericKind::Float => {
                c.is_ascii_digit()
                    || c == '.'
                    || c == ','
                    || c == 'e'
                    || c == 'E'
                    || (c == '-' && at_start)
            }
        }
    }
}

/// Numeric line input with Esc = cancel (returns `None`). Dialoguer's
/// Input does not treat Esc as cancel, so numeric prompts outside
/// this helper could not be abandoned back to the previous menu.
/// Only numeric characters are accepted. A zero initial value starts
/// empty (0 means "no offset", and typing over a prefilled 0 would
/// produce odd inputs like `05` or `0-5`).
fn ask_line(prompt: &str, initial: &str, kind: NumericKind) -> Option<String> {
    let term = Term::stderr();
    let is_zero = !initial.is_empty()
        && initial
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
        && initial.chars().any(|c| c.is_ascii_digit())
        && initial
            .trim_start_matches('-')
            .chars()
            .all(|c| c == '0' || c == '.');
    let mut text = if is_zero {
        String::new()
    } else {
        initial.to_string()
    };
    let mut cursor = text.chars().count();
    loop {
        let _ = term.clear_screen();
        // No newline: the cursor must stay right after the input on
        // the prompt line, not on the line below it.
        let _ = term.write_str(&format!("{prompt}: {text}"));
        let after = text.chars().count() - cursor;
        if after > 0 {
            let _ = term.move_cursor_left(after);
        }
        match term.read_key() {
            Ok(Key::Enter) => return Some(text),
            Ok(Key::Escape) | Ok(Key::Char('\x03')) => return None,
            Ok(Key::Backspace) => {
                if cursor > 0 {
                    let idx = text
                        .char_indices()
                        .nth(cursor - 1)
                        .map(|(i, _)| i)
                        .unwrap_or(text.len());
                    text.remove(idx);
                    cursor -= 1;
                }
            }
            Ok(Key::ArrowLeft) => cursor = cursor.saturating_sub(1),
            Ok(Key::ArrowRight) => {
                cursor = (cursor + 1).min(text.chars().count());
            }
            Ok(Key::Char(c)) if !c.is_control() && kind.allows(c, cursor == 0) => {
                let idx = text
                    .char_indices()
                    .nth(cursor)
                    .map(|(i, _)| i)
                    .unwrap_or(text.len());
                text.insert(idx, c);
                cursor += 1;
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

pub fn config_menu(settings: &mut Settings) {
    let mut lang =
        match crate::language::load_language_with_style(&settings.language, &settings.icon_style) {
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
            "menu.high_latitude_rule",
            "menu.rounding",
            "menu.adjustments",
            "menu.custom_angles",
            "menu.time_format",
            "menu.date_calendar",
            "menu.prayers",
            "menu.exit",
        ]
        .iter()
        .map(|k| crate::utils::apply_icon_style(&lang.get(k), &settings.icon_style))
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
                    if let Ok(l) = crate::language::load_language_with_style(
                        &settings.language,
                        &settings.icon_style,
                    ) {
                        println!("{}", l.get("messages.language_updated"));
                        lang = l;
                    }
                }
            }
            1 => loop {
                let rows = [
                    lang.get("menu.location_manual"),
                    lang.get("menu.location_ip"),
                    lang.get("menu.location_coords"),
                    lang.get("menu.back"),
                ]
                .iter()
                .map(|r| crate::utils::apply_icon_style(r, &settings.icon_style))
                .collect::<Vec<_>>();
                match select(
                    &format!(
                        "{} · {}",
                        lang.get("menu.region"),
                        current_location_label(settings)
                    ),
                    &rows,
                    0,
                ) {
                    Some(0) => {
                        if select_region(settings, &lang) {
                            break;
                        }
                    }
                    Some(1) => {
                        if select_location_ip(settings, &lang) {
                            break;
                        }
                    }
                    Some(2) => {
                        if select_location_manually(settings, &lang) {
                            break;
                        }
                    }
                    _ => break,
                }
            },
            2 => {
                // Stay in the timezone submenu until Back/Esc; Esc inside
                // Manual Select returns here instead of the main menu.
                loop {
                    let sub = [
                        lang.get("menu.timezone_auto"),
                        lang.get("menu.timezone_manual"),
                        lang.get("menu.back"),
                    ]
                    .iter()
                    .map(|r| crate::utils::apply_icon_style(r, &settings.icon_style))
                    .collect::<Vec<_>>();
                    match select(
                        &format!(
                            "{} · {}",
                            lang.get("menu.timezone"),
                            settings.region.timezone
                        ),
                        &sub,
                        0,
                    ) {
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
                // Display names come from the language file; the stored
                // values stay the METHODS keys (settings compatibility).
                let items: Vec<String> = METHODS
                    .iter()
                    .map(|(n, _)| {
                        let label = lang.get(&format!("methods.{}", n.to_lowercase()));
                        // OTHER has no preset: show the custom values it
                        // currently uses (Fajr/Isha/Maghrib angles, interval).
                        if *n == "OTHER" {
                            format!(
                                "{label} ({:.1}°/{:.1}°/{:.1}°, {} dk)",
                                settings.fajr_angle,
                                settings.isha_angle,
                                settings.maghrib_angle,
                                settings.isha_interval
                            )
                        } else {
                            label
                        }
                    })
                    .collect();
                let cur = METHODS
                    .iter()
                    .position(|(n, _)| *n == settings.method)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("messages.select_method"), &items, cur) {
                    settings.method = METHODS[i].0.to_string();
                    save_settings(settings, None);
                    println!("{}", lang.get("messages.method_updated"));
                }
            }
            4 => {
                let items: Vec<String> = MADHABS
                    .iter()
                    .map(|(n, _)| lang.get(&format!("madhabs.{}", n.to_lowercase())))
                    .collect();
                let cur = MADHABS
                    .iter()
                    .position(|(n, _)| *n == settings.madhab)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.madhab"), &items, cur) {
                    settings.madhab = MADHABS[i].0.to_string();
                    save_settings(settings, None);
                }
            }
            5 => {
                let labels = [
                    lang.get("menu.hl_middle"),
                    lang.get("menu.hl_seventh"),
                    lang.get("menu.hl_twilight"),
                ];
                let cur = HIGH_LATITUDE_RULES
                    .iter()
                    .position(|(v, _)| *v == settings.high_latitude_rule)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.high_latitude_rule"), &labels, cur) {
                    settings.high_latitude_rule = HIGH_LATITUDE_RULES[i].0.to_string();
                    save_settings(settings, None);
                }
            }
            6 => {
                let labels = [
                    lang.get("menu.round_preset"),
                    lang.get("menu.round_nearest"),
                    lang.get("menu.round_up"),
                ];
                let cur = ROUNDING_NAMES
                    .iter()
                    .position(|v| **v == settings.rounding)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.rounding"), &labels, cur) {
                    settings.rounding = ROUNDING_NAMES[i].to_string();
                    save_settings(settings, None);
                }
            }
            7 => {
                // Per-prayer minute adjustments, edited one by one.
                loop {
                    let keys = ["fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha"];
                    let mut rows: Vec<String> = keys
                        .iter()
                        .map(|k| {
                            format!(
                                "{} ({:+})",
                                lang.get(&format!("prayers.{k}")),
                                adj_value(settings, k)
                            )
                        })
                        .collect();
                    rows.push(lang.get("menu.back"));
                    match select(&lang.get("menu.adjustments"), &rows, 0) {
                        Some(i) if i < keys.len() => {
                            let key = keys[i];
                            let prompt = format!(
                                "{} {}",
                                lang.get(&format!("prayers.{key}")),
                                mid_sentence(&lang.get("messages.enter_value"), &settings.language)
                            );
                            if let Some(raw) = ask_line(
                                &prompt,
                                &adj_value(settings, key).to_string(),
                                NumericKind::Int,
                            ) {
                                // Empty input (zero values start empty) resets to 0.
                                let parsed = if raw.trim().is_empty() {
                                    Ok(0)
                                } else {
                                    raw.trim().parse::<i64>()
                                };
                                match parsed {
                                    Ok(v) if (-120..=120).contains(&v) => {
                                        set_adj(settings, key, v);
                                        save_settings(settings, None);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        _ => break,
                    }
                }
            }
            8 => {
                // Custom angles/interval for the Other method.
                loop {
                    let rows = [
                        format!("{}: {:.1}°", lang.get("prayers.fajr"), settings.fajr_angle),
                        format!("{}: {:.1}°", lang.get("prayers.isha"), settings.isha_angle),
                        format!(
                            "{}: {:.1}°",
                            lang.get("prayers.maghrib"),
                            settings.maghrib_angle
                        ),
                        format!(
                            "{}: {} dk",
                            lang.get("prayers.isha"),
                            settings.isha_interval
                        ),
                        lang.get("menu.back"),
                    ];
                    match select(&lang.get("menu.custom_angles"), &rows, 0) {
                        Some(0) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_value"),
                                &settings.fajr_angle.to_string(),
                                NumericKind::Float,
                            ) {
                                match raw.trim().replace(',', ".").parse::<f64>() {
                                    Ok(v) if (0.0..=25.0).contains(&v) => {
                                        settings.fajr_angle = v;
                                        save_settings(settings, None);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        Some(1) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_value"),
                                &settings.isha_angle.to_string(),
                                NumericKind::Float,
                            ) {
                                match raw.trim().replace(',', ".").parse::<f64>() {
                                    Ok(v) if (0.0..=25.0).contains(&v) => {
                                        settings.isha_angle = v;
                                        save_settings(settings, None);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        Some(2) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_value"),
                                &settings.maghrib_angle.to_string(),
                                NumericKind::Float,
                            ) {
                                match raw.trim().replace(',', ".").parse::<f64>() {
                                    Ok(v) if (0.0..=10.0).contains(&v) => {
                                        settings.maghrib_angle = v;
                                        save_settings(settings, None);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        Some(3) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_isha_interval"),
                                &settings.isha_interval.to_string(),
                                NumericKind::Int,
                            ) {
                                match raw.trim().parse::<i64>() {
                                    Ok(v) if (0..=180).contains(&v) => {
                                        settings.isha_interval = v;
                                        save_settings(settings, None);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        _ => break,
                    }
                }
            }
            9 => {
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
            10 => {
                // Stay in this submenu until Back/Esc, so calendar and
                // format can be adjusted in sequence.
                loop {
                    let rows = [
                        lang.get("menu.calendar"),
                        lang.get("menu.date_format"),
                        lang.get("menu.back"),
                    ]
                    .iter()
                    .map(|r| crate::utils::apply_icon_style(r, &settings.icon_style))
                    .collect::<Vec<_>>();
                    match select(&lang.get("menu.date_calendar"), &rows, 0) {
                        Some(0) => {
                            // Label each calendar with today's date rendered in it.
                            let today = now_in(settings).date_naive();
                            let labels: Vec<String> = CALENDARS
                                .iter()
                                .map(|(v, l)| {
                                    let mut trial = settings.clone();
                                    trial.calendar = (*v).to_string();
                                    format!("{} — {}", l, fmt_date(&trial, today))
                                })
                                .collect();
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
                            // Label each format with today's date rendered in it.
                            let today = now_in(settings).date_naive();
                            let labels: Vec<String> = DATE_FORMATS
                                .iter()
                                .map(|(v, _)| {
                                    let mut trial = settings.clone();
                                    trial.date_format = (*v).to_string();
                                    let key = match *v {
                                        "unpadded" => "menu.fmt_unpadded",
                                        "long" => "menu.fmt_long",
                                        "long_abbrev" => "menu.fmt_long_abbrev",
                                        "iso" => "menu.fmt_iso",
                                        _ => "menu.fmt_short",
                                    };
                                    format!("{} — {}", lang.get(key), fmt_date(&trial, today))
                                })
                                .collect();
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
            11 => {
                let labels: Vec<String> = ALL_PRAYER_KEYS
                    .iter()
                    .map(|k| lang.get(&format!("prayers.{k}")))
                    .collect();
                let tracked = tracked_keys(settings);
                let defaults: Vec<bool> = ALL_PRAYER_KEYS
                    .iter()
                    .map(|k| tracked.contains(k))
                    .collect();
                if let Ok(Some(selected)) = dialoguer::MultiSelect::with_theme(&theme())
                    .with_prompt(lang.get("menu.prayers"))
                    .items(&labels)
                    .defaults(&defaults)
                    .interact_opt()
                    && !selected.is_empty()
                {
                    settings.prayers = ALL_PRAYER_KEYS
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| selected.contains(i))
                        .map(|(_, k)| *k)
                        .collect::<Vec<_>>()
                        .join(",");
                    save_settings(settings, None);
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

/// Localized place name from the API record: its `translations`
/// object (the endpoint's `?lang=` parameter does not localize
/// `name`), mapping UI language codes whose keys differ (`zh` ->
/// `zh-CN`, `pt` -> `pt`/`pt-BR`), falling back to `name`.
fn localized_name<'a>(o: &'a Value, lang: &str) -> &'a str {
    let keys: &[&str] = match lang {
        "zh" => &["zh-CN", "zh"],
        "pt" => &["pt", "pt-BR"],
        _ => &[lang],
    };
    if let Some(translations) = o.get("translations") {
        for key in keys {
            if let Some(s) = translations.get(key).and_then(|v| v.as_str())
                && !s.is_empty()
            {
                return s;
            }
        }
    }
    o.get("name").and_then(|v| v.as_str()).unwrap_or("")
}

fn label(o: &Value, lang: &str) -> String {
    let n = localized_name(o, lang);
    match o.get("iso2").and_then(|v| v.as_str()) {
        Some(i) if !n.is_empty() => format!("{n} ({i})"),
        _ => n.to_string(),
    }
}

fn pick_index(labels: &[String], prompt: &str) -> Option<usize> {
    fuzzy(prompt, labels)
}

/// Apply a resolved location and settle its timezone:
/// - an authoritative API timezone (e.g. forced for CN) always wins;
/// - otherwise a confident zone.tab result overrides a conflicting
///   API timezone (the API field is wrong for some districts, e.g.
///   Yakutsk reported as Europe/Moscow);
/// - with no API timezone, a confident zone.tab result is applied,
///   and low confidence keeps the old timezone with a hint to sync.
fn apply_location(
    settings: &mut Settings,
    lang: &LangData,
    geo: GeoLocation,
    api_timezone: Option<String>,
    api_authoritative: bool,
) {
    let old_timezone = settings.region.timezone.clone();
    let timezone = api_timezone.clone().unwrap_or_else(|| old_timezone.clone());
    let district_name = geo.district.clone();
    settings.region = crate::settings::Region {
        country: geo.country.clone(),
        city: geo.city.clone(),
        district: geo.district,
        lat: geo.lat,
        lon: geo.lon,
        timezone,
    };
    save_settings(settings, None);
    println!(
        "{}",
        lang.fmt(
            "messages.location_updated",
            &[&district_name, &geo.city, &geo.country]
        )
    );
    if api_authoritative {
        return;
    }
    let nearest = crate::utils::nearest_timezone(geo.lat, geo.lon);
    let override_zone = match (&api_timezone, &nearest) {
        // API present but zone.tab confidently disagrees: trust zone.tab.
        (Some(_), Some(z)) if z.is_confident() && z.name != settings.region.timezone => {
            Some(z.name.clone())
        }
        // No API timezone: confidently apply zone.tab when it differs.
        (None, Some(z)) if z.is_confident() && z.name != settings.region.timezone => {
            Some(z.name.clone())
        }
        _ => None,
    };
    if let Some(zone) = override_zone {
        settings.region.timezone = zone;
        save_settings(settings, None);
        println!(
            "{}",
            lang.fmt("messages.timezone_updated", &[&settings.region.timezone])
        );
    } else if api_timezone.is_none() && !matches!(&nearest, Some(z) if z.name == old_timezone) {
        println!("{}", lang.get("messages.timezone_maybe_changed"));
    }
}

fn select_location_ip(settings: &mut Settings, lang: &LangData) -> bool {
    match detect_ip_location() {
        Some(geo) => {
            apply_location(settings, lang, geo, None, false);
            true
        }
        None => {
            println!("{}", lang.get("messages.network_error"));
            false
        }
    }
}

fn select_location_manually(settings: &mut Settings, lang: &LangData) -> bool {
    let Some(lat_text) = ask_line(&lang.get("messages.enter_latitude"), "", NumericKind::Float)
    else {
        return false;
    };
    let Ok(lat) = lat_text.trim().replace(',', ".").parse::<f64>() else {
        println!("{}", lang.get("messages.invalid_coordinates"));
        return false;
    };
    let Some(lon_text) = ask_line(
        &lang.get("messages.enter_longitude"),
        "",
        NumericKind::Float,
    ) else {
        return false;
    };
    let Ok(lon) = lon_text.trim().replace(',', ".").parse::<f64>() else {
        println!("{}", lang.get("messages.invalid_coordinates"));
        return false;
    };
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        println!("{}", lang.get("messages.invalid_coordinates"));
        return false;
    }
    let geo = reverse_geocode(lat, lon, &settings.language);
    apply_location(settings, lang, geo, None, false);
    true
}

fn select_region(settings: &mut Settings, lang: &LangData) -> bool {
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
                match fetch_json(&format!(
                    "{API}/countries/index.json?lang={}",
                    settings.language
                )) {
                    Ok(Value::Array(a)) => countries = Some(a),
                    _ => {
                        println!("{}", lang.get("messages.network_error"));
                        return false;
                    }
                }
            }
            let list = countries.as_ref().unwrap();
            let names: Vec<String> = list.iter().map(|o| label(o, &settings.language)).collect();
            match pick_index(&names, &lang.get("messages.select_country")) {
                Some(i) => {
                    country_idx = Some(i);
                    cities = None;
                    city_idx = None;
                    districts = None;
                }
                None => return false,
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
                match fetch_json(&format!(
                    "{API}/provinces/{cid}/index.json?lang={}",
                    settings.language
                )) {
                    Ok(Value::Array(a)) => cities = Some(a),
                    _ => {
                        println!("{}", lang.get("messages.network_error"));
                        country_idx = None;
                        continue;
                    }
                }
            }
            let list = cities.as_ref().unwrap();
            let names: Vec<String> = list.iter().map(|o| label(o, &settings.language)).collect();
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
            match fetch_json(&format!(
                "{API}/districts/{city_id}/index.json?lang={}",
                settings.language
            )) {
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
            .map(|d| localized_name(d, &settings.language).to_string())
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
        let district_name = localized_name(district, &settings.language).to_string();
        let mut api_tz_authoritative = false;
        let mut api_tz = district
            .get("timezone")
            .and_then(|v| v.as_str())
            .filter(|tz| tz.parse::<chrono_tz::Tz>().is_ok())
            .map(str::to_string);
        // China has a single official timezone (Asia/Shanghai); the
        // dataset's Asia/Urumqi entry would be two hours off there.
        if district.get("country_code").and_then(|v| v.as_str()) == Some("CN") {
            api_tz = Some("Asia/Shanghai".to_string());
            api_tz_authoritative = true;
        }
        apply_location(
            settings,
            lang,
            GeoLocation {
                lat,
                lon,
                country: label(country, &settings.language),
                city: label(city, &settings.language),
                district: district_name,
            },
            api_tz,
            api_tz_authoritative,
        );
        return true;
    }
}

fn adj_value(settings: &Settings, key: &str) -> i64 {
    let a = &settings.adjustments;
    match key {
        "fajr" => a.fajr,
        "sunrise" => a.sunrise,
        "dhuhr" => a.dhuhr,
        "asr" => a.asr,
        "maghrib" => a.maghrib,
        _ => a.isha,
    }
}

fn set_adj(settings: &mut Settings, key: &str, value: i64) {
    let a = &mut settings.adjustments;
    match key {
        "fajr" => a.fajr = value,
        "sunrise" => a.sunrise = value,
        "dhuhr" => a.dhuhr = value,
        "asr" => a.asr = value,
        "maghrib" => a.maghrib = value,
        _ => a.isha = value,
    }
}

fn tomorrow_next_prayer(
    settings: &Settings,
    now: DateTime<chrono_tz::Tz>,
) -> Option<(salah::prelude::Prayer, DateTime<chrono_tz::Tz>)> {
    let day = compute(settings, now.date_naive() + Duration::days(1)).ok()?;
    day.0
        .first()
        .map(|(prayer, time)| (*prayer, in_tz(*time, tz_of(settings))))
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
fn calendar_names(settings: &Settings) -> CalendarNames {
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

fn pick_or<'a>(arr: &'a [String], idx: usize, fallback: &'a str) -> &'a str {
    arr.get(idx).map(|s| s.as_str()).unwrap_or(fallback)
}

fn fmt_gregorian(settings: &Settings, date: chrono::NaiveDate, names: &CalendarNames) -> String {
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

fn epoch_date() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(622, 7, 19).unwrap()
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

fn fmt_hijri_parts(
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
fn fmt_date(settings: &Settings, date: chrono::NaiveDate) -> String {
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

/// Output format for --times/--days/default views.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, clap::ValueEnum)]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
    Csv,
    Ics,
}

/// Emoji representing each prayer (used in the next-prayer view).
fn prayer_emoji(prayer: salah::prelude::Prayer) -> &'static str {
    use salah::prelude::Prayer::*;
    match prayer {
        Fajr | FajrTomorrow => "🌙️",
        Sunrise => "🌅️",
        Dhuhr => "☀️",
        Asr => "⛅️",
        Maghrib => "🌇️",
        Isha => "🌃️",
        Qiyam => "🌌️",
    }
}

pub fn render_next_prayer(settings: &Settings, lang: &LangData, format: OutputFormat) -> String {
    use std::fmt::Write as _;
    let tz = tz_of(settings);
    let now = now_in(settings);
    let day = match compute(settings, now.date_naive()) {
        Ok(d) => d,
        Err(e) => return format!("Error calculating prayer time: {e}\n"),
    };
    let all = match compute_all(settings, now.date_naive()) {
        Ok(d) => d,
        Err(e) => return format!("Error calculating prayer time: {e}\n"),
    };
    type Row = (salah::prelude::Prayer, String, DateTime<chrono_tz::Tz>);
    let current: Option<Row> =
        current_tracked(&day, &all, now.with_timezone(&Utc)).and_then(|prayer| {
            day.0.iter().find_map(|(p, t)| {
                (*p == prayer).then(|| {
                    (
                        *p,
                        lang.get(&format!("prayers.{}", prayer_key(*p))),
                        in_tz(*t, tz),
                    )
                })
            })
        });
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
    }
    if next.is_none()
        && let Some((prayer, at)) = tomorrow_next_prayer(settings, now)
    {
        next = Some((
            prayer,
            lang.get(&format!("prayers.{}", prayer_key(prayer))),
            at,
        ));
    }
    let Some((next_prayer, next_name, next_at)) = next else {
        return String::new();
    };
    if format != OutputFormat::Text {
        let entry = |prayer: salah::prelude::Prayer, name: &str, at: &DateTime<chrono_tz::Tz>| {
            serde_json::json!({
                "name": prayer_key(prayer),
                "label": name,
                "emoji": prayer_emoji(prayer),
                "time": at.format("%H:%M").to_string(),
            })
        };
        let d = Duration::seconds((next_at - now).num_seconds());
        let mut next_obj = entry(next_prayer, &next_name, &next_at);
        next_obj["remaining"] =
            serde_json::Value::String(format_time_delta(d.to_std().unwrap_or_default(), lang));
        next_obj["remaining_seconds"] = serde_json::json!(d.num_seconds());
        if format == OutputFormat::Json {
            let mut root = serde_json::json!({
                "now": now.format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
                "timezone": settings.region.timezone,
                "next": next_obj,
            });
            if let Some((cp, name, at)) = &current {
                root["current"] = entry(*cp, name, at);
            }
            return format!("{}\n", serde_json::to_string_pretty(&root).unwrap());
        }
        let esc = |f: &str| -> String {
            if f.contains([',', '"', '\n']) {
                format!("\"{}\"", f.replace('"', "\"\""))
            } else {
                f.to_string()
            }
        };
        let mut out = String::from("section,name,time,remaining\n");
        if let Some((_cp, name, at)) = &current {
            let _ = writeln!(out, "current,{},{},", esc(name), at.format("%H:%M"));
        }
        let _ = writeln!(
            out,
            "next,{},{},{}",
            esc(&next_name),
            next_at.format("%H:%M"),
            esc(&format_time_delta(d.to_std().unwrap_or_default(), lang))
        );
        return out;
    }
    let mut out = String::new();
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
    writeln!(
        out,
        "⏳️ {}{} : {}",
        clock_label,
        " ".repeat(
            width.saturating_sub(unicode_width::UnicodeWidthStr::width(clock_label.as_str()))
        ),
        fmt_time(settings, &now)
    )
    .unwrap();
    if let Some((cp, name, at)) = &current {
        let arrow = match active_style(settings) {
            Some(style) => style.apply_to("◀").to_string(),
            None => "◀".to_string(),
        };
        writeln!(
            out,
            "{} {}{} : {} {}",
            prayer_emoji(*cp),
            name,
            pad(name),
            fmt_time(settings, at),
            arrow
        )
        .unwrap();
    }
    let d = Duration::seconds((next_at - now).num_seconds());
    writeln!(
        out,
        "{} {}{} : {} ⏰️ {}",
        prayer_emoji(next_prayer),
        next_name,
        pad(&next_name),
        fmt_time(settings, &next_at),
        format_time_delta(d.to_std().unwrap_or_default(), lang)
    )
    .unwrap();
    out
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
    let all = match compute_all(settings, now.date_naive()) {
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
    writeln!(out, "📍️ {}", settings.region.district).unwrap();
    writeln!(
        out,
        "📅️ {} {}",
        fmt_date(settings, now.date_naive()),
        fmt_time(settings, &now)
    )
    .unwrap();
    writeln!(out, "{header}").unwrap();
    // Rule spans the longest rendered row: one leading space + widest
    // name + " : " + time + the current-period marker suffix (" ◀").
    writeln!(out, "{}", "-".repeat(width + 11)).unwrap();
    // The period currently in progress is marked only when the latest
    // elapsed prayer is itself in the tracked-prayers list.
    let current = current_tracked(&day, &all, now.with_timezone(&Utc))
        .and_then(|prayer| day.0.iter().position(|(tracked, _)| *tracked == prayer));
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
            if color
                && Some(i) == current
                && let Some(s) = style
            {
                writeln!(out, "{}", s.apply_to(line)).unwrap();
            } else {
                writeln!(out, "{line}").unwrap();
            }
        }
    }
    if !marked && let Some((prayer, at)) = tomorrow_next_prayer(settings, now) {
        writeln!(out).unwrap();
        let d = Duration::seconds((at - now).num_seconds());
        let name = lang.get(&format!("prayers.{}", prayer_key(prayer)));
        let pad = " ".repeat(width - unicode_width::UnicodeWidthStr::width(name.as_str()));
        writeln!(
            out,
            " {name}{pad} : {} ⏰️ {}",
            fmt_time(settings, &at),
            format_time_delta(d.to_std().unwrap_or_default(), lang)
        )
        .unwrap();
    }
    out
}

/// Multi-day table over an inclusive date range:
/// `# | Fajr | Sunrise | Dhuhr | Asr | Maghrib | Isha | Date`
/// (text headers are localized; machine formats use stable keys,
/// 24h `HH:MM` times and ISO Gregorian dates).
pub fn build_table_range(
    settings: &Settings,
    lang: &LangData,
    start: chrono::NaiveDate,
    end: chrono::NaiveDate,
    format: OutputFormat,
) -> Result<String, String> {
    use std::fmt::Write as _;
    let tz = tz_of(settings);
    let count = (end - start).num_days() + 1;
    if count <= 0 {
        return Err("Invalid date range".to_string());
    }

    if format == OutputFormat::Ics {
        let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//adhan-cli//EN\r\n");
        for offset in 0..count {
            let date = start + Duration::days(offset);
            let day = compute(settings, date)?;
            for (prayer, t) in &day.0 {
                let local = in_tz(*t, tz);
                let _ = writeln!(
                    out,
                    "BEGIN:VEVENT\r\nUID:adhan-cli-{}-{}@adhan-cli\r\nDTSTAMP:{}\r\nDTSTART:{}\r\nSUMMARY:{}\r\nEND:VEVENT",
                    date.format("%Y%m%d"),
                    prayer_key(*prayer),
                    chrono::Utc::now().format("%Y%m%dT%H%M%SZ"),
                    local.format("%Y%m%dT%H%M%S"),
                    lang.get(&format!("prayers.{}", prayer_key(*prayer)))
                );
            }
        }
        out.push_str("END:VCALENDAR\r\n");
        return Ok(out);
    }

    if format != OutputFormat::Text {
        let mut out = String::new();
        let tracked = crate::prayer::tracked_keys(settings);
        let mut csv_rows: Vec<String> = Vec::new();
        let mut json_rows: Vec<serde_json::Value> = Vec::new();
        for offset in 0..count {
            let date = start + Duration::days(offset);
            let day = compute(settings, date)?;
            let times: Vec<String> = day
                .0
                .iter()
                .map(|(_, t)| in_tz(*t, tz).format("%H:%M").to_string())
                .collect();
            if format == OutputFormat::Csv {
                let mut row = format!("{}", offset + 1);
                for t in &times {
                    row.push_str(&format!(",{t}"));
                }
                row.push_str(&format!(",{}", date.format("%Y-%m-%d")));
                csv_rows.push(row);
            } else {
                let mut obj = serde_json::Map::new();
                obj.insert("index".into(), serde_json::json!(offset + 1));
                obj.insert(
                    "date".into(),
                    serde_json::json!(date.format("%Y-%m-%d").to_string()),
                );
                for ((prayer, _), t) in day.0.iter().zip(&times) {
                    obj.insert(prayer_key(*prayer).into(), serde_json::json!(t));
                }
                if settings.calendar != "gregorian" {
                    obj.insert(
                        "hijri_date".into(),
                        serde_json::json!(fmt_date(settings, date)),
                    );
                }
                json_rows.push(serde_json::Value::Object(obj));
            }
        }
        if format == OutputFormat::Csv {
            writeln!(out, "index,{},date", tracked.join(",")).unwrap();
            for row in &csv_rows {
                writeln!(out, "{row}").unwrap();
            }
            return Ok(out);
        }
        return Ok(format!(
            "{}\n",
            serde_json::to_string_pretty(&serde_json::Value::Array(json_rows)).unwrap()
        ));
    }

    let tracked = crate::prayer::tracked_keys(settings);
    let mut header: Vec<String> = vec![lang.get("messages.index_label")];
    for p in &tracked {
        header.push(lang.get(&format!("prayers.{p}")));
    }
    header.push(lang.get("messages.date_label"));

    let mut rows: Vec<Vec<String>> = Vec::new();
    for offset in 0..count {
        let date = start + Duration::days(offset);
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

/// Next `days` days starting today (see `build_table_range`).
pub fn build_table(
    settings: &Settings,
    lang: &LangData,
    days: u32,
    format: OutputFormat,
) -> Result<String, String> {
    let today = now_in(settings).date_naive();
    let end = today + Duration::days(days.saturating_sub(1) as i64);
    build_table_range(settings, lang, today, end, format)
}

#[cfg(test)]
mod localized_name_tests {
    use super::*;
    #[test]
    fn prefers_translations_with_ui_code_mapping() {
        let v = serde_json::json!({
            "name": "Germany",
            "iso2": "DE",
            "translations": {"de": "Deutschland", "tr": "Almanya", "zh-CN": "德国"}
        });
        assert_eq!(localized_name(&v, "de"), "Deutschland");
        assert_eq!(localized_name(&v, "tr"), "Almanya");
        assert_eq!(localized_name(&v, "zh"), "德国");
        assert_eq!(localized_name(&v, "en"), "Germany");
        assert_eq!(label(&v, "tr"), "Almanya (DE)");
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    fn test_settings() -> Settings {
        Settings {
            language: "en".into(),
            ..Settings::default()
        }
    }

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
        let mut s = test_settings();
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
        s.calendar = "hijri_tabular".into();
        s.date_format = "iso".into();
        assert_eq!(fmt_date(&s, date), "1448-07-04");
    }

    #[test]
    fn table_range_json_csv_ics() {
        let s = test_settings();
        let lang = crate::language::load_language("en").unwrap();
        let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let end = chrono::NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();

        let json_text = build_table_range(&s, &lang, start, end, OutputFormat::Json).unwrap();
        let rows: Vec<serde_json::Value> = serde_json::from_str(&json_text).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["index"], 1);
        assert_eq!(rows[0]["date"], "2026-12-20");
        assert!(rows[0]["fajr"].as_str().is_some());

        let csv = build_table_range(&s, &lang, start, end, OutputFormat::Csv).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(
            lines[0],
            "#,fajr,sunrise,dhuhr,asr,maghrib,isha,date".replace("#", "index")
        );
        assert!(lines[1].starts_with("1,"));

        let ics = build_table_range(&s, &lang, start, end, OutputFormat::Ics).unwrap();
        assert!(ics.starts_with("BEGIN:VCALENDAR"));
        assert_eq!(
            ics.matches("BEGIN:VEVENT").count(),
            3 * s.prayers.split(',').count()
        );
        assert!(ics.trim_end().ends_with("END:VCALENDAR"));
    }

    #[test]
    fn next_prayer_json_shape() {
        let s = test_settings();
        let lang = crate::language::load_language("en").unwrap();
        let text = render_next_prayer(&s, &lang, OutputFormat::Json);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(v["next"]["time"].as_str().is_some());
        assert!(v["next"]["remaining_seconds"].as_i64().is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::{NumericKind, mid_sentence};

    #[test]
    fn numeric_input_filtering() {
        assert!(NumericKind::Int.allows('5', false));
        assert!(NumericKind::Int.allows('-', true));
        assert!(!NumericKind::Int.allows('-', false));
        assert!(!NumericKind::Int.allows('a', true));
        assert!(!NumericKind::Int.allows('.', true));
        assert!(NumericKind::Float.allows('.', false));
        assert!(NumericKind::Float.allows(',', false));
        assert!(NumericKind::Float.allows('e', false));
        assert!(NumericKind::Float.allows('-', true));
        assert!(!NumericKind::Float.allows('-', false));
        assert!(!NumericKind::Float.allows('x', false));
    }

    #[test]
    fn turkish_case_folding() {
        // İ (dotted capital I) -> i, I (dotless capital I) -> ı.
        assert_eq!(mid_sentence("İleri değer", "tr"), "ileri değer");
        assert_eq!(mid_sentence("Iğdır değer", "tr"), "ığdır değer");
    }

    #[test]
    fn mid_sentence_rules() {
        assert_eq!(mid_sentence("Enter value", "en"), "enter value");
        // German nouns stay capitalized mid-sentence.
        assert_eq!(mid_sentence("Wert eingeben", "de"), "Wert eingeben");
        assert_eq!(mid_sentence("", "tr"), "");
    }
}
