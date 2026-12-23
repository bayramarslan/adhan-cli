/// Built-in icons, keyed by logical name (`icons.json` entries use
/// these names). `emoji` is the source glyph embedded in rendered
/// text; `nerd` is its Nerd Font replacement. Only glyphs verified
/// present in common Nerd Fonts are mapped; unmapped emojis are
/// kept as-is.
#[derive(Debug, Clone, Copy)]
pub struct Icon {
    pub name: &'static str,
    pub emoji: &'static str,
    pub nerd: &'static str,
}

pub const ICONS: &[Icon] = &[
    Icon {
        name: "language",
        emoji: "🌐",
        nerd: "\u{f0ac}",
    },
    Icon {
        name: "region",
        emoji: "📍",
        nerd: "\u{f041}",
    },
    Icon {
        name: "method",
        emoji: "📏",
        nerd: "\u{ee0e}",
    },
    Icon {
        name: "time_format",
        emoji: "🕐",
        nerd: "\u{f017}",
    },
    Icon {
        name: "custom_angles",
        emoji: "📐",
        nerd: "\u{ee31}",
    },
    Icon {
        name: "tracked_prayers",
        emoji: "📿",
        nerd: "\u{eeda}",
    },
    Icon {
        name: "high_latitude",
        emoji: "🧭",
        nerd: "\u{f14e}",
    },
    Icon {
        name: "rounding",
        emoji: "🔢",
        nerd: "\u{f162}",
    },
    Icon {
        name: "adjustments",
        emoji: "🔧",
        nerd: "\u{f1de}",
    },
    Icon {
        name: "date_calendar",
        emoji: "📅",
        nerd: "\u{f073}",
    },
    Icon {
        name: "calendar",
        emoji: "🗓️",
        nerd: "\u{f073}",
    },
    Icon {
        name: "back",
        emoji: "🔙️",
        nerd: "\u{f060}",
    },
    Icon {
        name: "sync",
        emoji: "🔄",
        nerd: "\u{f01e}",
    },
    Icon {
        name: "manual",
        emoji: "✋",
        nerd: "\u{f256}",
    },
    Icon {
        name: "hourglass",
        emoji: "⏳️",
        nerd: "\u{f017}",
    },
    Icon {
        name: "alarm",
        emoji: "⏰️",
        nerd: "\u{f0f3}",
    },
    Icon {
        name: "fajr",
        emoji: "🌙",
        nerd: "\u{f186}",
    },
    Icon {
        name: "sunrise",
        emoji: "🌅",
        nerd: "\u{f185}",
    },
    Icon {
        name: "dhuhr",
        emoji: "☀️",
        nerd: "\u{f522}",
    },
    Icon {
        name: "asr",
        emoji: "⛅️",
        nerd: "\u{f185}",
    },
    Icon {
        name: "maghrib",
        emoji: "🌇",
        nerd: "\u{f185}",
    },
    Icon {
        name: "isha",
        emoji: "🌃",
        nerd: "\u{f186}",
    },
    Icon {
        name: "qiyam",
        emoji: "🌌",
        nerd: "\u{eedb}",
    },
    Icon {
        name: "check",
        emoji: "✓",
        nerd: "\u{f00c}",
    },
    Icon {
        name: "download",
        emoji: "⬇",
        nerd: "\u{f063}",
    },
    Icon {
        name: "skip",
        emoji: "⏭",
        nerd: "\u{f04e}",
    },
    Icon {
        name: "check_circle",
        emoji: "✅",
        nerd: "\u{f058}",
    },
    Icon {
        name: "error",
        emoji: "❌",
        nerd: "\u{f057}",
    },
    Icon {
        name: "warning",
        emoji: "⚠",
        nerd: "\u{f071}",
    },
    Icon {
        name: "arrow_right",
        emoji: "→",
        nerd: "\u{f061}",
    },
    Icon {
        name: "timezone",
        emoji: "🗺️",
        nerd: "\u{f278}",
    },
    Icon {
        name: "madhab",
        emoji: "🌤️",
        nerd: "\u{eef0}",
    },
    Icon {
        name: "header",
        emoji: "🕌",
        nerd: "\u{eed3}",
    },
    Icon {
        name: "marker",
        emoji: "◀",
        nerd: "\u{f053}",
    },
];

