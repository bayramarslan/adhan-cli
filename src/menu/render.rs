use super::*;

pub(super) fn adj_value(settings: &Settings, key: &str) -> i64 {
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

pub(super) fn set_adj(settings: &mut Settings, key: &str, value: i64) {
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
pub(super) fn fmt_date(settings: &Settings, date: chrono::NaiveDate) -> String {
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
            Some(style) => style.apply(&marker_for_style(&settings.icon_style)),
            None => marker_for_style(&settings.icon_style),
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
    // name + " : " + time (5) + the current-period marker suffix,
    // whose width depends on the icon style (emoji / nerd glyph +
    // trailing space / "<").
    let marker_suffix = format!(" {}", marker_for_style(&settings.icon_style));
    let rule_len = width + 7 + unicode_width::UnicodeWidthStr::width(marker_suffix.as_str());
    writeln!(out, "{}", "-".repeat(rule_len)).unwrap();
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
                (true, Some(s)) => format!(" {}", s.apply(&marker_for_style(&settings.icon_style))),
                _ => format!(" {}", marker_for_style(&settings.icon_style)),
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
                writeln!(out, "{}", s.apply(&line)).unwrap();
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
        let lang = crate::language::load_language_with_style("en", "emoji").unwrap();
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
        let lang = crate::language::load_language_with_style("en", "emoji").unwrap();
        let text = render_next_prayer(&s, &lang, OutputFormat::Json);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(v["next"]["time"].as_str().is_some());
        assert!(v["next"]["remaining_seconds"].as_i64().is_some());
    }
}
