//! Motor de control: modos, decisión pura, snapshot y comandos.

pub mod controller;
pub mod curve;
pub mod rules;
pub mod safety;

use crate::config::{Action, Config};
use crate::engine::curve::interpolate;
use crate::engine::rules::RulesState;
use crate::engine::safety::{clamp_rpm, exceeds_critical};
use crate::hardware::{FanReading, TempReading};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Auto,
    Manual,
    Rules,
    Curve,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FanAction {
    Auto,
    Rpm(Vec<f32>),
    Hold,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub action: FanAction,
    pub active_rule: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub fans: Vec<FanReading>,
    pub temps: Vec<TempReading>,
    pub mode: Mode,
    pub active_rule: Option<String>,
    pub manual_rpm: Option<f32>,
    pub status: String,
    pub temp_history: Vec<f64>,
    pub rpm_history: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    SetMode(Mode),
    SetManualRpm(f32),
    UpdateConfig(Config),
}

/// Clampa un RPM a [min_rpm, máx del fan] por fan. Fuente única de verdad para
/// `decide()` y el preview de curva de la TUI (los tabs deben acordar en qué se
/// comanda realmente). El bound inferior se acota por fan (lo = min(min_rpm,
/// max_rpm)) para que clamp nunca reciba min > max (config degenerada
/// min_rpm > max_rpm paniquea f64::clamp).
pub fn clamp_rpm_for_fans(config: &Config, fans: &[FanReading], rpm: f64) -> Vec<f32> {
    fans.iter()
        .map(|f| {
            let lo = config.global.min_rpm.min(f.max_rpm as f64);
            clamp_rpm(rpm, lo, f.max_rpm as f64) as f32
        })
        .collect()
}

/// Decisión pura: dado el modo, config, lecturas y estado, ¿qué hacer?
pub fn decide(
    mode: Mode,
    config: &Config,
    temps: &[TempReading],
    fans: &[FanReading],
    rules_state: &mut RulesState,
    manual_rpm: Option<f32>,
    now_ms: u64,
) -> Decision {
    // 1. Failsafe: temp crítica -> siempre auto, sin importar el modo.
    if exceeds_critical(temps, &config.global.sensor, config.global.critical_temp) {
        return Decision {
            action: FanAction::Auto,
            active_rule: None,
        };
    }

    let sensor_temp = temps
        .iter()
        .find(|t| t.sensor == config.global.sensor)
        .map(|t| t.celsius as f64);

    match mode {
        Mode::Auto => Decision {
            action: FanAction::Auto,
            active_rule: None,
        },
        Mode::Manual => match manual_rpm {
            Some(rpm) => Decision {
                action: FanAction::Rpm(clamp_rpm_for_fans(config, fans, rpm as f64)),
                active_rule: None,
            },
            None => Decision {
                action: FanAction::Hold,
                active_rule: None,
            },
        },
        Mode::Rules => match rules::evaluate(&config.rules, temps, rules_state, now_ms) {
            Some(idx) => {
                let rule = &config.rules[idx];
                let action = match &rule.action {
                    Action::Auto => FanAction::Auto,
                    Action::Rpm { rpm } => FanAction::Rpm(clamp_rpm_for_fans(config, fans, *rpm)),
                };
                Decision {
                    action,
                    active_rule: Some(rule.name.clone()),
                }
            }
            None => fallback(config, sensor_temp, fans),
        },
        Mode::Curve => match (config.curve.enabled, sensor_temp) {
            (true, Some(temp)) => match interpolate(&config.curve.points, temp) {
                Some(rpm) => Decision {
                    action: FanAction::Rpm(clamp_rpm_for_fans(config, fans, rpm)),
                    active_rule: None,
                },
                None => Decision {
                    action: FanAction::Auto,
                    active_rule: None,
                },
            },
            _ => Decision {
                action: FanAction::Auto,
                active_rule: None,
            },
        },
    }
}

/// Acción cuando ninguna regla aplica (modo Rules): curva (si fallback=curve) o auto.
fn fallback(config: &Config, sensor_temp: Option<f64>, fans: &[FanReading]) -> Decision {
    if config.global.fallback == "curve" && config.curve.enabled {
        if let Some(temp) = sensor_temp {
            if let Some(rpm) = interpolate(&config.curve.points, temp) {
                return Decision {
                    action: FanAction::Rpm(clamp_rpm_for_fans(config, fans, rpm)),
                    active_rule: None,
                };
            }
        }
    }
    Decision {
        action: FanAction::Auto,
        active_rule: None,
    }
}

#[cfg(test)]
mod decide_tests {
    use super::*;
    use crate::config::{Action, Config, CurveConfig, CurvePoint, GlobalConfig, Rule};
    use crate::hardware::{FanMode, FanReading};

    fn fan(max: f32) -> FanReading {
        FanReading {
            index: 0,
            actual_rpm: 0.0,
            target_rpm: 0.0,
            min_rpm: 1200.0,
            max_rpm: max,
            mode: FanMode::Auto,
        }
    }

    fn cpu(c: f32) -> Vec<TempReading> {
        vec![TempReading {
            sensor: "CPU".into(),
            celsius: c,
        }]
    }

    fn config_with_rules(rules: Vec<Rule>) -> Config {
        Config {
            global: GlobalConfig::default(),
            rules,
            curve: CurveConfig::default(),
        }
    }

    #[test]
    fn auto_mode_returns_auto() {
        let cfg = config_with_rules(vec![]);
        let mut state = RulesState::new();
        let d = decide(
            Mode::Auto,
            &cfg,
            &cpu(50.0),
            &[fan(5000.0)],
            &mut state,
            None,
            0,
        );
        assert_eq!(d.action, FanAction::Auto);
    }

