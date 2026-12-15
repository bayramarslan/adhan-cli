mod language;
mod menu;
mod prayer;
mod settings;
mod utils;

use clap::Parser;
use language::load_language;
use menu::{config_menu, show_next_prayer, show_prayer_times};
use settings::load_settings;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "adhan-cli", about = "🕌 Adhan CLI - Prayer Times")]
struct Args {
    /// Open the settings menu
    #[arg(short, long)]
    config: bool,
    /// Show all prayer times
    #[arg(short, long, alias = "list")]
    times: bool,
    /// Use a different settings file
    #[arg(long, value_name = "FILE")]
    config_file: Option<PathBuf>,
    /// Override latitude for this run (not saved)
    #[arg(long, value_name = "LAT", allow_negative_numbers = true)]
    lat: Option<f64>,
    /// Override longitude for this run (not saved)
    #[arg(long, value_name = "LON", allow_negative_numbers = true)]
    lon: Option<f64>,
    /// Override calculation method for this run (not saved)
    #[arg(long, value_name = "METHOD")]
    method: Option<String>,
    /// Override timezone (IANA name) for this run (not saved)
    #[arg(long, value_name = "TZ")]
    timezone: Option<String>,
    /// Override madhab (SHAFI/HANAFI) for this run (not saved)
    #[arg(long, value_name = "MADHAB")]
    madhab: Option<String>,
    /// Override language for this run (not saved)
    #[arg(long, value_name = "LANG")]
    lang: Option<String>,
}

fn main() {
    let args = Args::parse();
    let mut settings = load_settings(args.config_file.as_ref());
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
    if let Err(e) = settings::validate(&settings) {
        eprintln!("{e}");
        std::process::exit(2);
    }
    let lang = match load_language(&settings.language) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    if args.config {
        config_menu(&mut settings);
    } else if args.times {
        show_prayer_times(&settings, &lang);
    } else {
        show_next_prayer(&settings, &lang);
    }
}
