//! Config persistente en TOML (~/.config/fanctl/config.toml).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Below,
    Above,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Action {
    Auto,
    Rpm { rpm: f64 },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Condition {
    pub sensor: String,
    pub op: Op,
    pub value: f64,
    #[serde(default)]
    pub for_secs: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Rule {
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub condition: Condition,
    pub action: Action,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CurvePoint {
    pub temp: f64,
    pub rpm: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct CurveConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub points: Vec<CurvePoint>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GlobalConfig {
    #[serde(default = "default_poll")]
    pub poll_interval_ms: u64,
    #[serde(default = "default_sensor")]
    pub sensor: String,
    #[serde(default = "default_min_rpm")]
    pub min_rpm: f64,
    #[serde(default = "default_critical")]
    pub critical_temp: f64,
    #[serde(default = "default_deadband")]
    pub deadband_rpm: f64,
    #[serde(default = "default_fallback")]
    pub fallback: String,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            poll_interval_ms: default_poll(),
            sensor: default_sensor(),
            min_rpm: default_min_rpm(),
            critical_temp: default_critical(),
            deadband_rpm: default_deadband(),
            fallback: default_fallback(),
        }
    }
}

fn default_poll() -> u64 {
    2000
}
fn default_sensor() -> String {
    "CPU".into()
}
fn default_min_rpm() -> f64 {
    1200.0
}
fn default_critical() -> f64 {
    95.0
}
fn default_deadband() -> f64 {
    150.0
}
fn default_fallback() -> String {
    "auto".into()
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Config {
    #[serde(default)]
    pub global: GlobalConfig,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub curve: CurveConfig,
}

impl Config {
    pub fn default_path() -> PathBuf {
        let base = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                PathBuf::from(home).join(".config")
            });
        base.join("fanctl").join("config.toml")
    }

    pub fn load(path: &Path) -> Result<Config> {
        if !path.exists() {
            return Ok(Config::default());
        }
        let text =
            fs::read_to_string(path).with_context(|| format!("leyendo {}", path.display()))?;
        match toml::from_str::<Config>(&text) {
            Ok(cfg) => Ok(cfg),
            Err(e) => {
                let backup = path.with_extension("toml.corrupt");
                match fs::copy(path, &backup) {
                    Ok(_) => eprintln!(
                        "config corrupta ({e}); respaldo en {} y usando defaults",
                        backup.display()
                    ),
                    Err(copy_err) => eprintln!(
                        "config corrupta ({e}); no se pudo crear el respaldo de {}: {copy_err}",
                        path.display()
                    ),
                }
                Ok(Config::default())
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creando {}", parent.display()))?;
        }
        let text = toml::to_string_pretty(self).context("serializando config")?;
        fs::write(path, text).with_context(|| format!("escribiendo {}", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample_toml() -> &'static str {
        r#"
[global]
poll_interval_ms = 2000
sensor = "CPU"
min_rpm = 1200
critical_temp = 95
deadband_rpm = 200
fallback = "auto"

[[rules]]
name = "silencioso"
enabled = true
condition = { sensor = "CPU", op = "below", value = 60, for_secs = 300 }
action = { type = "auto" }

[[rules]]
name = "refuerzo"
condition = { sensor = "CPU", op = "above", value = 85 }
action = { type = "rpm", rpm = 5000 }

[curve]
enabled = false
points = [
  { temp = 40, rpm = 2000 },
  { temp = 70, rpm = 4000 },
]
"#
    }

    #[test]
    fn parses_full_sample() {
        let cfg: Config = toml::from_str(sample_toml()).unwrap();
        assert_eq!(cfg.rules.len(), 2);
        assert_eq!(cfg.rules[0].action, Action::Auto);
        assert_eq!(cfg.rules[1].action, Action::Rpm { rpm: 5000.0 });
        assert_eq!(cfg.rules[0].condition.op, Op::Below);
        assert_eq!(cfg.rules[0].condition.for_secs, Some(300));
        assert_eq!(cfg.rules[1].condition.for_secs, None);
        assert!(cfg.rules[1].enabled); // default true cuando se omite
        assert_eq!(cfg.curve.points.len(), 2);
        assert_eq!(cfg.global.sensor, "CPU");
        assert_eq!(cfg.global.deadband_rpm, 200.0);
    }

    #[test]
    fn empty_toml_uses_real_defaults() {
        let cfg: Config = toml::from_str("").unwrap();
        assert_eq!(cfg.global.poll_interval_ms, 2000);
        assert_eq!(cfg.global.sensor, "CPU");
        assert_eq!(cfg.global.min_rpm, 1200.0);
        assert_eq!(cfg.global.critical_temp, 95.0);
        assert_eq!(cfg.global.deadband_rpm, 150.0);
        assert_eq!(cfg.global.fallback, "auto");
        assert!(cfg.rules.is_empty());
        assert!(!cfg.curve.enabled);
    }

    #[test]
    fn roundtrip_preserves_config() {
        let cfg: Config = toml::from_str(sample_toml()).unwrap();
        let s = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn load_missing_file_returns_defaults() {
        let dir = std::env::temp_dir().join("fanctl_test_missing");
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.global.poll_interval_ms, 2000);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_corrupt_file_backs_up_and_returns_defaults() {
        let dir = std::env::temp_dir().join("fanctl_test_corrupt");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(&path, "esto = = no es toml válido [[[ ").unwrap();
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.global.poll_interval_ms, 2000); // defaults
                                                       // backup creado
        let backup = dir.join("config.toml.corrupt");
        assert!(backup.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_then_load_roundtrips_on_disk() {
        let dir = std::env::temp_dir().join("fanctl_test_save");
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let mut cfg: Config = toml::from_str(sample_toml()).unwrap();
        cfg.rules[0].name = "renombrada".into();
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.rules[0].name, "renombrada");
        let _ = fs::remove_dir_all(&dir);
    }
}
