//! Estado de la app TUI y manejo de teclas (puro, testeable).

use crate::config::{Config, CurvePoint, Rule};
use crate::engine::{Command, Mode, Snapshot};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Dashboard,
    Rules,
    Curve,
}

#[derive(Debug)]
pub struct App {
    pub config: Config,
    pub snapshot: Option<Snapshot>,
    pub tab: Tab,
    pub should_quit: bool,
    pub status: String,
    pub selected_rule: usize,
    pub selected_point: usize,
    pub config_dirty: bool,
    pub needs_save: bool,
}

impl App {
    pub fn new(config: Config) -> Self {
        App {
            config,
            snapshot: None,
            tab: Tab::Dashboard,
            should_quit: false,
            status: String::new(),
            selected_rule: 0,
            selected_point: 0,
            config_dirty: false,
            needs_save: false,
        }
    }

    pub fn on_snapshot(&mut self, snap: Snapshot) {
        self.snapshot = Some(snap);
    }

    /// Procesa una tecla. Devuelve `Some(Command)` si debe enviarse al hilo de
    /// evaluación. Las ediciones de reglas/curvas mutan `self.config` y marcan
    /// `config_dirty` (el loop de la TUI las sincroniza con `UpdateConfig`).
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Command> {
        // Atajos globales
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true;
                return None;
            }
            KeyCode::Char('q') => {
                self.should_quit = true;
                return None;
            }
            KeyCode::Char('1') => {
                self.tab = Tab::Dashboard;
                return None;
            }
            KeyCode::Char('2') => {
                self.tab = Tab::Rules;
                return None;
            }
            KeyCode::Char('3') => {
                self.tab = Tab::Curve;
                return None;
            }
            KeyCode::Char('s') => {
                self.needs_save = true;
                return None;
            }
            _ => {}
        }

        match self.tab {
            Tab::Dashboard => self.dashboard_key(key),
            Tab::Rules => self.rules_key(key),
            Tab::Curve => self.curve_key(key),
        }
    }

    fn dashboard_key(&mut self, key: KeyEvent) -> Option<Command> {
        match key.code {
            KeyCode::Char('a') => Some(Command::SetMode(Mode::Auto)),
            KeyCode::Char('m') => Some(Command::SetMode(Mode::Manual)),
            KeyCode::Char('r') => Some(Command::SetMode(Mode::Rules)),
            KeyCode::Char('c') => Some(Command::SetMode(Mode::Curve)),
            KeyCode::Char('+') | KeyCode::Char('=') => {
                let cur = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.manual_rpm)
                    .unwrap_or(2000.0);
                Some(Command::SetManualRpm(cur + 250.0))
            }
            KeyCode::Char('-') => {
                let cur = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.manual_rpm)
                    .unwrap_or(2000.0);
                Some(Command::SetManualRpm((cur - 250.0).max(0.0)))
            }
            _ => None,
        }
    }

    fn rules_key(&mut self, key: KeyEvent) -> Option<Command> {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                if !self.config.rules.is_empty() {
                    self.selected_rule = (self.selected_rule + 1).min(self.config.rules.len() - 1);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_rule = self.selected_rule.saturating_sub(1);
            }
            KeyCode::Char(' ') => {
                if let Some(r) = self.config.rules.get_mut(self.selected_rule) {
                    r.enabled = !r.enabled;
                    self.config_dirty = true;
                }
            }
            KeyCode::Char('d') => {
                if self.selected_rule < self.config.rules.len() {
                    self.config.rules.remove(self.selected_rule);
                    self.config_dirty = true;
                    if self.selected_rule > 0 {
                        self.selected_rule -= 1;
                    }
                }
            }
            KeyCode::Char('a') => {
                self.config.rules.push(Rule {
                    name: format!("regla-{}", self.config.rules.len() + 1),
                    enabled: true,
                    condition: crate::config::Condition {
                        sensor: self.config.global.sensor.clone(),
                        op: crate::config::Op::Above,
                        value: 80.0,
                        for_secs: None,
                    },
                    action: crate::config::Action::Rpm { rpm: 4000.0 },
                });
                self.config_dirty = true;
            }
            _ => {}
        }
        None
    }

    fn curve_key(&mut self, key: KeyEvent) -> Option<Command> {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                if !self.config.curve.points.is_empty() {
                    self.selected_point =
                        (self.selected_point + 1).min(self.config.curve.points.len() - 1);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_point = self.selected_point.saturating_sub(1);
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                if let Some(p) = self.config.curve.points.get_mut(self.selected_point) {
                    p.temp += 1.0;
                    self.config_dirty = true;
                }
            }
            KeyCode::Char('-') => {
                if let Some(p) = self.config.curve.points.get_mut(self.selected_point) {
                    p.temp -= 1.0;
                    self.config_dirty = true;
                }
            }
            KeyCode::Char('r') => {
                if let Some(p) = self.config.curve.points.get_mut(self.selected_point) {
                    p.rpm += 250.0;
                    self.config_dirty = true;
                }
            }
            KeyCode::Char('t') => {
                if let Some(p) = self.config.curve.points.get_mut(self.selected_point) {
                    p.rpm -= 250.0;
                    self.config_dirty = true;
                }
            }
            KeyCode::Char('a') => {
                self.config.curve.points.push(CurvePoint {
                    temp: 50.0,
                    rpm: 3000.0,
                });
                self.config_dirty = true;
            }
            KeyCode::Char('d') if self.selected_point < self.config.curve.points.len() => {
                self.config.curve.points.remove(self.selected_point);
                self.config_dirty = true;
                if self.selected_point > 0 {
                    self.selected_point -= 1;
                }
            }
            KeyCode::Char('e') => {
                // El engine exige curve.enabled para aplicar la curva en modo
                // Curve; sin este toggle el modo caía silenciosamente a Auto.
                self.config.curve.enabled = !self.config.curve.enabled;
                self.config_dirty = true;
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, Condition, Op, Rule};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn app() -> App {
        App::new(Config::default())
    }

    #[test]
    fn tab_navigation() {
        let mut a = app();
        a.handle_key(key(KeyCode::Char('2')));
        assert_eq!(a.tab, Tab::Rules);
        a.handle_key(key(KeyCode::Char('3')));
        assert_eq!(a.tab, Tab::Curve);
        a.handle_key(key(KeyCode::Char('1')));
        assert_eq!(a.tab, Tab::Dashboard);
    }

    #[test]
    fn quit_keys() {
        let mut a = app();
        a.handle_key(key(KeyCode::Char('q')));
        assert!(a.should_quit);
    }

    #[test]
    fn dashboard_mode_keys_return_commands() {
        let mut a = app();
        assert_eq!(
            a.handle_key(key(KeyCode::Char('r'))),
            Some(Command::SetMode(Mode::Rules))
        );
        assert_eq!(
            a.handle_key(key(KeyCode::Char('m'))),
            Some(Command::SetMode(Mode::Manual))
        );
        assert_eq!(
            a.handle_key(key(KeyCode::Char('a'))),
            Some(Command::SetMode(Mode::Auto))
        );
    }

    #[test]
    fn rules_space_toggles_enabled_and_marks_dirty() {
        let mut a = app();
        a.config.rules.push(Rule {
            name: "r".into(),
            enabled: true,
            condition: Condition {
                sensor: "CPU".into(),
                op: Op::Above,
                value: 80.0,
                for_secs: None,
            },
            action: Action::Rpm { rpm: 4000.0 },
        });
        a.tab = Tab::Rules;
        a.handle_key(key(KeyCode::Char(' ')));
        assert!(!a.config.rules[0].enabled);
        assert!(a.config_dirty);
    }

    #[test]
    fn rules_delete_removes() {
        let mut a = app();
        a.config.rules.push(Rule {
            name: "r".into(),
            enabled: true,
            condition: Condition {
                sensor: "CPU".into(),
                op: Op::Above,
                value: 80.0,
                for_secs: None,
            },
            action: Action::Auto,
        });
        a.tab = Tab::Rules;
        a.handle_key(key(KeyCode::Char('d')));
        assert!(a.config.rules.is_empty());
    }

    #[test]
    fn curve_add_and_modify_point() {
        let mut a = app();
        a.tab = Tab::Curve;
        a.handle_key(key(KeyCode::Char('a'))); // agrega punto
        assert_eq!(a.config.curve.points.len(), 1);
        a.handle_key(key(KeyCode::Char('+'))); // temp +1
        assert!((a.config.curve.points[0].temp - 51.0).abs() < 0.01);
        assert!(a.config_dirty);
    }

    #[test]
    fn curve_tab_e_toggles_enabled_and_marks_dirty() {
        let mut a = app();
        a.tab = Tab::Curve;
        assert!(!a.config.curve.enabled);
        a.handle_key(key(KeyCode::Char('e')));
        assert!(a.config.curve.enabled);
        assert!(a.config_dirty);
        a.handle_key(key(KeyCode::Char('e')));
        assert!(!a.config.curve.enabled);
    }

    #[test]
    fn save_marks_needs_save() {
        let mut a = app();
        a.handle_key(key(KeyCode::Char('s')));
        assert!(a.needs_save);
    }
}
