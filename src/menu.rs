use crate::language::{CalendarNames, LangData, get_available_languages};
use crate::prayer::{
    ALL_PRAYER_KEYS, HIGH_LATITUDE_RULES, MADHABS, METHODS, ROUNDING_NAMES, compute, compute_all,
    current_tracked, in_tz, now_in, tracked_keys, tz_of,
};
use crate::settings::{Settings, parse_hex_color, save_settings};
use crate::utils::{
    GeoLocation, all_timezones, detect_ip_location, fold_tr, format_time_delta, fuzzy_score_tr,
    http_client, icon_emoji, marker_for_style, resolve_timezone_api, reverse_geocode,
};
use chrono::{DateTime, Datelike, Duration, Utc};

use std::path::PathBuf;

mod location;
mod render;
mod settings;

use console::{Key, Term};
use dialoguer::{Select, theme::ColorfulTheme};
use location::{select_location_ip, select_location_manually, select_region};
pub(crate) use render::{
    OutputFormat, build_table, build_table_range, render_next_prayer, render_prayer_times,
};
use render::{adj_value, fmt_date, set_adj};
use serde_json::Value;
pub use settings::config_menu;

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

/// (stored value, locale key) pairs for the Date/Calendar submenu.
const CALENDARS: &[(&str, &str)] = &[
    ("gregorian", "menu.cal_gregorian"),
    ("hijri", "menu.cal_hijri"),
    ("hijri_tabular", "menu.cal_hijri_tabular"),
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
enum ActiveStyle {
    Console(console::Style),
    Ansi256(u8),
}

impl ActiveStyle {
    fn apply(&self, text: &str) -> String {
        match self {
            ActiveStyle::Console(style) => style.apply_to(text).to_string(),
            ActiveStyle::Ansi256(n) => format!("\x1b[38;5;{n}m{text}\x1b[0m"),
        }
    }
}

/// Nearest xterm-256 palette index for an RGB color (console has
/// no truecolor support, so hex colors are approximated).
fn nearest_xterm256(r: u8, g: u8, b: u8) -> u8 {
    let levels = [0u16, 95, 135, 175, 215, 255];
    let dist = |pr: u16, pg: u16, pb: u16| {
        let dr = r as i32 - pr as i32;
        let dg = g as i32 - pg as i32;
        let db = b as i32 - pb as i32;
        dr * dr + dg * dg + db * db
    };
    let mut best = (i32::MAX, 16u8);
    for ri in 0..6 {
        for gi in 0..6 {
            for bi in 0..6 {
                let d = dist(levels[ri], levels[gi], levels[bi]);
                if d < best.0 {
                    best = (d, (16 + 36 * ri + 6 * gi + bi) as u8);
                }
            }
        }
    }
    for i in 0..24u16 {
        let v = 8 + 10 * i;
        let d = dist(v, v, v);
        if d < best.0 {
            best = (d, (232 + i) as u8);
        }
    }
    best.1
}

fn active_style(settings: &Settings) -> Option<ActiveStyle> {
    if settings.active_color == "none" {
        return None;
    }
    if let Some((r, g, b)) = parse_hex_color(&settings.active_color) {
        return Some(ActiveStyle::Ansi256(nearest_xterm256(r, g, b)));
    }
    let style = console::Style::new();
    Some(ActiveStyle::Console(match settings.active_color.as_str() {
        "yellow" => style.yellow().bright(),
        "cyan" => style.cyan().bright(),
        "magenta" => style.magenta().bright(),
        "red" => style.red().bright(),
        "blue" => style.blue().bright(),
        "white" => style.white().bright(),
        _ => style.green().bright(),
    }))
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

/// Parse user-entered floats, accepting a comma decimal separator.
pub(super) fn parse_f64(s: &str) -> Result<f64, std::num::ParseFloatError> {
    let normalized: String = s
        .trim()
        .chars()
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    normalized.parse()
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
    fn nearest_xterm256_matches() {
        assert_eq!(super::nearest_xterm256(255, 0, 0), 196);
        assert_eq!(super::nearest_xterm256(0, 0, 0), 16);
        assert_eq!(super::nearest_xterm256(255, 255, 255), 231);
        assert_eq!(super::nearest_xterm256(128, 128, 128), 244);
    }
    #[test]
    fn mid_sentence_rules() {
        assert_eq!(mid_sentence("Enter value", "en"), "enter value");
        // German nouns stay capitalized mid-sentence.
        assert_eq!(mid_sentence("Wert eingeben", "de"), "Wert eingeben");
        assert_eq!(mid_sentence("", "tr"), "");
    }
}
