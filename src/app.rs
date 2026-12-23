use crate::completions::{argv_with_defaults, completion_command, refresh_shell_completions};
use crate::language;
use crate::menu::{OutputFormat, config_menu};
use crate::output::{apply_indent, ascii_filter, emit, extension, render_for};
use crate::settings::{get_settings_path, load_settings};
use crate::{Args, prayer, settings, update, utils};
use clap::Parser;
use std::path::PathBuf;

type DateRange = (chrono::NaiveDate, chrono::NaiveDate);

pub fn run() {
    let args = Args::try_parse_from(argv_with_defaults()).unwrap_or_else(|e| e.exit());
    if args.no_color {
        console::set_colors_enabled(false);
    }
    if handle_simple_commands(&args) || delete_profile_cmd(&args) {
        return;
    }
    let effective_path = resolve_effective_path(&args);
    if handle_path_commands(&args, &effective_path) {
        return;
    }
    let mut settings = load_settings(effective_path.as_ref());
    settings::ensure_icons_file();
    let before = settings.clone();
    // One-off overrides: applied in memory only, never saved.
    apply_overrides(&args, &mut settings);
    if save_or_show_cmd(&args, &mut settings, &before, &effective_path) {
        return;
    }
    let lang = match language::load_language_with_style(&settings.language, &settings.icon_style) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    if args.check_update || args.update {
        update::run_forced(effective_path.as_ref(), &lang, args.update);
        return;
    }
    let plain_text_run = args.format.is_empty()
        || (args.format.len() == 1 && matches!(args.format[0], OutputFormat::Text));
    if plain_text_run && args.output.is_none() && !args.save && !args.watch && !args.qibla {
        update::maybe_prompt(&settings, effective_path.as_ref(), &lang);
    }
    if args.watch && (args.output.is_some() || args.save) {
        eprintln!("--watch cannot be combined with --output/--save");
        std::process::exit(2);
    }
    if args.save && args.output.is_some() {
        eprintln!("--save cannot be combined with --output");
        std::process::exit(2);
    }
    let range = resolve_range(&args, &settings);
    let formats: Vec<OutputFormat> = if args.format.is_empty() {
        vec![OutputFormat::Text]
    } else {
        args.format.clone()
    };
    if args.qibla {
        print_qibla(&settings, &lang);
    } else if args.config {
        // Reload from file so one-off CLI overrides are not persisted
        // by menu saves — but presentation overrides (language, icon
        // style) must carry over, or the menu ignores --icon-style.
        let mut menu_settings = load_settings(effective_path.as_ref());
        carry_presentation_overrides(&mut menu_settings, &settings);
        config_menu(&mut menu_settings, effective_path.as_ref());
    } else if args.watch {
        run_watch(&args, &settings, &lang, range, &formats);
    } else {
        run_once(&args, &settings, &lang, range, &formats);
    }
}

/// `--version`, `--methods`, `--list-profiles`: print and exit.
/// Returns true when the command was handled.
fn handle_simple_commands(args: &Args) -> bool {
    if args.version {
        println!("adhan-cli {}", env!("CARGO_PKG_VERSION"));
        return true;
    }
    if args.methods {
        for (name, _) in prayer::METHODS {
            println!("{name}");
        }
        return true;
    }
    if args.list_profiles {
        let names = settings::list_profiles();
        if names.is_empty() {
            eprintln!("No profiles in {}", settings::profiles_dir().display());
        }
        for name in names {
            println!("{name}");
        }
        return true;
    }
    false
}

fn delete_profile_cmd(args: &Args) -> bool {
    if let Some(name) = &args.delete_profile {
        let Some(path) = settings::profile_path(name) else {
            eprintln!("Invalid profile name: {name}");
            std::process::exit(2);
        };
        match std::fs::remove_file(&path) {
            Ok(()) => {
                println!(
                    "Deleted {} ({})",
                    settings::normalize_profile_name(name).unwrap_or_else(|| name.clone()),
                    path.display()
                );
                refresh_shell_completions();
            }
            Err(e) => {
                eprintln!("Could not delete profile {name}: {e}");
                std::process::exit(1);
            }
        }
        return true;
    }
    false
}

