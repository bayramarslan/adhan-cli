mod language;
mod menu;
mod prayer;
mod settings;
mod update;
mod utils;

use clap::Parser;
use menu::{
    OutputFormat, build_table, build_table_range, config_menu, render_next_prayer,
    render_prayer_times,
};
use settings::{get_settings_path, load_settings};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "adhan-cli",
    about = "🕌 Adhan CLI - Prayer Times",
    args_override_self = true
)]
struct Args {
    /// Open the settings menu
    #[arg(short, long)]
    config: bool,
    /// Show all prayer times
    #[arg(short, long, alias = "list")]
    times: bool,
    /// Use a different settings file
    #[arg(long, value_name = "FILE", value_hint = clap::builder::ValueHint::FilePath)]
    config_file: Option<PathBuf>,
    /// Override latitude for this run (not saved)
    #[arg(long, value_name = "LAT", allow_negative_numbers = true)]
    lat: Option<f64>,
    /// Override longitude for this run (not saved)
    #[arg(long, value_name = "LON", allow_negative_numbers = true)]
    lon: Option<f64>,
    /// Override calculation method for this run (not saved)
    #[arg(short = 'm', long, value_name = "METHOD")]
    method: Option<String>,
    /// Override timezone (IANA name) for this run (not saved)
    #[arg(short = 'z', long, value_name = "TZ")]
    timezone: Option<String>,
    /// Override madhab (SHAFI/HANAFI) for this run (not saved)
    #[arg(short = 'M', long, value_name = "MADHAB")]
    madhab: Option<String>,
    /// Override language for this run (not saved)
    #[arg(short = 'l', long, value_name = "LANG")]
    lang: Option<String>,
    /// Show a table of the next N days (1-366)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=366), conflicts_with_all = ["from", "to"])]
    days: Option<u32>,
    /// Range start date (YYYY-MM-DD, inclusive), for --days style tables
    #[arg(long, value_name = "DATE")]
    from: Option<chrono::NaiveDate>,
    /// Range end date (YYYY-MM-DD, inclusive)
    #[arg(long, value_name = "DATE")]
    to: Option<chrono::NaiveDate>,
    /// Output format(s), comma-separated or repeated (text/json/csv/ics)
    #[arg(
        long = "format",
        value_name = "FORMAT",
        value_enum,
        value_delimiter = ','
    )]
    format: Vec<OutputFormat>,
    /// Override high latitude rule for this run (not saved)
    #[arg(long, value_name = "RULE")]
    high_latitude_rule: Option<String>,
    /// Override rounding (preset/nearest/up) for this run (not saved)
    #[arg(long, value_name = "ROUNDING")]
    rounding: Option<String>,
    /// Override shafaq (general/ahmer/abyad) for this run (not saved)
    #[arg(long, value_name = "SHAFAQ")]
    shafaq: Option<String>,
    /// Override time format (24h/12h) for this run (not saved)
    #[arg(long, value_name = "FMT")]
    time_format: Option<String>,
    /// Override calendar (gregorian/hijri/hijri_tabular) for this run (not saved)
    #[arg(long, value_name = "CAL")]
    calendar: Option<String>,
    /// Override date format (short/unpadded/long/long_abbrev/iso) for this run (not saved)
    #[arg(long, value_name = "FMT")]
    date_format: Option<String>,
    /// Override icon style (emoji/nerd/none) for this run (not saved)
    #[arg(long, value_name = "STYLE")]
    icon_style: Option<String>,
    /// Leading spaces before every output line (0-40, not saved;
    /// invalid or negative values count as 0)
    #[arg(long, value_name = "N", value_parser = parse_indent, allow_negative_numbers = true)]
    indent: Option<u32>,
    /// Override tracked prayers (comma-separated keys) for this run (not saved)
    #[arg(long, value_name = "LIST")]
    prayers: Option<String>,
    /// Override output directory for --save (not saved)
    #[arg(long, value_name = "DIR", value_hint = clap::builder::ValueHint::DirPath)]
    output_dir: Option<PathBuf>,
    /// Prayer adjustments in minutes (not saved)
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    adjust_fajr: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    adjust_sunrise: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    adjust_dhuhr: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    adjust_asr: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    adjust_maghrib: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    adjust_isha: Option<i64>,
    /// Custom angles for the OTHER method (not saved)
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    fajr_angle: Option<f64>,
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    isha_angle: Option<f64>,
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    maghrib_angle: Option<f64>,
    /// Custom Isha interval in minutes for the OTHER method (not saved)
    #[arg(long, value_name = "MIN")]
    isha_interval: Option<i64>,
    /// Print Qibla direction in degrees for the location and exit
    #[arg(short = 'q', long)]
    qibla: bool,
    /// List calculation methods and exit
    #[arg(long)]
    methods: bool,
    /// Check for a newer release and exit
    #[arg(long = "check-update")]
    check_update: bool,
    /// Check for a newer release and apply it, then exit
    #[arg(short = 'u', long)]
    update: bool,
    /// Load a named profile (profiles/<NAME>.json) for this run
    #[arg(
        long,
        visible_alias = "profile",
        value_name = "NAME",
        conflicts_with = "config_file"
    )]
    load: Option<String>,
    /// Save the effective settings as a named profile and exit
    #[arg(
        long = "save-profile",
        value_name = "NAME",
        conflicts_with = "save_config"
    )]
    save_profile: Option<String>,
    /// List named profiles and exit
    #[arg(long = "list-profiles")]
    list_profiles: bool,
    /// Delete a named profile and exit
    #[arg(long = "delete-profile", value_name = "NAME")]
    delete_profile: Option<String>,
    /// Make a named profile the default settings (symlink, else copy) and exit
    #[arg(long = "set-default-profile", value_name = "NAME", conflicts_with_all = ["load", "config_file"])]
    set_default_profile: Option<String>,
    /// Print effective settings as JSON and exit
    #[arg(long)]
    show_config: bool,
    /// Write the effective settings (overrides included) to the config file and exit
    #[arg(long, visible_alias = "write")]
    save_config: bool,
    /// Print the settings file path and exit
    #[arg(long)]
    config_path: bool,
    /// Print the profiles directory path and exit
    #[arg(long = "profiles-path")]
    profiles_path: bool,
    /// Geocode a city name for this run, e.g. --city London --country UK
    #[arg(long, value_name = "CITY")]
    city: Option<String>,
    /// Country filter for --city (ISO code or English name)
    #[arg(long, value_name = "COUNTRY")]
    country: Option<String>,
    /// Disable colored output
    #[arg(long)]
    no_color: bool,
    /// Strip emojis/symbols from text output
    #[arg(long)]
    ascii: bool,
    /// Save output to the configured output directory with an auto-generated filename
    #[arg(long)]
    save: bool,
    /// Watch mode: re-render periodically (cannot be combined with --output/--save)
    #[arg(short = 'w', long)]
    watch: bool,
    /// Watch refresh interval in seconds (1-3600)
    #[arg(long, value_name = "SECS", default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=3600))]
    watch_interval: u64,
    /// Save the output to a file instead of printing it
    #[arg(long, value_name = "FILE", value_hint = clap::builder::ValueHint::FilePath)]
    output: Option<PathBuf>,
    /// Print shell completion script to stdout and exit
    #[arg(long, value_name = "SHELL")]
    completion: Option<clap_complete::Shell>,
    /// Print version and exit
    #[arg(short = 'v', long = "version")]
    version: bool,
}

