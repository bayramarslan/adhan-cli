# Roadmap

Feature backlog for adhan-cli. Items are checked off when implemented
and verified. Add new ideas as unchecked items; log incidents and
fixes under "Error log" with the date.

## Output formats

- [x] `--format text|json|csv` for the default, `--times` and `--days`
      output (machine-readable output always uses 24h `HH:MM` times
      and ISO Gregorian dates; JSON adds a `hijri_date` field when the
      Hijri calendar is selected)
- [x] Documented in `--help` and README

## Date range

- [x] `--from <YYYY-MM-DD>` / `--to <YYYY-MM-DD>` range table
      (conflicts with `--days`, max 366 days, `--from` alone is one day,
      `--to` alone starts today)

## Watch mode

- [x] `--watch` re-renders the default or `--times`/`--days` view on a
      timer (`--watch-interval <SECS>`, default 30), Ctrl+C to exit
- [x] `--watch` cannot be combined with `--output`

## Location sources

- [x] Manual country/city/district picker (lokasyon.vercel.app)
- [x] IP-based location (no-key geolocation API) as an alternative
      when the picker API is unreachable/blocked
- [x] Manual latitude/longitude entry with reverse geocoding
- [ ] Native device location (CoreLocation / Windows Location API /
      GeoClue) — requires platform-specific code, deferred
- [x] `zone.tab` confidence hint after a location change

## Error log

- 2026-12-17 — lokasyon.vercel.app unreachable/restricted networks:
  picker must not be the only way to set a location; fallbacks are
  IP detection and manual coordinates (in progress above).
- 2026-12-17 — `print!` to a closed pipe (e.g. `| head`) panics with
  Broken pipe (standard Rust behaviour); watch mode inherits it.
  Noted, no fix planned.
- 2026-12-17 — timezone Auto Sync fails offline: keep the current
  timezone and tell the user instead of silently changing it
  (already handled); Manual Select works offline from the
  built-in IANA list (already handled).

## Salah settings & CLI extras (2026-12-18)

- [x] All salah parameters in settings: high-latitude rule, rounding,
      per-prayer adjustments, custom angles/interval for `Other`
- [x] Tracked prayers subset (incl. Qiyam) via settings/CLI/config menu
- [x] Output directory setting + `--save` (one file per format,
      saved paths printed); `--output` remains the explicit file path
- [x] `--qibla`, `--methods`, `--show-config`, `--config-path`
- [x] `--city/--country` geocoding override (Open-Meteo, no key)
- [x] `--no-color`, `--ascii`
- [x] ICS format for tables
- [ ] Shafaq Ahmer/Abyad and Rounding::None — upstream `salah` does
      not export those types yet (settings are stored/validated;
      General/Nearest remain in effect until upstream exposes them)
- [ ] Native device location (see Location sources)