/// The current-prayer marker icon (emitted by the renderers; its
/// `emoji`/`nerd` values are customizable via `icons.json`).
/// Built-in emoji for an icon key (e.g. `"fajr"`, `"alarm"`).
/// Renderers emit this source glyph; `apply_icon_style` later swaps
/// it for the nerd glyph or a user's `icons.json` override per style.
pub fn icon_emoji(name: &str) -> &'static str {
    ICONS
        .iter()
        .find(|i| i.name == name)
        .map(|i| i.emoji)
        .unwrap_or("")
}

pub fn marker_icon() -> &'static Icon {
    ICONS
        .iter()
        .find(|i| i.name == "marker")
        .expect("marker icon must be present in ICONS")
}

/// Marker shown in the `none` icon style when the user has not
/// overridden the marker's emoji in `icons.json`.
const MARKER_NONE: &str = "<";

/// The marker to emit for an icon style, honoring `icons.json`
/// overrides: nerd glyph in `nerd`, `<` in `none`, the emoji in
/// `emoji` (and unknown styles).
pub fn marker_for_style(style: &str) -> String {
    marker_for_style_with(style, icon_overrides())
}

fn marker_for_style_with(
    style: &str,
    overrides: &std::collections::BTreeMap<String, IconOverride>,
) -> String {
    let marker = marker_icon();
    let o = overrides.get(marker.name);
    match style {
        // Nerd glyphs are one cell wide where the emoji marker
        // occupied two; keep a trailing space so the marker does
        // not render cramped (custom glyphs included).
        "nerd" => format!(
            "{} ",
            o.and_then(|o| o.nerd.clone())
                .unwrap_or_else(|| marker.nerd.to_string())
        ),
        // In `none` the marker is always "<" (the emoji/nerd
        // overrides above apply to their own styles only).
        "none" => MARKER_NONE.to_string(),
        _ => o
            .and_then(|o| o.emoji.clone())
            .unwrap_or_else(|| marker.emoji.to_string()),
    }
}

/// Per-icon user overrides from `icons.json` (see
/// `settings::icons_path`), keyed by icon name: a replacement
/// emoji and/or Nerd Font glyph. Missing entries fall back to the
/// built-in defaults.
#[derive(Debug, Clone, Default)]
pub struct IconOverride {
    pub emoji: Option<String>,
    pub nerd: Option<String>,
}

fn icon_value(v: &serde_json::Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// Nerd glyph values may be written as a bare hex codepoint
/// (`"f0ac"`, `"0xf0ac"`) instead of the raw glyph character.
fn nerd_value(v: &serde_json::Value) -> Option<String> {
    if let serde_json::Value::String(s) = v {
        let hex = s
            .strip_prefix("0x")
            .or_else(|| s.strip_prefix("0X"))
            .unwrap_or(s);
        if (4..=6).contains(&hex.len())
            && hex.chars().all(|c| c.is_ascii_hexdigit())
            && let Ok(cp) = u32::from_str_radix(hex, 16)
            && let Some(c) = char::from_u32(cp)
        {
            return Some(c.to_string());
        }
        return Some(s.clone());
    }
    None
}

fn load_icon_overrides() -> std::collections::BTreeMap<String, IconOverride> {
    match std::fs::read_to_string(crate::settings::icons_path()) {
        Ok(text) => parse_icon_overrides(&text),
        Err(_) => std::collections::BTreeMap::new(),
    }
}

fn parse_icon_overrides(text: &str) -> std::collections::BTreeMap<String, IconOverride> {
    let mut map = std::collections::BTreeMap::new();
    let Ok(serde_json::Value::Object(obj)) = serde_json::from_str(text) else {
        return map;
    };
    for (key, v) in obj {
        let serde_json::Value::Object(fields) = v else {
            continue;
        };
        let entry = IconOverride {
            emoji: fields.get("emoji").and_then(icon_value),
            nerd: fields.get("nerd").and_then(nerd_value),
        };
        if entry.emoji.is_some() || entry.nerd.is_some() {
            map.insert(key, entry);
        }
    }
    map
}

fn icon_overrides() -> &'static std::collections::BTreeMap<String, IconOverride> {
    static OVERRIDES: std::sync::LazyLock<std::collections::BTreeMap<String, IconOverride>> =
        std::sync::LazyLock::new(load_icon_overrides);
    &OVERRIDES
}

