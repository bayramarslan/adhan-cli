use super::*;

/// Nearest IANA zone from the system tz database (`zone.tab` /
/// `zone1979.tab`: principal-city coordinates per zone), with the
/// distance to the runner-up zone for confidence checks.
#[derive(Debug, Clone, PartialEq)]
pub struct NearestZone {
    pub name: String,
    pub distance: f64,
    pub second_distance: f64,
}

impl NearestZone {
    /// Confident when the nearest zone is close and clearly closer
    /// than the runner-up (e.g. not a borderline case like Kayenta,
    /// where Phoenix is only ~0.05 degrees farther than Denver).
    pub fn is_confident(&self) -> bool {
        self.distance <= 5.0 && self.second_distance - self.distance >= 1.0
    }
}

fn parse_zone_coord(token: &str, is_lon: bool) -> Option<f64> {
    let (sign, rest) = if let Some(r) = token.strip_prefix('-') {
        (-1.0, r)
    } else {
        (1.0, token.strip_prefix('+')?)
    };
    if !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    // Latitude: HHMM[SS]; longitude: HHHMM[SS] (deg digits by total length).
    let deg_digits = match (is_lon, rest.len()) {
        (_, 4) => 2,
        (false, 6) => 2,
        (true, 5) => 3,
        (true, 7) => 3,
        (true, 6) => 2,
        _ => return None,
    };
    let deg: f64 = rest[..deg_digits].parse().ok()?;
    let min: f64 = rest[deg_digits..deg_digits + 2].parse().ok()?;
    let sec: f64 = if rest.len() >= deg_digits + 4 {
        rest[deg_digits + 2..deg_digits + 4].parse().ok()?
    } else {
        0.0
    };
    Some(sign * (deg + min / 60.0 + sec / 3600.0))
}

/// Nearest zone by principal-city coordinates from the system tz
/// database. Returns `None` when no readable `zone.tab` exists
/// (e.g. native Windows).
pub fn nearest_timezone(lat: f64, lon: f64) -> Option<NearestZone> {
    let mut text = None;
    for path in [
        "/usr/share/zoneinfo/zone.tab",
        "/usr/share/zoneinfo/zone1979.tab",
    ] {
        if let Ok(t) = std::fs::read_to_string(path) {
            text = Some(t);
            break;
        }
    }
    let text = text?;
    let scaled_lon = |zone_lon: f64| (zone_lon - lon) * lat.to_radians().cos();
    let mut candidates: Vec<(f64, String)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 {
            continue;
        }
        let coords = fields[1];
        let Some(second_sign) = coords[1..].find(['+', '-']).map(|i| i + 1) else {
            continue;
        };
        let (Some(zlat), Some(zlon)) = (
            parse_zone_coord(&coords[..second_sign], false),
            parse_zone_coord(&coords[second_sign..], true),
        ) else {
            continue;
        };
        let dist = ((zlat - lat).powi(2) + scaled_lon(zlon).powi(2)).sqrt();
        candidates.push((dist, fields[2].to_string()));
    }
    candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let (distance, name) = candidates.first()?.clone();
    let second_distance = candidates.get(1).map(|c| c.0).unwrap_or(f64::INFINITY);
    Some(NearestZone {
        name,
        distance,
        second_distance,
    })
}

/// A resolved geographic position with human-readable place names.
#[derive(Debug, Clone, PartialEq)]
pub struct GeoLocation {
    pub lat: f64,
    pub lon: f64,
    pub country: String,
    pub city: String,
    pub district: String,
}

fn get_json(url: &str) -> Option<serde_json::Value> {
    let resp = http_client()
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    resp.json().ok()
}

/// Approximate location from the public IP address (no API key).
/// Used as a fallback when the region picker API is unavailable.
pub fn detect_ip_location() -> Option<GeoLocation> {
    let json = get_json("https://ipwho.is/")?;
    if json.get("success")?.as_bool() != Some(true) {
        return None;
    }
    let lat = json.get("latitude")?.as_f64()?;
    let lon = json.get("longitude")?.as_f64()?;
    let country = json.get("country")?.as_str()?.to_string();
    let region = json.get("region").and_then(|v| v.as_str()).unwrap_or("");
    let city = json.get("city").and_then(|v| v.as_str()).unwrap_or("");
    Some(GeoLocation {
        lat,
        lon,
        country,
        city: if region.is_empty() {
            city.to_string()
        } else {
            region.to_string()
        },
        district: city.to_string(),
    })
}

