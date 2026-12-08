//! Config file + rules file discovery and loading.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_derive::Deserialize;

use crate::report::Format;
use crate::stats::default_stats_path;
use slopcheck_core::{Rules, Severity};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    rules: Option<String>,
    min_severity: Option<String>,
    stats_file: Option<String>,
    stats: Option<bool>,
    include_quotes: Option<bool>,
}

pub struct Settings {
    pub rules_path: PathBuf,
    pub use_default_pos_additions: bool,
    pub min_severity: Severity,
    pub max_findings: Option<usize>,
    pub format: crate::report::Format,
    pub include_quotes: bool,
    pub stats: bool,
    pub stats_file: PathBuf,
}

pub fn home_dir() -> Result<PathBuf, String> {
    dirs::home_dir()
        .or_else(|| env::var_os("HOME").map(PathBuf::from))
        .ok_or_else(|| "cannot determine home directory".to_string())
}

/// $XDG_CONFIG_HOME if set, else ~/.config.
fn config_base(home: &Path) -> PathBuf {
    match env::var_os("XDG_CONFIG_HOME") {
        Some(v) if !v.is_empty() && Path::new(&v).is_absolute() => PathBuf::from(v),
        _ => home.join(".config"),
    }
}

fn default_config_path(home: &Path) -> PathBuf {
    config_base(home).join("slopcheck/config.toml")
}

/// The built-in default rules path per spec.
pub fn default_rules_path(home: &Path) -> PathBuf {
    config_base(home).join("slopcheck/rules.toml")
}

fn read_config(path: &Path) -> Result<ConfigFile, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read config file {}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("cannot parse config file {}: {e}", path.display()))
}

fn parse_severity(s: &str) -> Result<Severity, String> {
    match s {
        "info" => Ok(Severity::Info),
        "warn" => Ok(Severity::Warn),
        "error" => Ok(Severity::Error),
        other => Err(format!(
            "invalid min-severity `{other}` (expected info|warn|error)"
        )),
    }
}

/// Resolve effective settings: CLI flags override the config file, the config
/// file overrides the built-in defaults. Absent config is fine.
pub fn resolve(cli: &crate::Cli) -> Result<Settings, String> {
    let home = home_dir()?;

    let config = match &cli.config {
        Some(p) => Some(read_config(p)?),
        None => {
            let p = default_config_path(&home);
            if p.exists() {
                Some(read_config(&p)?)
            } else {
                None
            }
        }
    };
    let cfg = config.unwrap_or_default();

    let rules_path = match (&cli.rules, &cfg.rules) {
        (Some(p), _) => p.clone(),
        (None, Some(p)) => PathBuf::from(p),
        (None, None) => default_rules_path(&home),
    };

    let min_severity = if let Some(s) = &cli.min_severity {
        (*s).into()
    } else if let Some(s) = &cfg.min_severity {
        parse_severity(s)?
    } else {
        Severity::Warn
    };

    let stats = !cli.no_stats && cfg.stats.unwrap_or(true);
    let stats_file = match (&cli.stats_file, &cfg.stats_file) {
        (Some(p), _) => p.clone(),
        (None, Some(p)) => PathBuf::from(p),
        (None, None) => default_stats_path(&home),
    };

    Ok(Settings {
        rules_path,
        // The optional sibling is part of the built-in deployment. An
        // explicit rules path is an exact, focused ruleset (including when a
        // caller explicitly selects rules-pos.toml).
        use_default_pos_additions: cli.rules.is_none() && cfg.rules.is_none(),
        min_severity,
        max_findings: cli.max_findings,
        format: cli.format.unwrap_or(Format::Text),
        include_quotes: cli.include_quotes || cfg.include_quotes.unwrap_or(false),
        stats,
        stats_file,
    })
}

/// Read and compile the configured rules. File I/O and optional sibling
/// discovery belong to the CLI; the core receives only TOML or parsed Rules.
pub fn load_rules(settings: &Settings) -> Result<Rules, String> {
    fn load(path: &Path) -> Result<Rules, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("cannot read rules file {}: {e}", path.display()))?;
        Rules::from_toml(&text).map_err(|e| {
            if let Some(detail) = e.strip_prefix("cannot parse rules TOML: ") {
                format!("cannot parse rules file {}: {detail}", path.display())
            } else {
                format!("{}: {e}", path.display())
            }
        })
    }

    let rules = load(&settings.rules_path)?;
    if !settings.use_default_pos_additions {
        return Ok(rules);
    }

    let additions = settings.rules_path.with_file_name("rules-pos.toml");
    if additions.exists() {
        rules.merge(load(&additions)?).map_err(|e| {
            format!(
                "{} and {}: {e}",
                settings.rules_path.display(),
                additions.display()
            )
        })
    } else {
        Ok(rules)
    }
}