type IconPairs = Vec<(String, String)>;

/// Resolve named user overrides into effective nerd pairs and
/// emoji replacements, falling back to the built-in glyphs.
fn resolve_icons(
    overrides: &std::collections::BTreeMap<String, IconOverride>,
) -> (IconPairs, IconPairs) {
    let mut nerd_pairs: Vec<(String, String)> = Vec::new();
    let mut emoji_replacements: Vec<(String, String)> = Vec::new();
    for icon in ICONS {
        let nerd = overrides
            .get(icon.name)
            .and_then(|o| o.nerd.clone())
            .unwrap_or_else(|| icon.nerd.to_string());
        nerd_pairs.push((icon.emoji.to_string(), nerd));
        if let Some(r) = overrides.get(icon.name).and_then(|o| o.emoji.clone()) {
            emoji_replacements.push((icon.emoji.to_string(), r));
        }
    }
    (nerd_pairs, emoji_replacements)
}

/// Apply an icon style to rendered text: `nerd` swaps known emojis
/// for Nerd Font glyphs, `none` strips them, `emoji` (default)
/// applies any user emoji replacements from `icons.json`.
pub fn apply_icon_style(text: &str, style: &str) -> String {
    apply_icon_style_with(text, style, icon_overrides())
}

fn apply_icon_style_with(
    text: &str,
    style: &str,
    overrides: &std::collections::BTreeMap<String, IconOverride>,
) -> String {
    // (pattern without trailing VS16, replacement), longest first.
    let norm = |s: &str| s.strip_suffix('\u{fe0f}').unwrap_or(s).to_string();
    let mut patterns: Vec<(String, String)> = Vec::new();
    match style {
        "nerd" => {
            for (emoji, g) in resolve_icons(overrides).0 {
                patterns.push((norm(&emoji), g));
            }
        }
        "none" => {
            for icon in ICONS {
                let rep = if icon.name == "alarm" {
                    "·".to_string()
                } else if icon.name == "marker" {
                    marker_for_style_with("none", overrides)
                } else {
                    String::new()
                };
                patterns.push((norm(icon.emoji), rep));
            }
        }
        _ => {
            for (from, to) in resolve_icons(overrides).1 {
                patterns.push((norm(&from), to));
            }
        }
    }
    patterns.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
    // Single pass: match pattern + optional VS16. Nerd glyphs get two
    // spaces when a following space was consumed (emoji are 2 cells,
    // glyphs 1), one otherwise; the marker always gets one trailing
    // space and never consumes. In "none" the alarm keeps a "· "
    // separator; the emoji style consumes nothing.
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let Some((pat, rep)) = patterns
            .iter()
            .find(|(pat, _)| rest.starts_with(pat.as_str()))
        else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        let is_marker = pat == marker_icon().emoji;
        let after = rest[pat.len()..]
            .strip_prefix('\u{fe0f}')
            .unwrap_or(&rest[pat.len()..]);
        let had_space = after.starts_with(' ');
        let consume = had_space && !is_marker && style != "emoji";
        out.push_str(rep);
        if style == "nerd" && is_marker {
            out.push(' ');
        } else if style == "nerd" {
            out.push_str(if had_space { "  " } else { " " });
        } else if style == "none" && rep == "·" {
            out.push(' ');
        }
        rest = if consume { &after[1..] } else { after };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, style: &str) -> String {
        apply_icon_style_with(text, style, &std::collections::BTreeMap::new())
    }

    #[test]
    fn icon_names_are_lowercase_snake_case() {
        for icon in ICONS {
            assert!(
                !icon.name.is_empty()
                    && icon
                        .name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "icon key {:?} is not lowercase snake_case",
                icon.name
            );
        }
    }

    #[test]
    fn icon_style_none_and_nerd() {
        assert_eq!(apply("⏳️ Saat   : 15:19", "none"), "Saat   : 15:19");
        assert_eq!(
            apply("Akşam  : 17:44 ⏰️ 2 sa sonra", "none"),
            "Akşam  : 17:44 · 2 sa sonra"
        );
        assert_eq!(apply("🌐️ Dil", "nerd"), "\u{f0ac}  Dil");
        assert_eq!(apply("🌐️ Dil", "emoji"), "🌐️ Dil");
        assert_eq!(apply("🌐️ Dil", "mono"), "🌐️ Dil");
        // Back/exit icon (menu.back, menu.exit locale strings).
        assert_eq!(apply("🔙️ Çıkış (Q)", "none"), "Çıkış (Q)");
        assert_eq!(apply("🔙️ Çıkış (Q)", "nerd"), "\u{f060}  Çıkış (Q)");
    }

    #[test]
    fn icon_overrides_parsing() {
        let m = parse_icon_overrides(
            r#"{"language": {"emoji": "🌎", "nerd": "\uf0ac"}, "region": {"nerd": "f041"}, "marker": {}}"#,
        );
        assert_eq!(m["language"].emoji.as_deref(), Some("🌎"));
        assert_eq!(m["language"].nerd.as_deref(), Some("\u{f0ac}"));
        assert_eq!(m["region"].nerd.as_deref(), Some("\u{f041}"));
        assert!(!m.contains_key("marker")); // empty entry dropped
        assert!(parse_icon_overrides("{invalid").is_empty());
        assert!(parse_icon_overrides("[]").is_empty());
    }

    #[test]
    fn named_icon_overrides_resolve() {
        let mut map = std::collections::BTreeMap::new();
        map.insert(
            "language".to_string(),
            IconOverride {
                emoji: Some("🩺".to_string()),
                nerd: Some("\u{f0ac}".to_string()),
            },
        );
        let (pairs, replacements) = resolve_icons(&map);
        assert!(pairs.iter().any(|(e, g)| e == "🌐" && g == "\u{f0ac}"));
        assert!(replacements.iter().any(|(e, r)| e == "🌐" && r == "🩺"));
    }

    #[test]
    fn marker_override_from_icons_json() {
        let mut m = std::collections::BTreeMap::new();
        m.insert(
            "marker".to_string(),
            IconOverride {
                emoji: Some(">>>".to_string()),
                nerd: Some("★".to_string()),
            },
        );
        let custom = |style: &str| apply_icon_style_with("Akşam : 17:37 ◀", style, &m);
        assert_eq!(custom("emoji"), "Akşam : 17:37 >>>");
        assert_eq!(custom("nerd"), "Akşam : 17:37 ★ ");
        assert_eq!(custom("none"), "Akşam : 17:37 <");
        assert_eq!(marker_icon().name, "marker");
    }

    #[test]
    fn marker_for_style_defaults() {
        let none = &std::collections::BTreeMap::new();
        assert_eq!(marker_for_style_with("emoji", none), "◀");
        assert_eq!(marker_for_style_with("nerd", none), "\u{f053} ");
        assert_eq!(marker_for_style_with("none", none), "<");
    }

    #[test]
    fn icon_marker_styles() {
        assert_eq!(apply("Akşam : 17:37 ◀", "nerd"), "Akşam : 17:37 \u{f053} ");
        assert_eq!(apply("Akşam : 17:37 ◀", "none"), "Akşam : 17:37 <");
        assert_eq!(apply("Akşam : 17:37 ◀", "emoji"), "Akşam : 17:37 ◀");
    }
}
