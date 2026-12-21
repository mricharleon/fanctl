//! Evaluación de reglas por umbrales con seguimiento de duración (puro).

use crate::config::{Condition, Op, Rule};
use crate::hardware::TempReading;
use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct RulesState {
    satisfied_since: HashMap<usize, u64>,
}

impl RulesState {
    pub fn new() -> Self {
        Self::default()
    }
}

/// ¿Se cumple la condición de la regla según las lecturas actuales?
pub fn condition_met(cond: &Condition, temps: &[TempReading]) -> bool {
    let Some(reading) = temps.iter().find(|t| t.sensor == cond.sensor) else {
        return false;
    };
    let value = reading.celsius as f64;
    match cond.op {
        Op::Below => value < cond.value,
        Op::Above => value > cond.value,
    }
}

/// Evalúa las reglas en orden declarativo. Devuelve el índice de la primera
/// regla cuya condición se cumple Y cuya duración (for_secs) se completó.
/// Las reglas deshabilitadas o con condición no cumplida reinician su timer.
/// Una regla con condición cumplida pero duración pendiente NO bloquea a las
/// siguientes (se busca la primera "plenamente satisfecha").
pub fn evaluate(
    rules: &[Rule],
    temps: &[TempReading],
    state: &mut RulesState,
    now_ms: u64,
) -> Option<usize> {
    for (idx, rule) in rules.iter().enumerate() {
        if !rule.enabled {
            state.satisfied_since.remove(&idx);
            continue;
        }
        if condition_met(&rule.condition, temps) {
            let entry = state.satisfied_since.entry(idx).or_insert(now_ms);
            let required_ms = rule.condition.for_secs.unwrap_or(0).saturating_mul(1000);
            if now_ms.saturating_sub(*entry) >= required_ms {
                return Some(idx);
            }
        } else {
            state.satisfied_since.remove(&idx);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, Condition, Op, Rule};

    fn rule(name: &str, op: Op, value: f64, for_secs: Option<u64>) -> Rule {
        Rule {
            name: name.into(),
            enabled: true,
            condition: Condition {
                sensor: "CPU".into(),
                op,
                value,
                for_secs,
            },
            action: Action::Auto,
        }
    }

    fn cpu_temp(c: f32) -> Vec<TempReading> {
        vec![TempReading {
            sensor: "CPU".into(),
            celsius: c,
        }]
    }

    #[test]
    fn immediate_rule_without_duration() {
        let rules = vec![rule("r", Op::Above, 80.0, None)];
        let mut state = RulesState::new();
        assert_eq!(evaluate(&rules, &cpu_temp(85.0), &mut state, 0), Some(0));
        assert_eq!(evaluate(&rules, &cpu_temp(70.0), &mut state, 0), None);
    }

    #[test]
    fn duration_must_elapse() {
        let rules = vec![rule("r", Op::Below, 60.0, Some(300))];
        let mut state = RulesState::new();
        assert_eq!(evaluate(&rules, &cpu_temp(50.0), &mut state, 0), None);
        assert_eq!(evaluate(&rules, &cpu_temp(50.0), &mut state, 299_000), None);
        assert_eq!(
            evaluate(&rules, &cpu_temp(50.0), &mut state, 300_000),
            Some(0)
        );
    }

    #[test]
    fn duration_resets_when_condition_breaks() {
        let rules = vec![rule("r", Op::Below, 60.0, Some(300))];
        let mut state = RulesState::new();
        assert_eq!(evaluate(&rules, &cpu_temp(50.0), &mut state, 0), None);
        assert_eq!(evaluate(&rules, &cpu_temp(70.0), &mut state, 100_000), None); // rompe -> reset
        assert_eq!(evaluate(&rules, &cpu_temp(50.0), &mut state, 200_000), None); // reinicia timer
        assert_eq!(
            evaluate(&rules, &cpu_temp(50.0), &mut state, 500_000),
            Some(0)
        ); // 300s completos tras reinicio
    }

    #[test]
    fn first_fully_satisfied_rule_wins() {
        let rules = vec![
            rule("alto", Op::Above, 80.0, Some(300)), // pending duración
            rule("inmediato", Op::Above, 90.0, None), // se cumple ya
        ];
        let mut state = RulesState::new();
        assert_eq!(evaluate(&rules, &cpu_temp(95.0), &mut state, 0), Some(1));
    }

    #[test]
    fn disabled_rules_are_skipped() {
        let mut r = rule("r", Op::Above, 80.0, None);
        r.enabled = false;
        let rules = vec![r];
        let mut state = RulesState::new();
        assert_eq!(evaluate(&rules, &cpu_temp(95.0), &mut state, 0), None);
    }

    #[test]
    fn missing_sensor_does_not_match() {
        let rules = vec![rule("r", Op::Above, 80.0, None)];
        let mut state = RulesState::new();
        let temps = vec![TempReading {
            sensor: "GPU".into(),
            celsius: 95.0,
        }];
        assert_eq!(evaluate(&rules, &temps, &mut state, 0), None);
    }
}