/// `--load` resolves to `profiles/<name>.json`; anything else keeps
/// the existing `--config-file`/env/default resolution.
fn resolve_effective_path(args: &Args) -> Option<PathBuf> {
    if let Some(name) = &args.load {
        let Some(path) = settings::profile_path(name) else {
            eprintln!("Invalid profile name: {name}");
            std::process::exit(2);
        };
        if !path.exists() {
            eprintln!("Profile not found: {name}");
            eprintln!(
                "Profiles are stored in {}",
                settings::profiles_dir().display()
            );
            eprintln!("Create it with --save-profile {name}");
            let available = settings::list_profiles();
            if !available.is_empty() {
                eprintln!("Available: {}", available.join(", "));
            }
            std::process::exit(1);
        }
        Some(path)
    } else {
        args.config_file.clone()
    }
}

fn handle_path_commands(args: &Args, effective_path: &Option<PathBuf>) -> bool {
    if args.config_path {
        println!("{}", get_settings_path(effective_path.as_ref()).display());
        return true;
    }
    if set_default_profile_cmd(args) {
        return true;
    }
    if args.profiles_path {
        println!("{}", settings::profiles_dir().display());
        return true;
    }
    if let Some(shell) = args.completion {
        let mut cmd = completion_command();
        clap_complete::generate(shell, &mut cmd, "adhan-cli", &mut std::io::stdout());
        return true;
    }
    false
}

fn set_default_profile_cmd(args: &Args) -> bool {
    if let Some(name) = &args.set_default_profile {
        let Some(profile) = settings::profile_path(name) else {
            eprintln!("Invalid profile name: {name}");
            std::process::exit(2);
        };
        if !profile.exists() {
            eprintln!("Profile not found: {name}");
            std::process::exit(1);
        }
        let target = get_settings_path(None);
        let canonical_profile = std::fs::canonicalize(&profile).unwrap_or_else(|_| profile.clone());
        let already = std::fs::read_link(&target)
            .map(|t| {
                let resolved = if t.is_absolute() {
                    t
                } else {
                    target
                        .parent()
                        .map(|p| p.join(&t))
                        .unwrap_or_else(|| t.clone())
                };
                std::fs::canonicalize(&resolved).unwrap_or(resolved) == canonical_profile
            })
            .unwrap_or(false);
        if already {
            println!("{name} is already the default profile");
            return true;
        }
        if let Some(parent) = target.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            eprintln!("Could not prepare settings directory: {e}");
            std::process::exit(1);
        }
        let backup = target.with_extension("json.bak");
        let had_target = target.exists() || target.symlink_metadata().is_ok();
        if had_target && let Err(e) = std::fs::copy(&target, &backup) {
            eprintln!(
                "Could not back up existing settings to {}: {e}",
                backup.display()
            );
            std::process::exit(1);
        }
        #[cfg(unix)]
        let linked = {
            let tmp_link = target.with_extension("json.link.tmp");
            let _ = std::fs::remove_file(&tmp_link);
            match std::os::unix::fs::symlink(&canonical_profile, &tmp_link) {
                Ok(()) => match std::fs::rename(&tmp_link, &target) {
                    Ok(()) => true,
                    Err(_) => {
                        let _ = std::fs::remove_file(&tmp_link);
                        false
                    }
                },
                Err(_) => false,
            }
        };
        #[cfg(not(unix))]
        let linked = false;
        if linked {
            println!(
                "Default settings now point to {}",
                canonical_profile.display()
            );
        } else {
            let tmp = target.with_extension("json.tmp");
            let copied = std::fs::copy(&canonical_profile, &tmp)
                .and_then(|_| std::fs::rename(&tmp, &target));
            match copied {
                Ok(()) => println!(
                    "Copied {name} to {} as the default settings",
                    target.display()
                ),
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    eprintln!("Could not set default profile: {e}");
                    if had_target {
                        eprintln!("Existing settings backed up at {}", backup.display());
                    }
                    std::process::exit(1);
                }
            }
        }
        return true;
    }
    false
}

/// Copy presentation overrides (language, icon style) from the
/// in-memory settings into freshly loaded menu settings, so
/// `--config --icon-style nerd` styles the menu while other one-off
/// overrides remain unpersisted.
fn carry_presentation_overrides(target: &mut settings::Settings, source: &settings::Settings) {
    target.language = source.language.clone();
    target.icon_style = source.icon_style.clone();
}

