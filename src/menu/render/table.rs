use super::*;

/// 24h `HH:MM` times and ISO Gregorian dates).
pub(crate) fn build_table_range(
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
        let escape_ics = |s: &str| {
            s.replace('\\', "\\\\")
                .replace(';', "\\;")
                .replace(',', "\\,")
                .replace('\r', "")
                .replace('\n', "\\n")
        };
        let dtstamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
        let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//adhan-cli//EN\r\n");
        for offset in 0..count {
            let date = start + Duration::days(offset);
            let day = compute(settings, date)?;
            for (prayer, t) in &day.0 {
                let _ = write!(
                    out,
                    "BEGIN:VEVENT\r\nUID:adhan-cli-{}-{}@adhan-cli\r\nDTSTAMP:{}\r\nDTSTART:{}\r\nSUMMARY:{}\r\nEND:VEVENT\r\n",
                    date.format("%Y%m%d"),
                    prayer_key(*prayer),
                    dtstamp,
                    t.format("%Y%m%dT%H%M%SZ"),
                    escape_ics(&lang.get(&format!("prayers.{}", prayer_key(*prayer))))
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
                // Key order: index, prayers (chronological), date, hijri_date.
                // Requires serde_json's preserve_order feature.
                let mut obj = serde_json::Map::new();
                obj.insert("index".into(), serde_json::json!(offset + 1));
                for ((prayer, _), t) in day.0.iter().zip(&times) {
                    obj.insert(prayer_key(*prayer).into(), serde_json::json!(t.clone()));
                }
                obj.insert(
                    "date".into(),
                    serde_json::json!(date.format("%Y-%m-%d").to_string()),
                );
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
                .map(|s| display_width(s))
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
                    " ".repeat(widths[c] - display_width(&cell))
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
pub(crate) fn build_table(
    settings: &Settings,
    lang: &LangData,
    days: u32,
    format: OutputFormat,
) -> Result<String, String> {
    let today = now_in(settings).date_naive();
    let end = today + Duration::days(days.saturating_sub(1) as i64);
    build_table_range(settings, lang, today, end, format)
}
