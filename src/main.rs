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
}

fn main() {
    let args = Args::parse();
    let mut settings = load_settings(args.config_file.as_ref());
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
