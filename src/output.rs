use crate::menu::{
    OutputFormat, build_table, build_table_range, render_next_prayer, render_prayer_times,
};
use crate::{Args, language, prayer, settings};
use std::path::PathBuf;

pub(crate) fn emit(text: String, output: &Option<PathBuf>) {
    match output {
        Some(path) => {
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
                && let Err(e) = std::fs::create_dir_all(parent)
            {
                eprintln!("Could not create output directory: {e}");
                std::process::exit(1);
            }
            match std::fs::write(path, &text) {
                Ok(()) => println!("Saved to {}", path.display()),
                Err(e) => {
                    eprintln!("Could not write output file: {e}");
                    std::process::exit(1);
                }
            }
        }
        None => print!("{text}"),
    }
}

/// Render one output pass for the selected mode/format.
pub(crate) fn render_for(
    settings: &settings::Settings,
    lang: &language::LangData,
    args: &Args,
    range: Option<(chrono::NaiveDate, chrono::NaiveDate)>,
    format: OutputFormat,
    color: bool,
) -> Result<String, String> {
    if let Some((start, end)) = range {
        build_table_range(settings, lang, start, end, format)
    } else if let Some(days) = args.days.filter(|d| *d > 1) {
        build_table(settings, lang, days, format)
    } else if args.times {
        if format == OutputFormat::Text {
            Ok(render_prayer_times(settings, lang, color))
        } else {
            let today = prayer::now_in(settings).date_naive();
            build_table_range(settings, lang, today, today, format)
        }
    } else if format == OutputFormat::Ics {
        let today = prayer::now_in(settings).date_naive();
        build_table_range(settings, lang, today, today, format)
    } else {
        Ok(render_next_prayer(settings, lang, format))
    }
}

/// `--indent` value parser: negatives and unparseable values
/// become 0, values above 40 clamp to 40.
pub(crate) fn parse_indent(v: &str) -> Result<u32, String> {
    Ok(v.trim().parse::<i64>().map_or(0, |n| n.clamp(0, 40) as u32))
}

/// Prefix every non-empty line with `indent` spaces.
pub(crate) fn apply_indent(text: &str, indent: usize) -> String {
    if indent == 0 {
        return text.to_string();
    }
    let prefix = " ".repeat(indent);
    let mut out = String::with_capacity(text.len() + indent * 8);
    for chunk in text.split_inclusive('\n') {
        if chunk == "\n" {
            out.push_str(chunk);
        } else {
            out.push_str(&prefix);
            out.push_str(chunk);
        }
    }
    out
}

pub(crate) fn ascii_filter(text: &str) -> String {
    text.chars()
        .filter(|c| {
            let u = *c as u32;
            !(0x1f000..=0x1faff).contains(&u) && !(0x2000..=0x2bff).contains(&u) && *c != '\u{fe0f}'
        })
        .collect()
}

pub(crate) fn extension(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Text => "txt",
        OutputFormat::Json => "json",
        OutputFormat::Csv => "csv",
        OutputFormat::Ics => "ics",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ascii_filter_strips_symbols_keeps_text() {
        assert_eq!(ascii_filter("🌇 Akşam ◀ ⏰️ 17:43"), " Akşam   17:43");
        assert_eq!(ascii_filter(""), "");
        assert_eq!(ascii_filter("plain ASCII 123 :"), "plain ASCII 123 :");
    }
    #[test]
    fn indent_value_parsing() {
        assert_eq!(parse_indent("0").unwrap(), 0);
        assert_eq!(parse_indent("4").unwrap(), 4);
        assert_eq!(parse_indent("-1").unwrap(), 0);
        assert_eq!(parse_indent("abc").unwrap(), 0);
        assert_eq!(parse_indent("99").unwrap(), 40);
        assert_eq!(parse_indent(" 3 ").unwrap(), 3);
    }
    #[test]
    fn indent_prefixes_lines() {
        assert_eq!(apply_indent("a\nb\n", 0), "a\nb\n");
        assert_eq!(apply_indent("a\nb\n", 3), "   a\n   b\n");
        assert_eq!(apply_indent("a\n\nb", 2), "  a\n\n  b");
    }
}
