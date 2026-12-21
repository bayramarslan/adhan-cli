use super::paths::get_settings_path;
use std::fs;
use std::path::PathBuf;

/// built-in emoji/Nerd Font defaults.
pub fn icons_path() -> PathBuf {
    get_settings_path(None)
        .parent()
        .map(|p| p.join("icons.json"))
        .unwrap_or_else(|| PathBuf::from("icons.json"))
}

/// Parse `#RGB` or `#RRGGBB` (case-insensitive) into RGB components.
pub fn parse_hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.strip_prefix('#')?;
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match hex.len() {
        3 => {
            let d = |i: usize| {
                let v = u8::from_str_radix(&hex[i..i + 1], 16).ok()?;
                Some(v * 17)
            };
            Some((d(0)?, d(1)?, d(2)?))
        }
        6 => Some((pair(0)?, pair(2)?, pair(4)?)),
        _ => None,
    }
}

/// Add defaults for any built-in icons missing from an existing
/// `icons.json` document, preserving the user's existing entries
/// (and unknown keys) untouched. Returns `None` when nothing is
/// missing or the document is not a JSON object.
pub(crate) fn fill_missing_icons(text: &str) -> Option<String> {
    let serde_json::Value::Object(mut map) =
        serde_json::from_str::<serde_json::Value>(text).ok()?
    else {
        return None;
    };
    let mut changed = false;
    for icon in crate::utils::ICONS {
        if !map.contains_key(icon.name) {
            map.insert(
                icon.name.to_string(),
                serde_json::json!({
                    "emoji": icon.emoji,
                    "nerd": format!("{:x}", icon.nerd.chars().next().unwrap() as u32),
                }),
            );
            changed = true;
        }
    }
    changed.then(|| {
        let mut s = serde_json::to_string_pretty(&serde_json::Value::Object(map)).ok()?;
        s.push('\n');
        Some(s)
    })?
}

/// Create `icons.json` with the built-in defaults on first run so
/// users can discover and edit it. Existing files keep their
/// entries; only icons added in later versions are appended.
pub fn ensure_icons_file() {
    let path = icons_path();
    if path.exists() {
        if let Ok(text) = fs::read_to_string(&path)
            && let Some(filled) = fill_missing_icons(&text)
        {
            let _ = fs::write(&path, filled);
        }
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // Write nerd glyphs as bare hex codepoints ("f0ac"): raw
    // Private-Use characters are invisible/untypable in editors.
    let escape = |s: &str| -> String {
        match s.chars().count() {
            1 => format!("\"{:x}\"", s.chars().next().unwrap() as u32),
            _ => serde_json::to_string(s).unwrap_or_default(),
        }
    };
    let entries: Vec<(&str, &str, &str)> = crate::utils::ICONS
        .iter()
        .map(|icon| (icon.name, icon.emoji, icon.nerd))
        .collect();
    let mut text = String::from("{\n");
    for (i, (name, emoji, glyph)) in entries.iter().enumerate() {
        text.push_str(&format!(
            "  {}: {{ \"emoji\": {}, \"nerd\": {} }}{}\n",
            serde_json::to_string(name).unwrap_or_default(),
            serde_json::to_string(emoji).unwrap_or_default(),
            escape(glyph),
            if i + 1 < entries.len() { "," } else { "" }
        ));
    }
    text.push_str("}\n");
    let _ = fs::write(&path, text);
}
