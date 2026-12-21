use super::*;

pub(super) const API: &str = "https://lokasyon.vercel.app";

fn fetch_json(url: &str) -> Result<Value, String> {
    http_client()
        .get(url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())
}

/// Localized place name from the API record: its `translations`
/// object (the endpoint's `?lang=` parameter does not localize
/// `name`), mapping UI language codes whose keys differ (`zh` ->
/// `zh-CN`, `pt` -> `pt`/`pt-BR`), falling back to `name`.
fn localized_name<'a>(o: &'a Value, lang: &str) -> &'a str {
    let keys: &[&str] = match lang {
        "zh" => &["zh-CN", "zh"],
        "pt" => &["pt", "pt-BR"],
        _ => &[lang],
    };
    if let Some(translations) = o.get("translations") {
        for key in keys {
            if let Some(s) = translations.get(key).and_then(|v| v.as_str())
                && !s.is_empty()
            {
                return s;
            }
        }
    }
    o.get("name").and_then(|v| v.as_str()).unwrap_or("")
}

fn label(o: &Value, lang: &str) -> String {
    let n = localized_name(o, lang);
    match o.get("iso2").and_then(|v| v.as_str()) {
        Some(i) if !n.is_empty() => format!("{n} ({i})"),
        _ => n.to_string(),
    }
}

fn pick_index(labels: &[String], prompt: &str) -> Option<usize> {
    fuzzy(prompt, labels)
}

/// Apply a resolved location and settle its timezone:
/// - an authoritative API timezone (e.g. forced for CN) always wins;
/// - otherwise a confident zone.tab result overrides a conflicting
///   API timezone (the API field is wrong for some districts, e.g.
///   Yakutsk reported as Europe/Moscow);
/// - with no API timezone, a confident zone.tab result is applied,
///   and low confidence keeps the old timezone with a hint to sync.
fn apply_location(
    settings: &mut Settings,
    lang: &LangData,
    geo: GeoLocation,
    api_timezone: Option<String>,
    api_authoritative: bool,
    override_path: Option<&PathBuf>,
) {
    let old_timezone = settings.region.timezone.clone();
    let timezone = api_timezone.clone().unwrap_or_else(|| old_timezone.clone());
    let district_name = geo.district.clone();
    settings.region = crate::settings::Region {
        country: geo.country.clone(),
        city: geo.city.clone(),
        district: geo.district,
        lat: geo.lat,
        lon: geo.lon,
        timezone,
    };
    save_settings(settings, override_path);
    println!(
        "{}",
        lang.fmt(
            "messages.location_updated",
            &[&district_name, &geo.city, &geo.country]
        )
    );
    if api_authoritative {
        return;
    }
    let nearest = crate::utils::nearest_timezone(geo.lat, geo.lon);
    let override_zone = match (&api_timezone, &nearest) {
        // API present but zone.tab confidently disagrees: trust zone.tab.
        (Some(_), Some(z)) if z.is_confident() && z.name != settings.region.timezone => {
            Some(z.name.clone())
        }
        // No API timezone: confidently apply zone.tab when it differs.
        (None, Some(z)) if z.is_confident() && z.name != settings.region.timezone => {
            Some(z.name.clone())
        }
        _ => None,
    };
    if let Some(zone) = override_zone {
        settings.region.timezone = zone;
        save_settings(settings, override_path);
        println!(
            "{}",
            lang.fmt("messages.timezone_updated", &[&settings.region.timezone])
        );
    } else if api_timezone.is_none() && !matches!(&nearest, Some(z) if z.name == old_timezone) {
        println!("{}", lang.get("messages.timezone_maybe_changed"));
    }
}

pub(super) fn select_location_ip(
    settings: &mut Settings,
    lang: &LangData,
    override_path: Option<&PathBuf>,
) -> bool {
    match detect_ip_location() {
        Some(geo) => {
            apply_location(settings, lang, geo, None, false, override_path);
            true
        }
        None => {
            println!("{}", lang.get("messages.network_error"));
            false
        }
    }
}

pub(super) fn select_location_manually(
    settings: &mut Settings,
    lang: &LangData,
    override_path: Option<&PathBuf>,
) -> bool {
    let Some(lat_text) = ask_line(&lang.get("messages.enter_latitude"), "", NumericKind::Float)
    else {
        return false;
    };
    let Ok(lat) = parse_f64(&lat_text) else {
        println!("{}", lang.get("messages.invalid_coordinates"));
        return false;
    };
    let Some(lon_text) = ask_line(
        &lang.get("messages.enter_longitude"),
        "",
        NumericKind::Float,
    ) else {
        return false;
    };
    let Ok(lon) = parse_f64(&lon_text) else {
        println!("{}", lang.get("messages.invalid_coordinates"));
        return false;
    };
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        println!("{}", lang.get("messages.invalid_coordinates"));
        return false;
    }
    let geo = reverse_geocode(lat, lon, &settings.language);
    apply_location(settings, lang, geo, None, false, override_path);
    true
}