/// CLI overrides, applied in memory only (never saved). Latitude/
/// longitude are applied both before and after `--city` so explicit
/// coordinates win over the geocoded ones.
fn apply_overrides(args: &Args, settings: &mut settings::Settings) {
    if let Some(lat) = args.lat {
        settings.region.lat = lat;
    }
    if let Some(lon) = args.lon {
        settings.region.lon = lon;
    }
    if let Some(method) = &args.method {
        settings.method = method.clone();
    }
    if let Some(tz) = &args.timezone {
        if tz.parse::<chrono_tz::Tz>().is_err() {
            eprintln!("Invalid timezone: {tz}");
            std::process::exit(2);
        }
        settings.region.timezone = tz.clone();
    }
    if let Some(madhab) = &args.madhab {
        settings.madhab = madhab.clone();
    }
    if let Some(lang) = &args.lang {
        settings.language = lang.clone();
    }
    if let Some(city) = &args.city {
        match utils::geocode_city(city, args.country.as_deref()) {
            Some((geo, tz)) => {
                settings.region = settings::Region {
                    country: geo.country,
                    city: geo.city,
                    district: geo.district,
                    lat: geo.lat,
                    lon: geo.lon,
                    timezone: tz.unwrap_or_else(|| settings.region.timezone.clone()),
                };
            }
            None => {
                eprintln!("City not found: {city}");
                std::process::exit(1);
            }
        }
    }
    if let Some(lat) = args.lat {
        settings.region.lat = lat;
    }
    if let Some(lon) = args.lon {
        settings.region.lon = lon;
    }
    if let Some(v) = &args.high_latitude_rule {
        settings.high_latitude_rule = v.clone();
    }
    if let Some(v) = &args.rounding {
        settings.rounding = v.clone();
    }
    if let Some(v) = &args.shafaq {
        settings.shafaq = v.clone();
    }
    if let Some(v) = &args.time_format {
        settings.time_format = v.clone();
    }
    if let Some(v) = &args.calendar {
        settings.calendar = v.clone();
    }
    if let Some(v) = &args.date_format {
        settings.date_format = v.clone();
    }
    if let Some(v) = &args.icon_style {
        settings.icon_style = v.clone();
    }
    if let Some(v) = args.indent {
        settings.indent = v as usize;
    }
    if let Some(v) = &args.prayers {
        settings.prayers = v.clone();
    }
    if let Some(v) = &args.output_dir {
        settings.output_dir = v.to_string_lossy().into_owned();
    }
    if let Some(v) = args.adjust_fajr {
        settings.adjustments.fajr = v;
    }
    if let Some(v) = args.adjust_sunrise {
        settings.adjustments.sunrise = v;
    }
    if let Some(v) = args.adjust_dhuhr {
        settings.adjustments.dhuhr = v;
    }
    if let Some(v) = args.adjust_asr {
        settings.adjustments.asr = v;
    }
    if let Some(v) = args.adjust_maghrib {
        settings.adjustments.maghrib = v;
    }
    if let Some(v) = args.adjust_isha {
        settings.adjustments.isha = v;
    }
    if let Some(v) = args.fajr_angle {
        settings.fajr_angle = v;
    }
    if let Some(v) = args.isha_angle {
        settings.isha_angle = v;
    }
    if let Some(v) = args.maghrib_angle {
        settings.maghrib_angle = v;
    }
    if let Some(v) = args.isha_interval {
        settings.isha_interval = v;
    }
    if let Err(e) = settings::validate(settings) {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

/// Drop `default_args` tokens for options that are also present on the
/// (merged) command line. Priority is CLI > default_args > settings
/// file; when saving, the effective value lands in the settings file,
/// so a stale default_args copy would otherwise re-override it on the
/// next run. Non-settings flags (e.g. `-t`) are left untouched.
fn prune_overridden_default_args(settings: &mut settings::Settings, before: &settings::Settings) {
    // Field -> flag names (`_` -> `-` covers most; extras are aliases/shorts).
    let extras = |key: &str| match key {
        "language" => vec!["lang", "l"],
        "method" => vec!["method", "m"],
        "timezone" => vec!["timezone", "z"],
        "madhab" => vec!["madhab", "M"],
        "icon_style" => vec!["icon-style", "icon"],
        "region" => vec!["lat", "lon", "city", "country", "timezone", "z"],
        "adjustments" => vec![
            "adjust-fajr",
            "adjust-sunrise",
            "adjust-dhuhr",
            "adjust-asr",
            "adjust-maghrib",
            "adjust-isha",
        ],
        _ => vec![],
    };
    let (old, new) = (
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(&*settings).unwrap(),
    );
    let mut overridden: Vec<String> = Vec::new();
    for (key, new_val) in new.as_object().unwrap() {
        if old.get(key) != Some(new_val) {
            overridden.push(key.replace('_', "-"));
            overridden.extend(extras(key).iter().map(|s| s.to_string()));
        }
    }
    if overridden.is_empty() {
        return;
    }
    let mut tokens = crate::completions::split_default_args(&settings.default_args)
        .into_iter()
        .peekable();
    let mut out = Vec::new();
    while let Some(tok) = tokens.next() {
        let long = tok
            .strip_prefix("--")
            .map(|n| n.split('=').next().unwrap().to_string());
        let short = tok
            .strip_prefix('-')
            .filter(|b| !long.is_some() && !b.is_empty());
        if long
            .as_deref()
            .is_some_and(|n| overridden.iter().any(|o| o == n))
        {
            if !tok.contains('=') {
                tokens.next();
            }
        } else if let Some(pos) = short.and_then(|b| {
            b.char_indices().find(|&(_, c)| {
                overridden
                    .iter()
                    .any(|o| o.len() == 1 && o.as_bytes()[0] == c as u8)
            })
        }) {
            if pos.0 > 0 {
                out.push(format!("-{}", &short.unwrap()[..pos.0]));
            }
            if pos.0 + pos.1.len_utf8() == short.unwrap().len() {
                tokens.next();
            }
        } else {
            out.push(tok);
        }
    }
    settings.default_args = out
        .iter()
        .map(|t| {
            if t.is_empty()
                || t.chars()
                    .any(|c| c.is_whitespace() || c == '"' || c == '\\')
            {
                format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\""))
            } else {
                t.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
}

fn save_or_show_cmd(
    args: &Args,
    settings: &mut settings::Settings,
    before: &settings::Settings,
    effective_path: &Option<PathBuf>,
) -> bool {
    if args.save_config || args.save_profile.is_some() {
        prune_overridden_default_args(settings, before);
    }
    if let Some(name) = &args.save_profile {
        let Some(path) = settings::profile_path(name) else {
            eprintln!("Invalid profile name: {name}");
            std::process::exit(2);
        };
        if settings::save_settings(settings, Some(&path)) {
            println!("Saved to {}", path.display());
            refresh_shell_completions();
            return true;
        }
        std::process::exit(1);
    }
    if args.save_config {
        if settings::save_settings(settings, effective_path.as_ref()) {
            println!(
                "Saved to {}",
                settings::get_settings_path(effective_path.as_ref()).display()
            );
            return true;
        }
        std::process::exit(1);
    }
    if args.show_config {
        println!("{}", serde_json::to_string_pretty(&settings).unwrap());
        return true;
    }
    false
}

fn resolve_range(args: &Args, settings: &settings::Settings) -> Option<DateRange> {
    let today = prayer::now_in(settings).date_naive();
    if args.from.is_some() || args.to.is_some() {
        let start = args.from.unwrap_or(today);
        let end = args.to.unwrap_or(start);
        if end < start || (end - start).num_days() + 1 > 366 {
            eprintln!("Invalid date range (max 366 days)");
            std::process::exit(2);
        }
        Some((start, end))
    } else {
        None
    }
}

fn print_qibla(settings: &settings::Settings, lang: &language::LangData) {
    let dir = salah::prelude::Qiblah::new(salah::prelude::Coordinates::new(
        settings.region.lat,
        settings.region.lon,
    ))
    .value();
    println!("{}", lang.fmt("messages.qibla", &[&format!("{dir:.2}")]));
}

/// Post-processing applied to text output only: tray icons, indent, ASCII.
fn finalize_text(
    text: String,
    settings: &settings::Settings,
    args: &Args,
    fmt: OutputFormat,
) -> String {
    let mut text = text;
    if fmt == OutputFormat::Text {
        text = utils::apply_icon_style(&text, &settings.icon_style);
        text = apply_indent(&text, settings.indent);
    }
    if args.ascii && fmt == OutputFormat::Text {
        text = ascii_filter(&text);
    }
    text
}

fn run_watch(
    args: &Args,
    settings: &settings::Settings,
    lang: &language::LangData,
    range: Option<DateRange>,
    formats: &[OutputFormat],
) {
    // Key listener (q/Esc/Ctrl+C/Enter exits): console reads are
    // blocking, so a thread forwards keys over a channel and the
    // loop below waits with a timeout. Skipped when not a TTY.
    let key_rx = if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        let (tx, rx) = std::sync::mpsc::channel::<console::Key>();
        std::thread::spawn(move || {
            let term = console::Term::stderr();
            while let Ok(key) = term.read_key() {
                if tx.send(key).is_err() {
                    break;
                }
            }
        });
        Some(rx)
    } else {
        None
    };
    'watch: loop {
        print!("\u{1b}[2J\u{1b}[H");
        for fmt in formats {
            let mut text = match render_for(settings, lang, args, range, *fmt, true) {
                Ok(t) => t,
                Err(e) => format!("Error calculating prayer times: {e}\n"),
            };
            text = finalize_text(text, settings, args, *fmt);
            print!("{text}");
        }
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
        let Some(rx) = &key_rx else {
            std::thread::sleep(std::time::Duration::from_secs(args.watch_interval));
            continue;
        };
        let deadline =
            std::time::Instant::now() + std::time::Duration::from_secs(args.watch_interval);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match rx.recv_timeout(remaining) {
                Ok(console::Key::Char('q'))
                | Ok(console::Key::Char('Q'))
                | Ok(console::Key::Escape)
                | Ok(console::Key::Char('\x03'))
                | Ok(console::Key::Char('\x04'))
                | Ok(console::Key::Enter) => break 'watch,
                Ok(_) => continue,
                Err(_) => break,
            }
        }
    }
}