/// Print `text`, or write it to `path` (creating parent directories).
fn emit(text: String, output: &Option<PathBuf>) {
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
fn render_for(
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
fn parse_indent(v: &str) -> Result<u32, String> {
    Ok(v.trim().parse::<i64>().map_or(0, |n| n.clamp(0, 40) as u32))
}

/// Prefix every non-empty line with `indent` spaces.
fn apply_indent(text: &str, indent: usize) -> String {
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

fn ascii_filter(text: &str) -> String {
    text.chars()
        .filter(|c| {
            let u = *c as u32;
            !(0x1f000..=0x1faff).contains(&u) && !(0x2000..=0x2bff).contains(&u) && *c != '\u{fe0f}'
        })
        .collect()
}

fn extension(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Text => "txt",
        OutputFormat::Json => "json",
        OutputFormat::Csv => "csv",
        OutputFormat::Ics => "ics",
    }
}

/// Completion command with concrete value lists (method/madhab/
/// lang/timezone/profile names) instead of free text.
fn completion_command() -> clap::Command {
    // Attach concrete value lists so shells can complete them
    // (method/madhab/lang/timezone names) instead of free text.
    use clap::builder::PossibleValuesParser;
    static LANG_CODES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        language::get_available_languages()
            .into_iter()
            .map(|(code, _)| code)
            .collect()
    });
    static TIMEZONES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        chrono_tz::TZ_VARIANTS
            .iter()
            .map(|tz| tz.to_string())
            .collect()
    });
    static PROFILES: std::sync::LazyLock<Vec<String>> =
        std::sync::LazyLock::new(settings::list_profiles);
    let lang_values: Vec<&'static str> = LANG_CODES.iter().map(String::as_str).collect();
    let timezone_values: Vec<&'static str> = TIMEZONES.iter().map(String::as_str).collect();
    let profile_values: Vec<&'static str> = PROFILES.iter().map(String::as_str).collect();
    <Args as clap::CommandFactory>::command()
        .mut_arg("load", |a| {
            a.value_parser(PossibleValuesParser::new(profile_values.clone()))
        })
        .mut_arg("delete_profile", |a| {
            a.value_parser(PossibleValuesParser::new(profile_values))
        })
        .mut_arg("method", |a| {
            a.value_parser(PossibleValuesParser::new(
                prayer::METHODS.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            ))
        })
        .mut_arg("madhab", |a| {
            a.value_parser(PossibleValuesParser::new(
                prayer::MADHABS.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            ))
        })
        .mut_arg("lang", |a| {
            a.value_parser(PossibleValuesParser::new(lang_values))
        })
        .mut_arg("icon_style", |a| {
            a.value_parser(PossibleValuesParser::new(["emoji", "nerd", "none"]))
        })
        .mut_arg("high_latitude_rule", |a| {
            a.value_parser(PossibleValuesParser::new(
                prayer::HIGH_LATITUDE_RULES
                    .iter()
                    .map(|(n, _)| *n)
                    .collect::<Vec<_>>(),
            ))
        })
        .mut_arg("rounding", |a| {
            a.value_parser(PossibleValuesParser::new(prayer::ROUNDING_NAMES))
        })
        .mut_arg("shafaq", |a| {
            a.value_parser(PossibleValuesParser::new(["general", "ahmer", "abyad"]))
        })
        .mut_arg("time_format", |a| {
            a.value_parser(PossibleValuesParser::new(["24h", "12h"]))
        })
        .mut_arg("calendar", |a| {
            a.value_parser(PossibleValuesParser::new([
                "gregorian",
                "hijri",
                "hijri_tabular",
            ]))
        })
        .mut_arg("date_format", |a| {
            a.value_parser(PossibleValuesParser::new([
                "short",
                "unpadded",
                "long",
                "long_abbrev",
                "iso",
            ]))
        })
        .mut_arg("prayers", |a| {
            a.value_parser(PossibleValuesParser::new(prayer::ALL_PRAYER_KEYS))
        })
        .mut_arg("timezone", |a| {
            a.value_parser(PossibleValuesParser::new(timezone_values))
        })
}

