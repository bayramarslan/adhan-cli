use super::paths::get_settings_path;
use std::path::{Path, PathBuf};

/// next to the default settings file.
pub fn profiles_dir() -> PathBuf {
    get_settings_path(None)
        .parent()
        .map(|p| p.join("profiles"))
        .unwrap_or_else(|| PathBuf::from("profiles"))
}

/// Valid profile names: 1-32 chars of lowercase letters, digits,
/// `-` or `_`, not starting with `-`/`_`. Returns the normalized
/// (lowercase) name.
pub fn normalize_profile_name(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let valid = !lower.is_empty()
        && lower.len() <= 32
        && lower
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && lower
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    valid.then_some(lower)
}

pub fn profile_path(name: &str) -> Option<PathBuf> {
    profile_path_in(&profiles_dir(), name)
}

pub fn profile_path_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let normalized = normalize_profile_name(name)?;
    Some(dir.join(format!("{normalized}.json")))
}

/// Sorted names of existing profiles.
pub fn list_profiles() -> Vec<String> {
    list_profiles_in(&profiles_dir())
}

pub fn list_profiles_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if path.extension().is_some_and(|x| x == "json")
                    && path.file_stem().and_then(|s| s.to_str()) != Some("update-state")
                {
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(normalize_profile_name)
                } else {
                    None
                }
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names.dedup();
    names
}
