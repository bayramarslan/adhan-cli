# Adhan CLI

🕌 Prayer times in your terminal, written in Rust.
Calculations use the [salah](https://github.com/insha/salah) crate,
a Rust port of [Adhan](https://github.com/batoulapps/Adhan) by Batoul Apps.

[![CI](https://github.com/bayramarslan/adhan-cli/actions/workflows/ci.yml/badge.svg)](https://github.com/bayramarslan/adhan-cli/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/bayramarslan/adhan-cli)](https://github.com/bayramarslan/adhan-cli/releases)

## Prerequisites

Rust is required. The recommended way to install it is
[rustup](https://rustup.rs/) (Linux/macOS — on Windows, download
`rustup-init.exe` from the same site):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

…or download the installer for your platform from
[rust-lang.org/tools/install](https://www.rust-lang.org/tools/install).

Restart your shell (or run `source ~/.cargo/env`), then verify:

```bash
rustc --version
cargo --version
```

On Debian/Ubuntu you can alternatively use the distribution packages
`sudo apt install cargo rustc`, though rustup is recommended since it
provides a current stable toolchain.

On Windows, use Git Bash or MSYS2 to run `build.sh`/`run.sh` — the
scripts detect the platform (`uname`) and pick `adhan-cli.exe`
automatically. Settings are stored under `%APPDATA%\adhan-cli\`;
on macOS under `~/Library/Application Support/adhan-cli/`.

## Build & run

```bash
git clone https://github.com/bayramarslan/adhan-cli.git
cd adhan-cli
```

```bash
./build.sh            # cargo build --release
./build.sh -t         # run the test suite (cargo test --release)
./run.sh              # run target/release/adhan-cli (builds it first if missing)
./run.sh -t           # show today's prayer times
```

## Usage

Run `adhan-cli --help` for the complete, always up-to-date flag list.
The most useful ones:

**Viewing**
- `-t`/`--times` — all prayer times today (next prayer only by default)
- `-w`/`--watch` — re-render every `--watch-interval` seconds (default 30)
- `--days N`, `--from`/`--to` — multi-day tables
- `--format text|json|csv|ics`, `--output FILE`, `--save`, `--no-color`, `--ascii`

**One-off overrides (never saved unless `--save-config`)**
- `--lat`, `--lon`, `--city`, `--country`, `--timezone`
- `-m`/`--method`, `-M`/`--madhab`, `--high-latitude-rule`, `--rounding`, `--shafaq`
- `--time-format`, `--calendar`, `--date-format`, `--prayers`, `--icon-style`
- `--adjust-fajr`, `--adjust-sunrise`, `--adjust-dhuhr`, `--adjust-asr`, `--adjust-maghrib`, `--adjust-isha`, `--fajr-angle`, `--isha-angle`, `--maghrib-angle`, `--isha-interval`

**Settings files and profiles**
- `-c`/`--config` — interactive settings menu
- `--config-file FILE`, `--config-path`, `--show-config`, `--save-config`
- `--load`/`--profile NAME`, `--save-profile NAME`, `--list-profiles`, `--delete-profile NAME`, `--set-default-profile NAME`, `--profiles-path`

**Info and maintenance**
- `-q`/`--qibla`, `--methods`, `--completion SHELL`
- `--check-update`, `-u`/`--update`, `-v`/`--version`

```bash
adhan-cli -t
adhan-cli --city London --country UK -t --format json
adhan-cli --load ev -w --watch-interval 60
adhan-cli --lat 41.0 --lon 29.0 --adjust-fajr 5 --save-profile home
```

- `adhan-cli` — next prayer and remaining time
- `adhan-cli -t` (`--times`, `--list`) — all prayer times for today
- `adhan-cli -c` (`--config`) — interactive settings menu, in order:
  language (22 translations, searchable), region (manual
  country/city/district picker via lokasyon.vercel.app, IP-based
  detection, or manual coordinates with reverse geocoding),
  timezone (auto sync via API or
  manual selection from the built-in IANA list), calculation
  method, madhab (Shafi/Hanafi), high-latitude rule, rounding,
  prayer adjustments, custom angles (Other method), tracked
  prayers, 12h/24h time format, and combined
  Date/Calendar (Gregorian, Hijri Umm al-Qura or Hijri Tabular;
  short/unpadded/long/long-abbrev/iso formats). After a manual
  region change the timezone is updated only when the system
  `zone.tab` resolves the new zone confidently; otherwise run
  **Timezone → Auto Sync** (or Manual Select) to update it.
- `--lat/--lon/--method/--timezone/--madhab/--lang` — one-off
  overrides for a single run; the settings file is not modified.
- `--days N` — table of the next N days (prayers + date), e.g.
  `adhan-cli --days 30` or `--days 90`.
- `--from <YYYY-MM-DD>` / `--to <YYYY-MM-DD>` — table for a date
  range (max 366 days; conflicts with `--days`).
- `--format text|json|csv` — machine-readable output for the
  default, `--times` and `--days` views (24h times, ISO dates).
- `-w/--watch` — keep re-rendering the selected view every
  `--watch-interval` seconds (default 30; q, Esc, Enter or Ctrl+C exits).
- `--output <FILE>` — write the output to a file
  (e.g. `~/Documents/vakitler.txt`) instead of printing it.
- `--save` — write one file per selected format into the output
  directory (configurable; default `~/Documents`) with an
  auto-generated timestamped filename, and print each saved path.
- `-q/--qibla` — print the Qibla direction in degrees.
- `--methods`, `--show-config`, `--config-path` — list methods,
  print effective settings, or print the settings file path.
- `--show-config` — print the effective settings as JSON
- `--check-update`, `-u/--update` — check GitHub's latest release now
  (and apply it). Automatic checks follow the `update_check` setting
  (`off`/`hourly`/`daily`/`weekly`/`monthly`, default daily); the last
  check time, snooze and skipped version live in `update-state.json`
  next to the settings file. When a newer version is found the CLI
  asks once: update now, remind me in 7 days, or skip this version.
  (exact `settings.json` content, overrides included) to stdout.
- `--save-config` (alias `--write`) — write the effective
  settings (overrides included) to the config file, e.g.
  `adhan-cli --icon-style=nerd --save-config` makes it the default.
- `--city <CITY> [--country <COUNTRY>]` — geocode a city for this
  run without opening the interactive picker.
- `--no-color`, `--ascii` — disable colored output / strip
  emojis and symbols from text output.
- `--icon-style emoji|nerd|none` — per-run icon style override:
  `emoji` (default, colored), `nerd` (Nerd Font glyphs), or `none`
  (icons removed).
  Also settable as `"icon_style"` in the settings file (there is
  no config-menu entry for it).
- Salah settings can be overridden per run: `--high-latitude-rule`,
  `--rounding`, `--shafaq`, `--time-format`, `--calendar`,
  `--date-format`, `--prayers`, `--output-dir`, `--adjust-*`,
  `--fajr-angle`, `--isha-angle`, `--maghrib-angle`,
  `--isha-interval`.

Example output (`adhan-cli` for the next prayer, `adhan-cli -t` for the day):

```text
$ adhan-cli
⏳️ Time    : 17:41
⛅️ Asr     : 15:24 ◀
🌇 Maghrib : 17:44 ⏰️ in 3 min

$ adhan-cli -t
📍 İstanbul
📅 14.12.2026 17:41
🕌 Prayer Times
------------------
 Fajr    : 06:43
 Sunrise : 08:15
 Dhuhr   : 13:05
 Asr     : 15:24 ◀
 Maghrib : 17:44 ⏰️ in 3 min
 Isha    : 19:11
```

Settings are stored in `~/.config/adhan-cli/settings.json` on Linux,
`%APPDATA%\adhan-cli\settings.json` on Windows, and
`~/Library/Application Support/adhan-cli/settings.json` on macOS.
Override with `--config-file <FILE>` or the `ADHAN_CONFIG_PATH`
environment variable. On first launch the default language follows
your system locale (`LANG`/`LC_ALL`), falling back to English; the
default location is Istanbul, Istanbul (method: Turkey, timezone:
Europe/Istanbul).

## Calculation methods

Muslim World League, Egyptian, Karachi, Umm al-Qura, Dubai,
Moonsighting Committee, North America, Kuwait, Qatar, Singapore,
Tehran and Turkey (see the `METHODS` table in `src/prayer.rs`).

## Notes

- MSRV: Rust 1.85+ (edition 2024). License: MIT.
