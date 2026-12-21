//! Controller: orquesta hardware + motor + historial. Testeable con MockHardware.

use crate::config::Config;
use crate::engine::rules::RulesState;
use crate::engine::{decide, Command, FanAction, Mode, Snapshot};
use crate::hardware::{FanHardware, FanMode};
use std::collections::VecDeque;

const HISTORY_LEN: usize = 150;

pub struct Controller<H: FanHardware> {
    hardware: H,
    config: Config,
    mode: Mode,
    manual_rpm: Option<f32>,
    rules_state: RulesState,
    temp_history: VecDeque<f64>,
    rpm_history: Vec<VecDeque<f64>>,
}

impl<H: FanHardware> Controller<H> {
    pub fn new(hardware: H, config: Config) -> Self {
        let fan_count = hardware.fan_count();
        let rpm_history = vec![VecDeque::new(); fan_count];
        Controller {
            hardware,
            config,
            mode: Mode::Auto,
            manual_rpm: None,
            rules_state: RulesState::new(),
            temp_history: VecDeque::new(),
            rpm_history,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn hardware(&self) -> &H {
        &self.hardware
    }

    pub fn hardware_mut(&mut self) -> &mut H {
        &mut self.hardware
    }

    pub fn apply_command(&mut self, cmd: Command) {
        match cmd {
            Command::SetMode(m) => {
                self.mode = m;
                if m == Mode::Auto {
                    self.manual_rpm = None;
                }
            }
            Command::SetManualRpm(rpm) => {
                self.manual_rpm = Some(rpm);
                self.mode = Mode::Manual;
            }
            Command::UpdateConfig(c) => {
                self.config = c;
                // Reset del dwell: entradas de satisfied_since indexadas por
                // posición de regla sobrevivirían a un reemplazo y harían
                // disparar instantáneamente una regla nueva con for_secs.
                self.rules_state = RulesState::new();
            }
        }
    }

    pub fn tick(&mut self, now_ms: u64) -> Snapshot {
        let fans = self.hardware.read_fans().unwrap_or_default();
        let temps = self.hardware.read_temps().unwrap_or_default();

        // Actualiza historial.
        if let Some(t) = temps.iter().find(|t| t.sensor == self.config.global.sensor) {
            push(&mut self.temp_history, t.celsius as f64);
        }
        while self.rpm_history.len() < fans.len() {
            self.rpm_history.push(VecDeque::new());
        }
        for (i, f) in fans.iter().enumerate() {
            if let Some(h) = self.rpm_history.get_mut(i) {
                push(h, f.actual_rpm as f64);
            }
        }

        // Decisión.
        let decision = decide(
            self.mode,
            &self.config,
            &temps,
            &fans,
            &mut self.rules_state,
            self.manual_rpm,
            now_ms,
        );

        // Aplica la decisión al hardware.
        let mut status = String::new();
        match &decision.action {
            FanAction::Auto => {
                for i in 0..fans.len() {
                    if let Err(e) = self.hardware.set_fan_mode(i, FanMode::Auto) {
                        status = format!("error auto fan{i}: {e}");
                    }
                }
            }
            FanAction::Rpm(rpms) => {
                for (i, rpm) in rpms.iter().enumerate() {
                    let res = self
                        .hardware
                        .set_fan_mode(i, FanMode::Manual)
                        .and_then(|_| self.hardware.set_fan_target_rpm(i, *rpm));
                    if let Err(e) = res {
                        status = format!("error rpm fan{i}: {e}");
                    }
                }
            }
            FanAction::Hold => {
                status = "hold".into();
            }
        }

        Snapshot {
            fans: fans.clone(),
            temps,
            mode: self.mode,
            active_rule: decision.active_rule,
            manual_rpm: self.manual_rpm,
            status,
            temp_history: self.temp_history.iter().copied().collect(),
            rpm_history: self
                .rpm_history
                .iter()
                .map(|h| h.iter().copied().collect())
                .collect(),
        }
    }
}

fn push(buf: &mut VecDeque<f64>, v: f64) {
    if buf.len() == HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back(v);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, Condition, Config, CurveConfig, GlobalConfig, Op, Rule};
    // FIX (compile-fix): MockHardware vive en crate::hardware::mock; el brief
    // importaba crate::hardware::MockHardware, que no existe (sin re-export).
    use crate::hardware::{mock::MockHardware, FanMode};

    fn cfg() -> Config {
        Config {
            global: GlobalConfig::default(),
            rules: vec![],
            curve: CurveConfig::default(),
        }
    }

    #[test]
    fn tick_auto_sets_all_fans_auto() {
        let mut c = Controller::new(MockHardware::new(2), cfg());
        let snap = c.tick(0);
        assert_eq!(snap.mode, Mode::Auto);
        assert_eq!(snap.fans.len(), 2);
        let hw = c.hardware();
        assert_eq!(hw.mode_calls.len(), 2);
        assert!(hw.mode_calls.iter().all(|(_, m)| *m == FanMode::Auto));
    }

    #[test]
    fn tick_manual_applies_rpm_to_all_fans() {
        let mut c = Controller::new(MockHardware::new(2), cfg());
        c.apply_command(Command::SetManualRpm(4000.0));
        let snap = c.tick(1000);
        assert_eq!(snap.mode, Mode::Manual);
        let hw = c.hardware();
        assert_eq!(hw.target_calls, vec![(0, 4000.0), (1, 4000.0)]);
        assert!(hw.mode_calls.iter().all(|(_, m)| *m == FanMode::Manual));
    }

    #[test]
    fn rules_mode_triggers_rule_action() {
        let mut cfg = cfg();
        cfg.rules.push(Rule {
            name: "refuerzo".into(),
            enabled: true,
            condition: Condition {
                sensor: "CPU".into(),
                op: Op::Above,
                value: 85.0,
                for_secs: None,
            },
            action: Action::Rpm { rpm: 4500.0 },
        });
        let mut c = Controller::new(MockHardware::new(1), cfg);
        c.hardware_mut().temps[0].celsius = 90.0;
        c.apply_command(Command::SetMode(Mode::Rules));
        let snap = c.tick(0);
        assert_eq!(snap.active_rule, Some("refuerzo".into()));
        assert_eq!(c.hardware().target_calls, vec![(0, 4500.0)]);
    }

    #[test]
    fn critical_temp_overrides_to_auto() {
        let mut c = Controller::new(MockHardware::new(1), cfg());
        c.hardware_mut().temps[0].celsius = 96.0;
        c.apply_command(Command::SetManualRpm(4000.0));
        let _snap = c.tick(0);
        let hw = c.hardware();
        assert!(hw.mode_calls.iter().all(|(_, m)| *m == FanMode::Auto));
    }

    #[test]
    fn update_config_resets_rules_state() {
        let mut cfg = cfg();
        cfg.rules.push(Rule {
            name: "dwell".into(),
            enabled: true,
            condition: Condition {
                sensor: "CPU".into(),
                op: Op::Above,
                value: 85.0,
                for_secs: Some(60),
            },
            action: Action::Rpm { rpm: 4500.0 },
        });
        let mut c = Controller::new(MockHardware::new(1), cfg.clone());
        c.hardware_mut().temps[0].celsius = 90.0; // 90 > 85: condición cumplida
        c.apply_command(Command::SetMode(Mode::Rules));

        // t=0: dwell empieza (satisfied_since[0] = 0); 0 < 60_000 -> no dispara.
        let snap = c.tick(0);
        assert_eq!(snap.active_rule, None);
        // t=30_000: 30s < 60s -> no dispara.
        let snap = c.tick(30_000);
        assert_eq!(snap.active_rule, None);

        // UpdateConfig con regla en el MISMO índice y MISMO for_secs: sin el
        // reset, satisfied_since[0] = 0 sobreviviría y el dwell sería falso.
        c.apply_command(Command::UpdateConfig(cfg));

        // t=60_001: SIN reset 60_001 - 0 = 60_001 >= 60_000 -> dispararía
        // (falso positivo). CON reset: entry se reinserta en 60_001 y
        // 0 < 60_000 -> no dispara.
        let snap = c.tick(60_001);
        assert_eq!(snap.active_rule, None);

        // t=120_001: 120_001 - 60_001 = 60_000 >= 60_000 -> dispara (dwell
        // completo desde el reset).
        let snap = c.tick(120_001);
        assert_eq!(snap.active_rule, Some("dwell".into()));
    }

    #[test]
    fn history_grows_and_caps() {
        let mut c = Controller::new(MockHardware::new(1), cfg());
        for i in 0..200 {
            c.tick(i * 1000);
        }
        let snap = c.tick(200_000);
        assert!(snap.temp_history.len() <= 150);
        assert!(!snap.temp_history.is_empty());
    }
}
