mod language;
mod menu;
mod prayer;
mod settings;
mod utils;

use clap::Parser;
use language::load_language;
use menu::{build_table, config_menu, render_prayer_times, show_next_prayer};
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
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=366))]
    days: Option<u32>,
    /// Save the --times/--days output to a file instead of printing it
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
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    eprintln!("Could not create output directory: {e}");
                    std::process::exit(1);
                }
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

fn main() {
    let args = Args::parse();
    if args.version {
        println!("adhan-cli {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(shell) = args.completion {
        // Attach concrete value lists so shells can complete them
        // (method/madhab/lang/timezone names) instead of free text.
        use clap::builder::PossibleValuesParser;
        let lang_codes: Vec<String> = language::get_available_languages()
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        let timezones: Vec<String> = chrono_tz::TZ_VARIANTS
            .iter()
            .map(|tz| tz.to_string())
            .collect();
        let mut cmd = <Args as clap::CommandFactory>::command()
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
                a.value_parser(PossibleValuesParser::new(
                    lang_codes
                        .into_iter()
                        .map(|s| &*Box::leak(s.into_boxed_str()))
                        .collect::<Vec<_>>(),
                ))
            })
            .mut_arg("timezone", |a| {
                a.value_parser(PossibleValuesParser::new(
                    timezones
                        .into_iter()
                        .map(|s| &*Box::leak(s.into_boxed_str()))
                        .collect::<Vec<_>>(),
                ))
            });
        clap_complete::generate(shell, &mut cmd, "adhan-cli", &mut std::io::stdout());
        return;
    }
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
    } else if let Some(days) = args.days.filter(|d| *d > 1) {
        match build_table(&settings, &lang, days) {
            Ok(text) => emit(text, &args.output),
            Err(e) => {
                eprintln!("Error calculating prayer times: {e}");
                std::process::exit(1);
            }
        }
    } else if args.times {
        let color = args.output.is_none() && std::io::IsTerminal::is_terminal(&std::io::stdout());
        emit(render_prayer_times(&settings, &lang, color), &args.output);
    } else {
        show_next_prayer(&settings, &lang);
    }
}