/// Place names for manual coordinates via reverse geocoding.
/// Falls back to a formatted coordinate label when unavailable.
pub fn reverse_geocode(lat: f64, lon: f64, lang: &str) -> GeoLocation {
    let url = format!(
        "https://api.bigdatacloud.net/data/reverse-geocode-client?latitude={lat}&longitude={lon}&localityLanguage={lang}"
    );
    let fallback = || GeoLocation {
        lat,
        lon,
        country: "Custom".to_string(),
        city: "Custom".to_string(),
        district: format!("{lat:.4}, {lon:.4}"),
    };
    let Some(json) = get_json(&url) else {
        return fallback();
    };
    let country = json
        .get("countryName")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let city = json.get("city").and_then(|v| v.as_str()).unwrap_or("");
    let locality = json.get("locality").and_then(|v| v.as_str()).unwrap_or("");
    if country.is_empty() && city.is_empty() && locality.is_empty() {
        return fallback();
    }
    GeoLocation {
        lat,
        lon,
        country: if country.is_empty() {
            "Custom".to_string()
        } else {
            country.to_string()
        },
        city: if city.is_empty() {
            locality.to_string()
        } else {
            city.to_string()
        },
        district: if locality.is_empty() {
            city.to_string()
        } else {
            locality.to_string()
        },
    }
}

/// Geocode a city name (optional country filter) via Open-Meteo's
/// free, keyless API. Returns the location plus its IANA timezone.
pub fn geocode_city(name: &str, country: Option<&str>) -> Option<(GeoLocation, Option<String>)> {
    let mut url = "https://geocoding-api.open-meteo.com/v1/search?count=1&format=json".to_string();
    let country_code = country.map(|c| {
        let u = c.to_uppercase();
        if u == "UK" { "GB".to_string() } else { u }
    });
    if let Some(c) = &country_code
        && c.len() == 2
    {
        url.push_str(&format!("&countryCode={c}"));
    }
    let json = http_client()
        .get(&url)
        .query(&[("name", name)])
        .timeout(Duration::from_secs(5))
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json::<serde_json::Value>()
        .ok()?;
    let results = json.get("results")?.as_array()?;
    let r = match country {
        // Full country names can't be sent as countryCode; take the
        // first result whose country name contains the query.
        Some(c) if c.len() > 2 => results
            .iter()
            .find(|r| {
                r.get("country")
                    .and_then(|v| v.as_str())
                    .is_some_and(|country| country.to_lowercase().contains(&c.to_lowercase()))
            })
            .or_else(|| results.first())?,
        _ => results.first()?,
    };
    let lat = r.get("latitude")?.as_f64()?;
    let lon = r.get("longitude")?.as_f64()?;
    let city_name = r.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let admin1 = r.get("admin1").and_then(|v| v.as_str()).unwrap_or("");
    let country_name = r.get("country").and_then(|v| v.as_str()).unwrap_or("");
    let timezone = r
        .get("timezone")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Some((
        GeoLocation {
            lat,
            lon,
            country: country_name.to_string(),
            city: if admin1.is_empty() {
                city_name.to_string()
            } else {
                admin1.to_string()
            },
            district: city_name.to_string(),
        },
        timezone,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_zone_from_system_db() {
        let istanbul = nearest_timezone(41.0053702, 28.6825162).unwrap();
        assert_eq!(istanbul.name, "Europe/Istanbul");
        assert!(istanbul.is_confident());
        let phoenix = nearest_timezone(33.4484, -112.074).unwrap();
        assert_eq!(phoenix.name, "America/Phoenix");
        assert!(phoenix.is_confident());
        // Borderline: Denver vs Phoenix nearly tied -> not confident.
        let kayenta = nearest_timezone(36.9981, -109.0452).unwrap();
        assert!(!kayenta.is_confident());
    }
}