/// Regenerate the installed shell completion files (same paths as
/// install.sh) so profile completion stays fresh after a profile
/// is saved or deleted. Best-effort: failures are ignored.
fn refresh_shell_completions() {
    let shell_name = std::env::var("SHELL").unwrap_or_default();
    let shell_base = shell_name.rsplit('/').next().unwrap_or("");
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let Some(home) = home else { return };
    let (shell, paths): (clap_complete::Shell, Vec<std::path::PathBuf>) = match shell_base {
        "bash" => {
            let base = std::env::var_os("XDG_DATA_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".local/share"));
            (
                clap_complete::Shell::Bash,
                vec![base.join("bash-completion/completions/adhan-cli")],
            )
        }
        "zsh" => {
            let mut v = vec![home.join(".zsh/completions/_adhan-cli")];
            let omz = home.join(".oh-my-zsh");
            if omz.is_dir() {
                let _ = std::fs::create_dir_all(omz.join("custom/completions"));
                v.push(omz.join("custom/completions/_adhan-cli"));
            }
            (clap_complete::Shell::Zsh, v)
        }
        "fish" => {
            let base = std::env::var_os("XDG_CONFIG_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            (
                clap_complete::Shell::Fish,
                vec![base.join("fish/completions/adhan-cli.fish")],
            )
        }
        _ => return,
    };
    let _ = paths.iter().all(|path| {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::File::create(path) {
            Ok(mut file) => {
                let mut cmd = completion_command();
                clap_complete::generate(shell, &mut cmd, "adhan-cli", &mut file);
                true
            }
            Err(_) => false,
        }
    });
    if shell_base == "zsh" {
        // Drop compinit dumps so the new completion is picked up.
        if let Ok(entries) = std::fs::read_dir(&home) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with(".zcompdump") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// Prepend the settings file's `default_args` tokens to the real
/// command line (later user arguments win via `args_override_self`).
/// The settings file is located honoring `--config-file` in the
/// actual arguments; unreadable/missing files mean no defaults.
fn argv_with_defaults() -> Vec<String> {
    let args: Vec<String> = std::env::args().collect();
    let mut config_file: Option<PathBuf> = None;
    let mut it = args.iter().skip(1).peekable();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--config-file=") {
            config_file = Some(PathBuf::from(v));
        } else if a == "--config-file" {
            config_file = it.next().map(PathBuf::from);
        }
    }
    let text = std::fs::read_to_string(settings::get_settings_path(config_file.as_ref()))
        .unwrap_or_default();
    let defaults = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("default_args")
                .and_then(|d| d.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    let tokens: Vec<String> = defaults.split_whitespace().map(str::to_string).collect();
    if tokens.is_empty() || args.is_empty() {
        return args;
    }
    let mut out = Vec::with_capacity(args.len() + tokens.len());
    out.push(args[0].clone());
    out.extend(tokens);
    out.extend(args.into_iter().skip(1));
    out
}

fn main() {
    let args = Args::try_parse_from(argv_with_defaults()).unwrap_or_else(|e| e.exit());
    if args.no_color {
        console::set_colors_enabled(false);
    }
    if args.version {
        println!("adhan-cli {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.methods {
        for (name, _) in prayer::METHODS {
            println!("{name}");
        }
        return;
    }
    if args.list_profiles {
        let names = settings::list_profiles();
        if names.is_empty() {
            eprintln!("No profiles in {}", settings::profiles_dir().display());
        }
        for name in names {
            println!("{name}");
        }
        return;
    }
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
        return;
    }
    // --load resolves to profiles/<name>.json; anything else keeps
    // the existing --config-file/env/default resolution.
    let effective_path: Option<PathBuf> = if let Some(name) = &args.load {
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
    };
    if args.config_path {
        println!("{}", get_settings_path(effective_path.as_ref()).display());
        return;
    }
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
            return;
        }
        if target.exists() || target.symlink_metadata().is_ok() {
            let backup = target.with_extension("json.bak");
            let _ = std::fs::copy(&target, &backup);
            let _ = std::fs::remove_file(&target);
        }
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&canonical_profile, &target).is_ok();
        #[cfg(not(unix))]
        let linked = false;
        if linked {
            println!(
                "Default settings now point to {}",
                canonical_profile.display()
            );
        } else {
            match std::fs::copy(&canonical_profile, &target) {
                Ok(_) => println!(
                    "Copied {name} to {} as the default settings",
                    target.display()
                ),
                Err(e) => {
                    eprintln!("Could not set default profile: {e}");
                    std::process::exit(1);
                }
            }
        }
        return;
    }
    if args.profiles_path {
        println!("{}", settings::profiles_dir().display());
        return;
    }
    if let Some(shell) = args.completion {
        let mut cmd = completion_command();
        clap_complete::generate(shell, &mut cmd, "adhan-cli", &mut std::io::stdout());
        return;
    }
    let mut settings = load_settings(effective_path.as_ref());
    settings::ensure_icons_file();
    // One-off overrides: applied in memory only, never saved.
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
    if let Err(e) = settings::validate(&settings) {
        eprintln!("{e}");
        std::process::exit(2);
    }
    if let Some(name) = &args.save_profile {
        let Some(path) = settings::profile_path(name) else {
            eprintln!("Invalid profile name: {name}");
            std::process::exit(2);
        };
        if settings::save_settings(&settings, Some(&path)) {
            println!("Saved to {}", path.display());
            refresh_shell_completions();
            return;
        }
        std::process::exit(1);
    }
    if args.save_config {
        if settings::save_settings(&settings, effective_path.as_ref()) {
            println!(
                "Saved to {}",
                settings::get_settings_path(effective_path.as_ref()).display()
            );
            return;
        }
        std::process::exit(1);
    }
    if args.show_config {
        println!("{}", serde_json::to_string_pretty(&settings).unwrap());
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

    // Resolve the requested date range (from/to) if any.
    let today = prayer::now_in(&settings).date_naive();
    let range: Option<(chrono::NaiveDate, chrono::NaiveDate)> =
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
        };

    let formats: Vec<OutputFormat> = if args.format.is_empty() {
        vec![OutputFormat::Text]
    } else {
        args.format.clone()
    };

    if args.qibla {
        let dir = salah::prelude::Qiblah::new(salah::prelude::Coordinates::new(
            settings.region.lat,
            settings.region.lon,
        ))
        .value();
        println!("{}", lang.fmt("messages.qibla", &[&format!("{dir:.2}")]));
        return;
    }
    if args.config {
        config_menu(&mut settings);
    } else if args.watch {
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
            for fmt in &formats {
                let mut text = match render_for(&settings, &lang, &args, range, *fmt, true) {
                    Ok(t) => t,
                    Err(e) => format!("Error calculating prayer times: {e}\n"),
                };
                if *fmt == OutputFormat::Text {
                    text = utils::apply_icon_style(&text, &settings.icon_style);
                    text = apply_indent(&text, settings.indent);
                }
                if args.ascii && *fmt == OutputFormat::Text {
                    text = ascii_filter(&text);
                }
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
    } else {
        let color = args.output.is_none()
            && !args.save
            && !args.no_color
            && std::io::IsTerminal::is_terminal(&std::io::stdout());
        let mut rendered: Vec<(OutputFormat, String)> = Vec::new();
        for fmt in &formats {
            match render_for(&settings, &lang, &args, range, *fmt, color) {
                Ok(mut text) => {
                    if *fmt == OutputFormat::Text {
                        text = utils::apply_icon_style(&text, &settings.icon_style);
                        text = apply_indent(&text, settings.indent);
                    }
                    if args.ascii && *fmt == OutputFormat::Text {
                        text = ascii_filter(&text);
                    }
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
            let dir = settings::resolved_output_dir(&settings);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("Could not create output directory: {e}");
                std::process::exit(1);
            }
            let stamp = prayer::now_in(&settings).format("%Y%m%d-%H%M%S");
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
}

#[cfg(test)]
mod ascii_tests {
    use super::*;
    #[test]
    fn ascii_filter_strips_symbols_keeps_text() {
        assert_eq!(ascii_filter("🌇 Akşam ◀ ⏰️ 17:43"), " Akşam   17:43");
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