pub(super) fn select_region(
    settings: &mut Settings,
    lang: &LangData,
    override_path: Option<&PathBuf>,
) -> bool {
    // Staged picker (country -> city -> district). Esc goes one stage
    // back: district -> city, city -> country, country -> main menu.
    // Fetched lists are cached so going back does not refetch them.
    let mut countries: Option<Vec<Value>> = None;
    let mut cities: Option<Vec<Value>> = None;
    let mut districts: Option<Vec<Value>> = None;
    let mut country_idx: Option<usize> = None;
    let mut city_idx: Option<usize> = None;

    loop {
        if country_idx.is_none() {
            if countries.is_none() {
                println!("{}", lang.get("messages.loading_countries"));
                match fetch_json(&format!(
                    "{API}/countries/index.json?lang={}",
                    settings.language
                )) {
                    Ok(Value::Array(a)) => countries = Some(a),
                    _ => {
                        println!("{}", lang.get("messages.network_error"));
                        return false;
                    }
                }
            }
            let list = countries.as_ref().unwrap();
            let names: Vec<String> = list.iter().map(|o| label(o, &settings.language)).collect();
            match pick_index(&names, &lang.get("messages.select_country")) {
                Some(i) => {
                    country_idx = Some(i);
                    cities = None;
                    city_idx = None;
                    districts = None;
                }
                None => return false,
            }
            continue;
        }

        if city_idx.is_none() {
            if cities.is_none() {
                println!("{}", lang.get("messages.loading_cities"));
                let cid = countries.as_ref().unwrap()[country_idx.unwrap()]
                    .get("id")
                    .cloned();
                let Some(cid) = cid else {
                    country_idx = None;
                    continue;
                };
                match fetch_json(&format!(
                    "{API}/provinces/{cid}/index.json?lang={}",
                    settings.language
                )) {
                    Ok(Value::Array(a)) => cities = Some(a),
                    _ => {
                        println!("{}", lang.get("messages.network_error"));
                        country_idx = None;
                        continue;
                    }
                }
            }
            let list = cities.as_ref().unwrap();
            let names: Vec<String> = list.iter().map(|o| label(o, &settings.language)).collect();
            match pick_index(&names, &lang.get("messages.select_city")) {
                Some(i) => {
                    city_idx = Some(i);
                    districts = None;
                }
                None => country_idx = None,
            }
            continue;
        }

        if districts.is_none() {
            println!("{}", lang.get("messages.loading_districts"));
            let city_id = cities.as_ref().unwrap()[city_idx.unwrap()]
                .get("id")
                .cloned();
            let Some(city_id) = city_id else {
                city_idx = None;
                continue;
            };
            match fetch_json(&format!(
                "{API}/districts/{city_id}/index.json?lang={}",
                settings.language
            )) {
                Ok(Value::Array(a)) => districts = Some(a),
                _ => {
                    println!("{}", lang.get("messages.network_error"));
                    city_idx = None;
                    continue;
                }
            }
        }
        let list = districts.as_ref().unwrap();
        let names: Vec<String> = list
            .iter()
            .map(|d| localized_name(d, &settings.language).to_string())
            .collect();
        let Some(district_idx) = pick_index(&names, &lang.get("messages.select_district")) else {
            city_idx = None;
            continue;
        };
        let district = &list[district_idx];
        let country = &countries.as_ref().unwrap()[country_idx.unwrap()];
        let city = &cities.as_ref().unwrap()[city_idx.unwrap()];

        let lat: f64 = district
            .get("latitude")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse().ok())
            .or_else(|| district.get("latitude").and_then(|v| v.as_f64()))
            .unwrap_or_default();
        let lon: f64 = district
            .get("longitude")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse().ok())
            .or_else(|| district.get("longitude").and_then(|v| v.as_f64()))
            .unwrap_or_default();
        let district_name = localized_name(district, &settings.language).to_string();
        let mut api_tz_authoritative = false;
        let mut api_tz = district
            .get("timezone")
            .and_then(|v| v.as_str())
            .filter(|tz| tz.parse::<chrono_tz::Tz>().is_ok())
            .map(str::to_string);
        // China has a single official timezone (Asia/Shanghai); the
        // dataset's Asia/Urumqi entry would be two hours off there.
        if district.get("country_code").and_then(|v| v.as_str()) == Some("CN") {
            api_tz = Some("Asia/Shanghai".to_string());
            api_tz_authoritative = true;
        }
        apply_location(
            settings,
            lang,
            GeoLocation {
                lat,
                lon,
                country: label(country, &settings.language),
                city: label(city, &settings.language),
                district: district_name,
            },
            api_tz,
            api_tz_authoritative,
            override_path,
        );
        return true;
    }
}

#[cfg(test)]
mod localized_name_tests {
    use super::*;
    #[test]
    fn prefers_translations_with_ui_code_mapping() {
        let v = serde_json::json!({
            "name": "Germany",
            "iso2": "DE",
            "translations": {"de": "Deutschland", "tr": "Almanya", "zh-CN": "德国"}
        });
        assert_eq!(localized_name(&v, "de"), "Deutschland");
        assert_eq!(localized_name(&v, "tr"), "Almanya");
        assert_eq!(localized_name(&v, "zh"), "德国");
        assert_eq!(localized_name(&v, "en"), "Germany");
        assert_eq!(label(&v, "tr"), "Almanya (DE)");
    }
}