    #[test]
    fn manual_mode_clamps_rpm() {
        let cfg = config_with_rules(vec![]);
        let mut state = RulesState::new();
        let d = decide(
            Mode::Manual,
            &cfg,
            &cpu(50.0),
            &[fan(5000.0)],
            &mut state,
            Some(6000.0),
            0,
        );
        assert_eq!(d.action, FanAction::Rpm(vec![5000.0])); // clamp max
        let d = decide(
            Mode::Manual,
            &cfg,
            &cpu(50.0),
            &[fan(5000.0)],
            &mut state,
            Some(500.0),
            0,
        );
        assert_eq!(d.action, FanAction::Rpm(vec![1200.0])); // clamp min
    }

    #[test]
    fn manual_without_rpm_holds() {
        let cfg = config_with_rules(vec![]);
        let mut state = RulesState::new();
        let d = decide(
            Mode::Manual,
            &cfg,
            &cpu(50.0),
            &[fan(5000.0)],
            &mut state,
            None,
            0,
        );
        assert_eq!(d.action, FanAction::Hold);
    }

    #[test]
    fn critical_temp_forces_auto_over_everything() {
        let cfg = config_with_rules(vec![]);
        let mut state = RulesState::new();
        let d = decide(
            Mode::Manual,
            &cfg,
            &cpu(96.0),
            &[fan(5000.0)],
            &mut state,
            Some(4000.0),
            0,
        );
        assert_eq!(d.action, FanAction::Auto);
    }

    #[test]
    fn rules_mode_applies_matching_rule() {
        let r = Rule {
            name: "refuerzo".into(),
            enabled: true,
            condition: crate::config::Condition {
                sensor: "CPU".into(),
                op: crate::config::Op::Above,
                value: 85.0,
                for_secs: None,
            },
            action: Action::Rpm { rpm: 4500.0 },
        };
        let cfg = config_with_rules(vec![r]);
        let mut state = RulesState::new();
        let d = decide(
            Mode::Rules,
            &cfg,
            &cpu(90.0),
            &[fan(5000.0)],
            &mut state,
            None,
            0,
        );
        assert_eq!(d.action, FanAction::Rpm(vec![4500.0]));
        assert_eq!(d.active_rule, Some("refuerzo".into()));
    }

    #[test]
    fn rules_mode_falls_back_to_auto() {
        let cfg = config_with_rules(vec![]);
        let mut state = RulesState::new();
        let d = decide(
            Mode::Rules,
            &cfg,
            &cpu(50.0),
            &[fan(5000.0)],
            &mut state,
            None,
            0,
        );
        assert_eq!(d.action, FanAction::Auto);
    }

    #[test]
    fn manual_with_min_rpm_above_fan_max_caps_at_fan_max() {
        let mut cfg = config_with_rules(vec![]);
        cfg.global.min_rpm = 6000.0;
        let mut state = RulesState::new();
        // min_rpm (6000) > max_rpm del fan (5000): lo = min(6000, 5000) = 5000;
        // clamp(3000, 5000, 5000) = 5000. Sin el bound por fan, clamp paniquea.
        let d = decide(
            Mode::Manual,
            &cfg,
            &cpu(50.0),
            &[fan(5000.0)],
            &mut state,
            Some(3000.0),
            0,
        );
        assert_eq!(d.action, FanAction::Rpm(vec![5000.0]));
    }

    #[test]
    fn clamp_rpm_for_fans_applies_min_and_max() {
        let cfg = config_with_rules(vec![]);
        // min_rpm default 1200: 0 se clampa a 1200; 9000 al máx del fan (5000).
        assert_eq!(clamp_rpm_for_fans(&cfg, &[fan(5000.0)], 0.0), vec![1200.0]);
        assert_eq!(
            clamp_rpm_for_fans(&cfg, &[fan(5000.0)], 9000.0),
            vec![5000.0]
        );
    }

    #[test]
    fn curve_mode_below_first_point_returns_auto() {
        // Escenario real: curva 55°→0 con CPU a 42° → la curva no aplica →
        // Auto (macOS controla; los ventiladores pueden parar en frío).
        let mut cfg = config_with_rules(vec![]);
        cfg.curve = CurveConfig {
            enabled: true,
            points: vec![
                CurvePoint {
                    temp: 55.0,
                    rpm: 0.0,
                },
                CurvePoint {
                    temp: 70.0,
                    rpm: 3000.0,
                },
            ],
        };
        let mut state = RulesState::new();
        let d = decide(
            Mode::Curve,
            &cfg,
            &cpu(42.0),
            &[fan(5000.0)],
            &mut state,
            None,
            0,
        );
        assert_eq!(d.action, FanAction::Auto);
    }

    #[test]
    fn curve_mode_interpolates_and_clamps() {
        let mut cfg = config_with_rules(vec![]);
        cfg.curve = CurveConfig {
            enabled: true,
            points: vec![
                CurvePoint {
                    temp: 40.0,
                    rpm: 2000.0,
                },
                CurvePoint {
                    temp: 80.0,
                    rpm: 6000.0,
                },
            ],
        };
        let mut state = RulesState::new();
        let d = decide(
            Mode::Curve,
            &cfg,
            &cpu(60.0),
            &[fan(5000.0)],
            &mut state,
            None,
            0,
        );
        assert_eq!(d.action, FanAction::Rpm(vec![4000.0])); // midpoint
        let d = decide(
            Mode::Curve,
            &cfg,
            &cpu(60.0),
            &[fan(3000.0)],
            &mut state,
            None,
            0,
        );
        assert_eq!(d.action, FanAction::Rpm(vec![3000.0])); // clamp max
    }
}
