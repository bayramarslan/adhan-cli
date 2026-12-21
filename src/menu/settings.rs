use super::*;

pub fn config_menu(settings: &mut Settings, override_path: Option<&PathBuf>) {
    let mut lang =
        match crate::language::load_language_with_style(&settings.language, &settings.icon_style) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("{e}");
                return;
            }
        };
    loop {
        let items: Vec<String> = [
            "menu.language",
            "menu.region",
            "menu.timezone",
            "menu.method",
            "menu.madhab",
            "menu.high_latitude_rule",
            "menu.rounding",
            "menu.adjustments",
            "menu.custom_angles",
            "menu.time_format",
            "menu.date_calendar",
            "menu.prayers",
            "menu.exit",
        ]
        .iter()
        .map(|k| crate::utils::apply_icon_style(&lang.get(k), &settings.icon_style))
        .collect();
        let Some(choice) = select(&lang.get("menu.settings"), &items, 0) else {
            break;
        };
        match choice {
            0 => {
                let avail = get_available_languages();
                let labels: Vec<String> = avail.iter().map(|(c, n)| format!("{c} - {n}")).collect();
                let cur = avail
                    .iter()
                    .position(|(c, _)| c == &settings.language)
                    .unwrap_or(0);
                if let Some(i) =
                    fuzzy_with_default(&lang.get("messages.select_language"), &labels, cur)
                {
                    settings.language = avail[i].0.clone();
                    save_settings(settings, override_path);
                    if let Ok(l) = crate::language::load_language_with_style(
                        &settings.language,
                        &settings.icon_style,
                    ) {
                        println!("{}", l.get("messages.language_updated"));
                        lang = l;
                    }
                }
            }
            1 => loop {
                let rows = [
                    lang.get("menu.location_manual"),
                    lang.get("menu.location_ip"),
                    lang.get("menu.location_coords"),
                    lang.get("menu.back"),
                ]
                .iter()
                .map(|r| crate::utils::apply_icon_style(r, &settings.icon_style))
                .collect::<Vec<_>>();
                match select(
                    &format!(
                        "{} · {}",
                        lang.get("menu.region"),
                        current_location_label(settings)
                    ),
                    &rows,
                    0,
                ) {
                    Some(0) => {
                        if select_region(settings, &lang, override_path) {
                            break;
                        }
                    }
                    Some(1) => {
                        if select_location_ip(settings, &lang, override_path) {
                            break;
                        }
                    }
                    Some(2) => {
                        if select_location_manually(settings, &lang, override_path) {
                            break;
                        }
                    }
                    _ => break,
                }
            },
            2 => {
                // Stay in the timezone submenu until Back/Esc; Esc inside
                // Manual Select returns here instead of the main menu.
                loop {
                    let sub = [
                        lang.get("menu.timezone_auto"),
                        lang.get("menu.timezone_manual"),
                        lang.get("menu.back"),
                    ]
                    .iter()
                    .map(|r| crate::utils::apply_icon_style(r, &settings.icon_style))
                    .collect::<Vec<_>>();
                    match select(
                        &format!(
                            "{} · {}",
                            lang.get("menu.timezone"),
                            settings.region.timezone
                        ),
                        &sub,
                        0,
                    ) {
                        Some(0) => {
                            println!("{}", lang.get("messages.resolving_timezone"));
                            match resolve_timezone_api(settings.region.lat, settings.region.lon) {
                                Some(timezone) => {
                                    settings.region.timezone = timezone;
                                    save_settings(settings, override_path);
                                    println!(
                                        "{}",
                                        lang.fmt(
                                            "messages.timezone_updated",
                                            &[&settings.region.timezone]
                                        )
                                    );
                                }
                                None => println!("{}", lang.get("messages.network_error")),
                            }
                        }
                        Some(1) => {
                            let zones = all_timezones();
                            if let Some(i) = fuzzy(&lang.get("messages.select_timezone"), &zones) {
                                settings.region.timezone = zones[i].clone();
                                save_settings(settings, override_path);
                                println!(
                                    "{}",
                                    lang.fmt(
                                        "messages.timezone_updated",
                                        &[&settings.region.timezone]
                                    )
                                );
                            }
                        }
                        _ => break,
                    }
                }
            }
            3 => {
                // Display names come from the language file; the stored
                // values stay the METHODS keys (settings compatibility).
                let items: Vec<String> = METHODS
                    .iter()
                    .map(|(n, _)| {
                        let label = lang.get(&format!("methods.{}", n.to_lowercase()));
                        // OTHER has no preset: show the custom values it
                        // currently uses (Fajr/Isha/Maghrib angles, interval).
                        if *n == "OTHER" {
                            format!(
                                "{label} ({:.1}°/{:.1}°/{:.1}°, {} {})",
                                settings.fajr_angle,
                                settings.isha_angle,
                                settings.maghrib_angle,
                                settings.isha_interval,
                                lang.get("time.minutes_short")
                            )
                        } else {
                            label
                        }
                    })
                    .collect();
                let cur = METHODS
                    .iter()
                    .position(|(n, _)| *n == settings.method)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("messages.select_method"), &items, cur) {
                    settings.method = METHODS[i].0.to_string();
                    save_settings(settings, override_path);
                    println!("{}", lang.get("messages.method_updated"));
                }
            }
            4 => {
                let items: Vec<String> = MADHABS
                    .iter()
                    .map(|(n, _)| lang.get(&format!("madhabs.{}", n.to_lowercase())))
                    .collect();
                let cur = MADHABS
                    .iter()
                    .position(|(n, _)| *n == settings.madhab)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.madhab"), &items, cur) {
                    settings.madhab = MADHABS[i].0.to_string();
                    save_settings(settings, override_path);
                }
            }
            5 => {
                let labels = [
                    lang.get("menu.hl_middle"),
                    lang.get("menu.hl_seventh"),
                    lang.get("menu.hl_twilight"),
                ];
                let cur = HIGH_LATITUDE_RULES
                    .iter()
                    .position(|(v, _)| *v == settings.high_latitude_rule)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.high_latitude_rule"), &labels, cur) {
                    settings.high_latitude_rule = HIGH_LATITUDE_RULES[i].0.to_string();
                    save_settings(settings, override_path);
                }
            }
            6 => {
                let labels = [
                    lang.get("menu.round_preset"),
                    lang.get("menu.round_nearest"),
                    lang.get("menu.round_up"),
                ];
                let cur = ROUNDING_NAMES
                    .iter()
                    .position(|v| **v == settings.rounding)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.rounding"), &labels, cur) {
                    settings.rounding = ROUNDING_NAMES[i].to_string();
                    save_settings(settings, override_path);
                }
            }
            7 => {
                // Per-prayer minute adjustments, edited one by one.
                loop {
                    let keys = ["fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha"];
                    let mut rows: Vec<String> = keys
                        .iter()
                        .map(|k| {
                            format!(
                                "{} ({:+})",
                                lang.get(&format!("prayers.{k}")),
                                adj_value(settings, k)
                            )
                        })
                        .collect();
                    rows.push(lang.get("menu.back"));
                    match select(&lang.get("menu.adjustments"), &rows, 0) {
                        Some(i) if i < keys.len() => {
                            let key = keys[i];
                            let prompt = format!(
                                "{} {}",
                                lang.get(&format!("prayers.{key}")),
                                mid_sentence(&lang.get("messages.enter_value"), &settings.language)
                            );
                            if let Some(raw) = ask_line(
                                &prompt,
                                &adj_value(settings, key).to_string(),
                                NumericKind::Int,
                            ) {
                                // Empty input (zero values start empty) resets to 0.
                                let parsed = if raw.trim().is_empty() {
                                    Ok(0)
                                } else {
                                    raw.trim().parse::<i64>()
                                };
                                match parsed {
                                    Ok(v) if (-120..=120).contains(&v) => {
                                        set_adj(settings, key, v);
                                        save_settings(settings, override_path);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        _ => break,
                    }
                }
            }
            8 => {
                // Custom angles/interval for the Other method.
                loop {
                    let rows = [
                        format!("{}: {:.1}°", lang.get("prayers.fajr"), settings.fajr_angle),
                        format!("{}: {:.1}°", lang.get("prayers.isha"), settings.isha_angle),
                        format!(
                            "{}: {:.1}°",
                            lang.get("prayers.maghrib"),
                            settings.maghrib_angle
                        ),
                        format!(
                            "{}: {} {}",
                            lang.get("prayers.isha"),
                            settings.isha_interval,
                            lang.get("time.minutes_short")
                        ),
                        lang.get("menu.back"),
                    ];
                    match select(&lang.get("menu.custom_angles"), &rows, 0) {
                        Some(0) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_value"),
                                &settings.fajr_angle.to_string(),
                                NumericKind::Float,
                            ) {
                                match parse_f64(&raw) {
                                    Ok(v) if (0.0..=25.0).contains(&v) => {
                                        settings.fajr_angle = v;
                                        save_settings(settings, override_path);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        Some(1) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_value"),
                                &settings.isha_angle.to_string(),
                                NumericKind::Float,
                            ) {
                                match parse_f64(&raw) {
                                    Ok(v) if (0.0..=25.0).contains(&v) => {
                                        settings.isha_angle = v;
                                        save_settings(settings, override_path);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        Some(2) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_value"),
                                &settings.maghrib_angle.to_string(),
                                NumericKind::Float,
                            ) {
                                match parse_f64(&raw) {
                                    Ok(v) if (0.0..=10.0).contains(&v) => {
                                        settings.maghrib_angle = v;
                                        save_settings(settings, override_path);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        Some(3) => {
                            if let Some(raw) = ask_line(
                                &lang.get("messages.enter_isha_interval"),
                                &settings.isha_interval.to_string(),
                                NumericKind::Int,
                            ) {
                                match raw.trim().parse::<i64>() {
                                    Ok(v) if (0..=180).contains(&v) => {
                                        settings.isha_interval = v;
                                        save_settings(settings, override_path);
                                    }
                                    _ => println!("{}", lang.get("messages.invalid_value")),
                                }
                            }
                        }
                        _ => break,
                    }
                }
            }
            9 => {
                let items = ["24h".to_string(), "12h".to_string()];
                let cur = items
                    .iter()
                    .position(|v| *v == settings.time_format)
                    .unwrap_or(0);
                if let Some(i) = select(&lang.get("menu.time_format"), &items, cur) {
                    settings.time_format = items[i].clone();
                    save_settings(settings, override_path);
                }
            }
            10 => {
                // Stay in this submenu until Back/Esc, so calendar and
                // format can be adjusted in sequence.
                loop {
                    let rows = [
                        lang.get("menu.calendar"),
                        lang.get("menu.date_format"),
                        lang.get("menu.back"),
                    ]
                    .iter()
                    .map(|r| crate::utils::apply_icon_style(r, &settings.icon_style))
                    .collect::<Vec<_>>();
                    match select(&lang.get("menu.date_calendar"), &rows, 0) {
                        Some(0) => {
                            // Label each calendar with today's date rendered in it.
                            let today = now_in(settings).date_naive();
                            let labels: Vec<String> = CALENDARS
                                .iter()
                                .map(|(v, key)| {
                                    let mut trial = settings.clone();
                                    trial.calendar = (*v).to_string();
                                    format!("{} — {}", lang.get(key), fmt_date(&trial, today))
                                })
                                .collect();
                            let cur = CALENDARS
                                .iter()
                                .position(|(v, _)| *v == settings.calendar)
                                .unwrap_or(0);
                            if let Some(i) = select(&lang.get("menu.calendar"), &labels, cur) {
                                settings.calendar = CALENDARS[i].0.to_string();
                                save_settings(settings, override_path);
                            }
                        }
                        Some(1) => {
                            // Label each format with today's date rendered in it.
                            let today = now_in(settings).date_naive();
                            let labels: Vec<String> = DATE_FORMATS
                                .iter()
                                .map(|(v, _)| {
                                    let mut trial = settings.clone();
                                    trial.date_format = (*v).to_string();
                                    let key = match *v {
                                        "unpadded" => "menu.fmt_unpadded",
                                        "long" => "menu.fmt_long",
                                        "long_abbrev" => "menu.fmt_long_abbrev",
                                        "iso" => "menu.fmt_iso",
                                        _ => "menu.fmt_short",
                                    };
                                    format!("{} — {}", lang.get(key), fmt_date(&trial, today))
                                })
                                .collect();
                            let cur = DATE_FORMATS
                                .iter()
                                .position(|(v, _)| *v == settings.date_format)
                                .unwrap_or(0);
                            if let Some(i) = select(&lang.get("menu.date_format"), &labels, cur) {
                                settings.date_format = DATE_FORMATS[i].0.to_string();
                                save_settings(settings, override_path);
                            }
                        }
                        _ => break,
                    }
                }
            }
            11 => {
                let labels: Vec<String> = ALL_PRAYER_KEYS
                    .iter()
                    .map(|k| lang.get(&format!("prayers.{k}")))
                    .collect();
                let tracked = tracked_keys(settings);
                let defaults: Vec<bool> = ALL_PRAYER_KEYS
                    .iter()
                    .map(|k| tracked.contains(k))
                    .collect();
                if let Ok(Some(selected)) = dialoguer::MultiSelect::with_theme(&theme())
                    .with_prompt(lang.get("menu.prayers"))
                    .items(&labels)
                    .defaults(&defaults)
                    .interact_opt()
                    && !selected.is_empty()
                {
                    settings.prayers = ALL_PRAYER_KEYS
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| selected.contains(i))
                        .map(|(_, k)| *k)
                        .collect::<Vec<_>>()
                        .join(",");
                    save_settings(settings, override_path);
                }
            }
            _ => break,
        }
    }
}
