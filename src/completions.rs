use crate::{Args, language, prayer, settings};
use std::path::PathBuf;

pub(crate) fn completion_command() -> clap::Command {
    // Attach concrete value lists so shells can complete them
    // (method/madhab/lang/timezone names) instead of free text.
    use clap::builder::PossibleValuesParser;
    static LANG_CODES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        language::get_available_languages()
            .into_iter()
            .map(|(code, _)| code)
            .collect()
    });
    static TIMEZONES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        chrono_tz::TZ_VARIANTS
            .iter()
            .map(|tz| tz.to_string())
            .collect()
    });
    static PROFILES: std::sync::LazyLock<Vec<String>> =
        std::sync::LazyLock::new(settings::list_profiles);
    let lang_values: Vec<&'static str> = LANG_CODES.iter().map(String::as_str).collect();
    let timezone_values: Vec<&'static str> = TIMEZONES.iter().map(String::as_str).collect();
    let profile_values: Vec<&'static str> = PROFILES.iter().map(String::as_str).collect();
    <Args as clap::CommandFactory>::command()
        .mut_arg("load", |a| {
            a.value_parser(PossibleValuesParser::new(profile_values.clone()))
        })
        .mut_arg("delete_profile", |a| {
            a.value_parser(PossibleValuesParser::new(profile_values))
        })
        .mut_arg("method", |a| {
            a.value_parser(PossibleValuesParser::new(
                prayer::METHODS.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            ))
        })
        .mut_arg("madhab", |a| {
            a.value_parser(PossibleValuesParser::new(
                prayer::MADHABS.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            ))
        })
        .mut_arg("lang", |a| {
            a.value_parser(PossibleValuesParser::new(lang_values))
        })
        .mut_arg("icon_style", |a| {
            a.value_parser(PossibleValuesParser::new(["emoji", "nerd", "none"]))
        })
        .mut_arg("high_latitude_rule", |a| {
            a.value_parser(PossibleValuesParser::new(
                prayer::HIGH_LATITUDE_RULES
                    .iter()
                    .map(|(n, _)| *n)
                    .collect::<Vec<_>>(),
            ))
        })
        .mut_arg("rounding", |a| {
            a.value_parser(PossibleValuesParser::new(prayer::ROUNDING_NAMES))
        })
        .mut_arg("shafaq", |a| {
            a.value_parser(PossibleValuesParser::new(["general", "ahmer", "abyad"]))
        })
        .mut_arg("time_format", |a| {
            a.value_parser(PossibleValuesParser::new(["24h", "12h"]))
        })
        .mut_arg("calendar", |a| {
            a.value_parser(PossibleValuesParser::new([
                "gregorian",
                "hijri",
                "hijri_tabular",
            ]))
        })
        .mut_arg("date_format", |a| {
            a.value_parser(PossibleValuesParser::new([
                "short",
                "unpadded",
                "long",
                "long_abbrev",
                "iso",
            ]))
        })
        .mut_arg("prayers", |a| {
            a.value_parser(PossibleValuesParser::new(prayer::ALL_PRAYER_KEYS))
        })
        .mut_arg("timezone", |a| {
            a.value_parser(PossibleValuesParser::new(timezone_values))
        })
}

/// Regenerate the installed shell completion files (same paths as
/// install.sh) so profile completion stays fresh after a profile
/// is saved or deleted. Best-effort: failures are ignored.
pub(crate) fn refresh_shell_completions() {
    let shell_name = std::env::var("SHELL").unwrap_or_default();
    let shell_base = shell_name.rsplit('/').next().unwrap_or("");
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let Some(home) = home else { return };
    let (shell, paths): (clap_complete::Shell, Vec<std::path::PathBuf>) = match shell_base {
        "bash" => {
            let base = std::env::var_os("XDG_DATA_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".local/share"));
            (
                clap_complete::Shell::Bash,
                vec![base.join("bash-completion/completions/adhan-cli")],
            )
        }
        "zsh" => {
            let mut v = vec![home.join(".zsh/completions/_adhan-cli")];
            let omz = home.join(".oh-my-zsh");
            if omz.is_dir() {
                let _ = std::fs::create_dir_all(omz.join("custom/completions"));
                v.push(omz.join("custom/completions/_adhan-cli"));
            }
            (clap_complete::Shell::Zsh, v)
        }
        "fish" => {
            let base = std::env::var_os("XDG_CONFIG_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            (
                clap_complete::Shell::Fish,
                vec![base.join("fish/completions/adhan-cli.fish")],
            )
        }
        _ => return,
    };
    for path in &paths {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::File::create(path) {
            let mut cmd = completion_command();
            clap_complete::generate(shell, &mut cmd, "adhan-cli", &mut file);
        }
    }
    if shell_base == "zsh" {
        // Drop compinit dumps so the new completion is picked up.
        if let Ok(entries) = std::fs::read_dir(&home) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with(".zcompdump") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// Split a `default_args` string into CLI tokens, respecting single
/// quotes, double quotes, and backslash escapes.
pub(crate) fn split_default_args(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                } else {
                    current.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        in_token = true;
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                }
                _ => {
                    current.push(c);
                    in_token = true;
                }
            },
        }
    }
    if in_token {
        tokens.push(current);
    }
    tokens
}

/// Prepend the settings file's `default_args` tokens to the real
/// command line (later user arguments win via `args_override_self`).
/// Honors `--config-file` and `--load`/`--profile` in the actual
/// arguments; unreadable/missing files mean no defaults.
pub(crate) fn argv_with_defaults() -> Vec<String> {
    let args: Vec<String> = std::env::args().collect();
    let mut config_file: Option<PathBuf> = None;
    let mut profile_name: Option<String> = None;
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--config-file=") {
            config_file = Some(PathBuf::from(v));
        } else if a == "--config-file" {
            config_file = it.next().map(PathBuf::from);
        } else if let Some(v) = a
            .strip_prefix("--load=")
            .or_else(|| a.strip_prefix("--profile="))
        {
            profile_name = Some(v.to_string());
        } else if a == "--load" || a == "--profile" {
            profile_name = it.next().cloned();
        }
    }
    let path = if let Some(file) = config_file {
        file
    } else if let Some(name) = profile_name.as_deref() {
        match settings::profile_path(name) {
            Some(p) => p,
            None => return args,
        }
    } else {
        settings::get_settings_path(None)
    };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let defaults = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("default_args")
                .and_then(|d| d.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    let tokens = split_default_args(&defaults);
    if tokens.is_empty() || args.is_empty() {
        return args;
    }
    let mut out = Vec::with_capacity(args.len() + tokens.len());
    out.push(args[0].clone());
    out.extend(tokens);
    out.extend(args.into_iter().skip(1));
    out
}

#[cfg(test)]
mod tests {
    use super::split_default_args;

    #[test]
    fn split_default_args_handles_quotes_and_escapes() {
        assert_eq!(
            split_default_args(r#"-t --output-dir "/tmp/my dir" --city 'New York'"#),
            vec!["-t", "--output-dir", "/tmp/my dir", "--city", "New York"]
        );
        assert_eq!(
            split_default_args(r#"--city San\ Francisco --indent=2"#),
            vec!["--city", "San Francisco", "--indent=2"]
        );
        assert_eq!(split_default_args(r#"  --city ""  "#), vec!["--city", ""]);
        assert!(split_default_args("   ").is_empty());
    }
}
