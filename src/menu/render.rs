use super::*;

/// Display width in terminal cells, summed per grapheme cluster.
///
/// Plain `UnicodeWidthStr::width` counts spacing combining marks
/// (category Mc, common in Indic scripts like Bengali/Devanagari) as a
/// full cell on top of their base letter, while terminals render the
/// whole cluster in one cell — so ':' alignment drifts in those
/// languages. Taking the widest char per cluster matches terminals.
pub(super) fn display_width(s: &str) -> usize {
    use unicode_segmentation::UnicodeSegmentation;
    use unicode_width::UnicodeWidthChar;
    s.graphemes(true)
        .map(|g| {
            g.chars()
                .map(|c| UnicodeWidthChar::width(c).unwrap_or(0))
                .max()
                .unwrap_or(0)
        })
        .sum()
}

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

mod date;
mod table;

pub(crate) use date::fmt_date;
#[allow(unused_imports)]
pub(crate) use date::tabular_hijri;
pub(crate) use date::{fmt_time, tomorrow_next_prayer};
pub(crate) use table::{build_table, build_table_range};
/// Output format for --times/--days/default views.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, clap::ValueEnum)]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
    Csv,
    Ics,
}

/// Emoji representing each prayer (used in the next-prayer view),
/// looked up by key from the shared ICONS list.
fn prayer_emoji(prayer: salah::prelude::Prayer) -> &'static str {
    icon_emoji(prayer_key(prayer))
}

pub fn render_next_prayer(settings: &Settings, lang: &LangData, format: OutputFormat) -> String {
    use std::fmt::Write as _;
    let tz = tz_of(settings);
    let now = now_in(settings);
    let all = match compute_all(settings, now.date_naive()) {
        Ok(d) => d,
        Err(e) => return format!("Error calculating prayer time: {e}\n"),
    };
    let day = crate::prayer::filter_tracked(&all, settings);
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
    .map(display_width)
    .max()
    .unwrap_or(0);
    let pad = |name: &str| " ".repeat(width - display_width(name));
    let clock_label = lang.get("messages.time_label");
    writeln!(
        out,
        "{} {}{} : {}",
        icon_emoji("hourglass"),
        clock_label,
        " ".repeat(
            width.saturating_sub(display_width(&clock_label))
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
        "{} {}{} : {} {} {}",
        prayer_emoji(next_prayer),
        next_name,
        pad(&next_name),
        fmt_time(settings, &next_at),
        icon_emoji("alarm"),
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
    let all = match compute_all(settings, now.date_naive()) {
        Ok(d) => d,
        Err(e) => {
            return format!("Error calculating prayer times: {e}\n");
        }
    };
    let day = crate::prayer::filter_tracked(&all, settings);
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
        .map(|(name, _)| display_width(name))
        .max()
        .unwrap_or(0);
    writeln!(out, "{} {}", icon_emoji("region"), settings.region.district).unwrap();
    writeln!(
        out,
        "{} {} {}",
        icon_emoji("date_calendar"),
        fmt_date(settings, now.date_naive()),
        fmt_time(settings, &now)
    )
    .unwrap();
    writeln!(out, "{header}").unwrap();
    // Rule spans the longest rendered row plus one: one leading space +
    // widest name + " : " + time (5) + the current-period marker suffix,
    // whose width depends on the icon style (emoji / nerd glyph +
    // trailing space / "<"), and one extra dash.
    let marker_suffix = format!(" {}", marker_for_style(&settings.icon_style));
    let rule_len = width + 8 + display_width(&marker_suffix);
    writeln!(out, "{}", "-".repeat(rule_len)).unwrap();
    // The period currently in progress is marked only when the latest
    // elapsed prayer is itself in the tracked-prayers list.
    let current = current_tracked(&day, &all, now.with_timezone(&Utc))
        .and_then(|prayer| day.0.iter().position(|(tracked, _)| *tracked == prayer));
    let mut marked = false;
    for (i, (name, local)) in rows.iter().enumerate() {
        let pad = " ".repeat(width - display_width(name));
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
                " {name}{pad} : {} {} {}",
                fmt_time(settings, local),
                icon_emoji("alarm"),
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
        let pad = " ".repeat(width - display_width(&name));
        writeln!(
            out,
            " {name}{pad} : {} {} {}",
            fmt_time(settings, &at),
            icon_emoji("alarm"),
            format_time_delta(d.to_std().unwrap_or_default(), lang)
        )
        .unwrap();
    }
    out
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
    fn display_width_counts_clusters_not_combining_marks() {
        // Bengali: spacing marks (Mc) must not add a cell beyond their
        // base letter, or ':' alignment drifts in Indic languages.
        assert_eq!(display_width("সূর্যোদয়"), 4);
        assert_eq!(display_width("মাগরিব"), 4);
        assert_eq!(display_width("ফজর"), 3);
        // CJK chars stay double-width.
        assert_eq!(display_width("日の出"), 6);
        assert_eq!(display_width("Sunrise"), 7);
    }

    #[test]
    fn json_table_keys_in_chronological_order() {
        // Documented output contract: index, tracked prayers in
        // chronological order, then date. Assert on the parsed
        // object's key sequence (preserve_order), not raw text.
        let s = test_settings();
        let lang = crate::language::load_language_with_style("en", "emoji").unwrap();
        let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let text = build_table_range(&s, &lang, start, start, OutputFormat::Json).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let row = v.as_array().unwrap()[0].as_object().unwrap();
        let keys: Vec<&str> = row.keys().map(String::as_str).collect();
        let mut expected = vec!["index"];
        expected.extend(crate::prayer::tracked_keys(&s));
        expected.push("date");
        if s.calendar != "gregorian" {
            expected.push("hijri_date");
        }
        assert_eq!(keys, expected);
        assert_eq!(row["index"], serde_json::json!(1));
        assert_eq!(
            row["date"],
            serde_json::json!(start.format("%Y-%m-%d").to_string())
        );
    }

    #[test]
    fn next_prayer_json_contract() {
        let s = test_settings();
        let lang = crate::language::load_language_with_style("en", "emoji").unwrap();
        let text = render_next_prayer(&s, &lang, OutputFormat::Json);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(v["now"].as_str().is_some_and(|t| t.len() >= 10));
        assert_eq!(v["timezone"], serde_json::json!(s.region.timezone));
        let next = &v["next"];
        let name = next["name"].as_str().expect("next.name");
        assert!(
            crate::prayer::tracked_keys(&s).contains(&name),
            "next prayer {name} must be a tracked prayer"
        );
        assert!(!next["label"].as_str().unwrap_or("").is_empty());
        assert_eq!(next["emoji"], serde_json::json!(icon_emoji(name)));
        let time = next["time"].as_str().expect("next.time");
        assert!(
            time.len() == 5 && time.as_bytes()[2] == b':',
            "next.time must be HH:MM, got {time}"
        );
        assert!(!next["remaining"].as_str().unwrap_or("").is_empty());
        let secs = next["remaining_seconds"].as_i64().expect("remaining_seconds");
        assert!((0..86_400).contains(&secs), "remaining_seconds={secs}");
    }
}
