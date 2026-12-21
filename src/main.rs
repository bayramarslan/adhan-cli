mod app;
mod completions;
mod language;
mod menu;
mod output;
mod prayer;
mod settings;
mod update;
mod utils;

use clap::Parser;
use menu::OutputFormat;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "adhan-cli",
    about = "🕌 Adhan CLI - Prayer Times",
    args_override_self = true
)]
pub(crate) struct Args {
    /// Open the settings menu
    #[arg(short, long)]
    pub(crate) config: bool,
    /// Show all prayer times
    #[arg(short, long, alias = "list")]
    pub(crate) times: bool,
    /// Use a different settings file
    #[arg(long, value_name = "FILE", value_hint = clap::builder::ValueHint::FilePath)]
    pub(crate) config_file: Option<PathBuf>,
    /// Override latitude for this run (not saved)
    #[arg(long, value_name = "LAT", allow_negative_numbers = true)]
    pub(crate) lat: Option<f64>,
    /// Override longitude for this run (not saved)
    #[arg(long, value_name = "LON", allow_negative_numbers = true)]
    pub(crate) lon: Option<f64>,
    /// Override calculation method for this run (not saved)
    #[arg(short = 'm', long, value_name = "METHOD")]
    pub(crate) method: Option<String>,
    /// Override timezone (IANA name) for this run (not saved)
    #[arg(short = 'z', long, value_name = "TZ")]
    pub(crate) timezone: Option<String>,
    /// Override madhab (SHAFI/HANAFI) for this run (not saved)
    #[arg(short = 'M', long, value_name = "MADHAB")]
    pub(crate) madhab: Option<String>,
    /// Override language for this run (not saved)
    #[arg(short = 'l', long, value_name = "LANG")]
    pub(crate) lang: Option<String>,
    /// Show a table of the next N days (1-366)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=366), conflicts_with_all = ["from", "to"])]
    pub(crate) days: Option<u32>,
    /// Range start date (YYYY-MM-DD, inclusive), for --days style tables
    #[arg(long, value_name = "DATE")]
    pub(crate) from: Option<chrono::NaiveDate>,
    /// Range end date (YYYY-MM-DD, inclusive)
    #[arg(long, value_name = "DATE")]
    pub(crate) to: Option<chrono::NaiveDate>,
    /// Output format(s), comma-separated or repeated (text/json/csv/ics)
    #[arg(
        long = "format",
        value_name = "FORMAT",
        value_enum,
        value_delimiter = ','
    )]
    pub(crate) format: Vec<OutputFormat>,
    /// Override high latitude rule for this run (not saved)
    #[arg(long, value_name = "RULE")]
    pub(crate) high_latitude_rule: Option<String>,
    /// Override rounding (preset/nearest/up) for this run (not saved)
    #[arg(long, value_name = "ROUNDING")]
    pub(crate) rounding: Option<String>,
    /// Override shafaq (general/ahmer/abyad) for this run (not saved)
    #[arg(long, value_name = "SHAFAQ")]
    pub(crate) shafaq: Option<String>,
    /// Override time format (24h/12h) for this run (not saved)
    #[arg(long, value_name = "FMT")]
    pub(crate) time_format: Option<String>,
    /// Override calendar (gregorian/hijri/hijri_tabular) for this run (not saved)
    #[arg(long, value_name = "CAL")]
    pub(crate) calendar: Option<String>,
    /// Override date format (short/unpadded/long/long_abbrev/iso) for this run (not saved)
    #[arg(long, value_name = "FMT")]
    pub(crate) date_format: Option<String>,
    /// Override icon style (emoji/nerd/none) for this run (not saved)
    #[arg(long, visible_alias = "icon", value_name = "STYLE")]
    pub(crate) icon_style: Option<String>,
    /// Leading spaces before every output line (0-40, not saved;
    /// invalid or negative values count as 0)
    #[arg(long, value_name = "N", value_parser = crate::output::parse_indent, allow_negative_numbers = true)]
    pub(crate) indent: Option<u32>,
    /// Override tracked prayers (comma-separated keys) for this run (not saved)
    #[arg(long, value_name = "LIST")]
    pub(crate) prayers: Option<String>,
    /// Override output directory for --save (not saved)
    #[arg(long, value_name = "DIR", value_hint = clap::builder::ValueHint::DirPath)]
    pub(crate) output_dir: Option<PathBuf>,
    /// Prayer adjustments in minutes (not saved)
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    pub(crate) adjust_fajr: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    pub(crate) adjust_sunrise: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    pub(crate) adjust_dhuhr: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    pub(crate) adjust_asr: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    pub(crate) adjust_maghrib: Option<i64>,
    #[arg(long, value_name = "MIN", allow_negative_numbers = true)]
    pub(crate) adjust_isha: Option<i64>,
    /// Custom angles for the OTHER method (not saved)
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    pub(crate) fajr_angle: Option<f64>,
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    pub(crate) isha_angle: Option<f64>,
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    pub(crate) maghrib_angle: Option<f64>,
    /// Custom Isha interval in minutes for the OTHER method (not saved)
    #[arg(long, value_name = "MIN")]
    pub(crate) isha_interval: Option<i64>,
    /// Print Qibla direction in degrees for the location and exit
    #[arg(short = 'q', long)]
    pub(crate) qibla: bool,
    /// List calculation methods and exit
    #[arg(long)]
    pub(crate) methods: bool,
    /// Check for a newer release and exit
    #[arg(long = "check-update")]
    pub(crate) check_update: bool,
    /// Check for a newer release and apply it, then exit
    #[arg(short = 'u', long)]
    pub(crate) update: bool,
    /// Load a named profile (profiles/<NAME>.json) for this run
    #[arg(
        long,
        visible_alias = "profile",
        value_name = "NAME",
        conflicts_with = "config_file"
    )]
    pub(crate) load: Option<String>,
    /// Save the effective settings as a named profile and exit
    #[arg(
        long = "save-profile",
        value_name = "NAME",
        conflicts_with = "save_config"
    )]
    pub(crate) save_profile: Option<String>,
    /// List named profiles and exit
    #[arg(long = "list-profiles")]
    pub(crate) list_profiles: bool,
    /// Delete a named profile and exit
    #[arg(long = "delete-profile", value_name = "NAME")]
    pub(crate) delete_profile: Option<String>,
    /// Make a named profile the default settings (symlink, else copy) and exit
    #[arg(long = "set-default-profile", value_name = "NAME", conflicts_with_all = ["load", "config_file"])]
    pub(crate) set_default_profile: Option<String>,
    /// Print effective settings as JSON and exit
    #[arg(long)]
    pub(crate) show_config: bool,
    /// Write the effective settings (overrides included) to the config file and exit
    #[arg(long, visible_alias = "write")]
    pub(crate) save_config: bool,
    /// Print the settings file path and exit
    #[arg(long)]
    pub(crate) config_path: bool,
    /// Print the profiles directory path and exit
    #[arg(long = "profiles-path")]
    pub(crate) profiles_path: bool,
    /// Geocode a city name for this run, e.g. --city London --country UK
    #[arg(long, value_name = "CITY")]
    pub(crate) city: Option<String>,
    /// Country filter for --city (ISO code or English name)
    #[arg(long, value_name = "COUNTRY")]
    pub(crate) country: Option<String>,
    /// Disable colored output
    #[arg(long)]
    pub(crate) no_color: bool,
    /// Strip emojis/symbols from text output
    #[arg(long)]
    pub(crate) ascii: bool,
    /// Save output to the configured output directory with an auto-generated filename
    #[arg(long)]
    pub(crate) save: bool,
    /// Watch mode: re-render periodically (cannot be combined with --output/--save)
    #[arg(short = 'w', long)]
    pub(crate) watch: bool,
    /// Watch refresh interval in seconds (1-3600)
    #[arg(long, value_name = "SECS", default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=3600))]
    pub(crate) watch_interval: u64,
    /// Save the output to a file instead of printing it
    #[arg(long, value_name = "FILE", value_hint = clap::builder::ValueHint::FilePath)]
    pub(crate) output: Option<PathBuf>,
    /// Print shell completion script to stdout and exit
    #[arg(long, value_name = "SHELL")]
    pub(crate) completion: Option<clap_complete::Shell>,
    /// Print version and exit
    #[arg(short = 'v', long = "version")]
    pub(crate) version: bool,
}

fn main() {
    app::run();
}
