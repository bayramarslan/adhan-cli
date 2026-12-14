# Adhan CLI

🕌 Prayer times in your terminal, written in Rust.
Calculations use the [salah](https://github.com/insha/salah) crate.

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

```text
Usage: adhan-cli [OPTIONS]

Options:
  -c, --config              Open the settings menu
  -t, --times               Show all prayer times
      --config-file <FILE>  Use a different settings file
  -h, --help                Print help
```

- `adhan-cli` — next prayer and remaining time
- `adhan-cli -t` (`--times`, `--list`) — all prayer times for today
- `adhan-cli -c` (`--config`) — interactive settings menu, in order:
  language (22 translations), region (country / city / district,
  fetched from lokasyon.vercel.app), timezone sync, and calculation
  method. Changing the region does not change the timezone — run
  **Timezone Sync** afterwards to resolve it from the new coordinates.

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

- MSRV: stable Rust (edition 2021). License: MIT.