fn run_once(
    args: &Args,
    settings: &settings::Settings,
    lang: &language::LangData,
    range: Option<DateRange>,
    formats: &[OutputFormat],
) {
    let color = args.output.is_none()
        && !args.save
        && !args.no_color
        && std::io::IsTerminal::is_terminal(&std::io::stdout());
    let mut rendered: Vec<(OutputFormat, String)> = Vec::new();
    for fmt in formats {
        match render_for(settings, lang, args, range, *fmt, color) {
            Ok(text) => {
                let text = finalize_text(text, settings, args, *fmt);
                rendered.push((*fmt, text));
            }
            Err(e) => {
                eprintln!("Error calculating prayer times: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.output.is_some() {
        if rendered.len() > 1 {
            eprintln!("Multiple formats require --save (one file per format)");
            std::process::exit(2);
        }
        emit(rendered.into_iter().next().unwrap().1, &args.output);
    } else if args.save {
        let dir = settings::resolved_output_dir(settings);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("Could not create output directory: {e}");
            std::process::exit(1);
        }
        let stamp = prayer::now_in(settings).format("%Y%m%d-%H%M%S");
        for (fmt, text) in &rendered {
            let path = dir.join(format!("adhan-cli-{stamp}.{}", extension(*fmt)));
            match std::fs::write(&path, text) {
                Ok(()) => println!("Saved to {}", path.display()),
                Err(e) => {
                    eprintln!("Could not write output file: {e}");
                    std::process::exit(1);
                }
            }
        }
    } else {
        for (i, (_, text)) in rendered.iter().enumerate() {
            if i > 0 {
                println!("\n---");
            }
            print!("{text}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_menu_inherits_presentation_overrides_only() {
        // File settings as loaded fresh for the menu.
        let mut target = settings::Settings {
            language: "en".into(),
            icon_style: "emoji".into(),
            method: "MWL".into(),
            ..Default::default()
        };
        // In-memory settings after CLI overrides.
        let mut source = target.clone();
        source.language = "bn".into();
        source.icon_style = "nerd".into();
        source.method = "ISNA".into();

        carry_presentation_overrides(&mut target, &source);

        assert_eq!(target.language, "bn");
        assert_eq!(target.icon_style, "nerd");
        // Non-presentation overrides must not leak into menu saves.
        assert_eq!(target.method, "MWL");
    }
}
