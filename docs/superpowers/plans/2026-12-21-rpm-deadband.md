# RPM Deadband Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Evitar la fluctuación de RPM: el controller solo escribe un nuevo target al SMC si cambia ≥ `deadband_rpm` (default 150) respecto al último comandado, si cambió el modo, o en el primer comando; Manual evade el deadband y Auto se deduplica.

**Architecture:** Estado nuevo `applied: Option<(Mode, Vec<f32>)>` en `Controller` (último modo comandado + RPM por fan); la rama de aplicación de `tick()` decide por fan si escribir. `decide()` permanece puro (calcula el target ideal); el deadband solo vive en el controller. Config: campo `deadband_rpm` en `GlobalConfig`.

**Tech Stack:** Rust edition 2021; tests con `MockHardware` (ya registra `mode_calls`/`target_calls` y tiene `fail_writes`).

**Spec:** `docs/superpowers/specs/2026-12-21-rpm-deadband-design.md`

## Global Constraints

- TDD: test fallando antes de cada implementación; `cargo test` verde tras cada tarea.
- `cargo fmt` y `cargo clippy --all-targets` sin warnings antes de cada commit.
- Un commit por tarea; **nunca `git push`** sin pedido explícito.
- `cargo test` acepta UN solo filtro posicional: correr por nombre o la suite completa.
- `deadband_rpm: f64`, default **150.0**, clave TOML `deadband_rpm`; sin editor en TUI.
- Un solo target + clamp por máx (`clamp_rpm_for_fans` intacto); SIN offset por fan.
- Snapshot/dashboard inalterados (solo se deduplican escrituras SMC).
- Error SMC → `applied` no se actualiza para ese fan (reintento en el tick siguiente); si TODAS las escrituras de un tick fallan, `applied` no cambia.
- `decide()` y `clamp_rpm_for_fans()` NO se modifican.

---

### Task 1: Config `deadband_rpm` + README

**Files:**
- Modify: `src/config.rs` (struct `GlobalConfig`, `impl Default`, `mod tests`)
- Modify: `README.md` (línea 39)

**Interfaces:**
- Produces: `GlobalConfig.deadband_rpm: f64` (default 150.0) — lo consume Task 2.

- [ ] **Step 1: Write the failing tests**

En `src/config.rs mod tests`:

1. En `sample_toml()`, dentro de `[global]`, después de `critical_temp = 95` agregar la línea:
```toml
deadband_rpm = 200
```
2. En `parses_full_sample()`, agregar:
```rust
assert_eq!(cfg.global.deadband_rpm, 200.0);
```
3. En `empty_toml_uses_real_defaults()`, agregar:
```rust
assert_eq!(cfg.global.deadband_rpm, 150.0);
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test parses_full_sample` → FAIL (campo `deadband_rpm` no existe, E0609).

- [ ] **Step 3: Implement**

En `GlobalConfig`, después del campo `critical_temp`:
```rust
    #[serde(default = "default_deadband")]
    pub deadband_rpm: f64,
```
En `impl Default for GlobalConfig`, agregar al literal:
```rust
            deadband_rpm: default_deadband(),
```
Y junto a los otros defaults:
```rust
fn default_deadband() -> f64 {
    150.0
}
```

- [ ] **Step 4: Run tests to verify they pass** — `cargo test` suite completa verde (incluye `roundtrip_preserves_config`: el sample ahora serializa/deserializa `deadband_rpm = 200`).

- [ ] **Step 5: README** — reemplazar la línea 39 (`La config se guarda en \`~/.config/fanctl/config.toml\`.`) por:
```markdown
La config se guarda en `~/.config/fanctl/config.toml` (`poll_interval_ms`,
`sensor`, `min_rpm`, `critical_temp`, `fallback`, `deadband_rpm`). El
controller solo escribe un nuevo target al SMC si cambia ≥ `deadband_rpm`
(default 150) respecto al último escrito, si cambió el modo, o en modo
manual — evita que el ruido de la temperatura haga fluctuar las RPM.
```

- [ ] **Step 6: Commit** — `git add src/config.rs README.md && git commit -m "feat(config): deadband_rpm (default 150) + doc en README"`

---

### Task 2: Deadband en `Controller::tick`

**Files:**
- Modify: `src/engine/controller.rs` (struct, `new()`, rama de aplicación de `tick()`, `mod tests`)

**Interfaces:**
- Consumes: `Config.global.deadband_rpm: f64` (Task 1); `MockHardware` (existente: `mode_calls`, `target_calls`, `fail_writes`, campos públicos `fans`/`temps`).

- [ ] **Step 1: Write the failing tests**

En `src/engine/controller.rs mod tests`, agregar el helper y los 7 tests (el helper usa `cfg()` y `CurvePoint` ya importados en el módulo — `CurvePoint` requiere `use crate::config::CurvePoint` en el `use` de config que ya existe en la línea de imports de tests; si no está, agregarlo):

```rust
    fn curve_cfg() -> Config {
        let mut cfg = cfg();
        cfg.curve.enabled = true;
        cfg.curve.points = vec![
            crate::config::CurvePoint {
                temp: 40.0,
                rpm: 2000.0,
            },
            crate::config::CurvePoint {
                temp: 80.0,
                rpm: 6000.0,
            },
        ];
        cfg
    }

    #[test]
    fn deadband_skips_identical_target_on_next_tick() {
        let mut c = Controller::new(MockHardware::new(1), curve_cfg());
        c.apply_command(Command::SetMode(Mode::Curve));
        c.hardware_mut().temps[0].celsius = 60.0; // -> 4000 RPM
        c.tick(0);
        c.tick(2000);
        assert_eq!(
            c.hardware().target_calls,
            vec![(0, 4000.0)],
            "target idéntico: una sola escritura"
        );
    }

    #[test]
    fn deadband_allows_change_above_threshold() {
        let mut c = Controller::new(MockHardware::new(1), curve_cfg());
        c.apply_command(Command::SetMode(Mode::Curve));
        c.hardware_mut().temps[0].celsius = 60.0; // 4000 RPM
        c.tick(0);
        c.hardware_mut().temps[0].celsius = 62.0; // 4200 RPM (+200 >= 150)
        c.tick(2000);
        assert_eq!(c.hardware().target_calls, vec![(0, 4000.0), (0, 4200.0)]);
    }

    #[test]
    fn deadband_blocks_change_below_threshold() {
        let mut c = Controller::new(MockHardware::new(1), curve_cfg());
        c.apply_command(Command::SetMode(Mode::Curve));
        c.hardware_mut().temps[0].celsius = 60.0; // 4000 RPM
        c.tick(0);
        c.hardware_mut().temps[0].celsius = 61.0; // 4100 RPM (+100 < 150)
        c.tick(2000);
        assert_eq!(c.hardware().target_calls, vec![(0, 4000.0)]);
    }

    #[test]
    fn manual_mode_bypasses_deadband() {
        let mut c = Controller::new(MockHardware::new(1), cfg());
        c.apply_command(Command::SetManualRpm(4000.0));
        c.tick(0);
        c.apply_command(Command::SetManualRpm(4050.0)); // delta 50 < 150
        c.tick(1000);
        assert_eq!(c.hardware().target_calls, vec![(0, 4000.0), (0, 4050.0)]);
    }

    #[test]
    fn auto_mode_not_rewritten_every_tick() {
        let mut c = Controller::new(MockHardware::new(2), cfg());
        c.tick(0);
        c.tick(2000);
        assert_eq!(c.hardware().mode_calls.len(), 2, "2 fans x 1 write, no 4");
    }

    #[test]
    fn mode_change_forces_write_even_if_rpm_same() {
        let mut c = Controller::new(MockHardware::new(1), curve_cfg());
        c.apply_command(Command::SetManualRpm(4000.0));
        c.tick(0);
        c.apply_command(Command::SetMode(Mode::Curve));
        c.hardware_mut().temps[0].celsius = 60.0; // misma curva: 4000 RPM
        c.tick(1000);
        assert_eq!(c.hardware().target_calls, vec![(0, 4000.0), (0, 4000.0)]);
    }

    #[test]
    fn failed_write_retries_next_tick() {
        let mut c = Controller::new(MockHardware::new(1), curve_cfg());
        c.apply_command(Command::SetMode(Mode::Curve));
        c.hardware_mut().temps[0].celsius = 60.0;
        c.hardware_mut().fail_writes = true;
        c.tick(0);
        assert!(c.hardware().target_calls.is_empty());
        c.hardware_mut().fail_writes = false;
        c.tick(2000);
        assert_eq!(c.hardware().target_calls, vec![(0, 4000.0)]);
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run `cargo test deadband_` → los 3 tests deadband FAIL (hoy se reescribe cada tick: `target_calls.len() == 2` donde se espera 1, etc.). Run `cargo test auto_mode_not_rewritten_every_tick` → FAIL (hoy 4 mode_calls, se esperan 2). Los tests `manual_mode_bypasses_deadband`, `mode_change_forces_write_even_if_rpm_same` y `failed_write_retries_next_tick` pasan ANTES de implementar (fijan comportamiento que no debe cambiar: Manual siempre escribe, error → reintento) — son regression guards, no RED.

- [ ] **Step 3: Implement**

1. Campo nuevo en `Controller` (después de `rpm_history`):
```rust
    /// Último modo comandado + RPM por fan (deadband). `applied.0 == Mode::Auto`
    /// significa último comando auto; en `Rpm` se guarda `self.mode`.
    applied: Option<(Mode, Vec<f32>)>,
```
2. En `new()`: `applied: None,`.
3. Reemplazar la rama de aplicación de `tick()` (desde `// Aplica la decisión al hardware.` hasta el cierre del `match &decision.action`, ANTES de la construcción del `Snapshot`):
```rust
        // Aplica la decisión al hardware con deadband: solo escribe al SMC si el
        // target cambió (>= deadband_rpm), cambió el modo, o es el primer
        // comando. Manual evade el deadband (intención explícita del usuario).
        // En error SMC, `applied` no se actualiza para ese fan -> reintento
        // en el tick siguiente.
        let mut status = String::new();
        let deadband = self.config.global.deadband_rpm;
        match &decision.action {
            FanAction::Auto => {
                let already_auto = self
                    .applied
                    .as_ref()
                    .is_some_and(|(m, _)| *m == Mode::Auto);
                if !already_auto {
                    let mut ok = true;
                    for i in 0..fans.len() {
                        if let Err(e) = self.hardware.set_fan_mode(i, FanMode::Auto) {
                            status = format!("error auto fan{i}: {e}");
                            ok = false;
                        }
                    }
                    if ok {
                        self.applied = Some((Mode::Auto, vec![0.0; fans.len()]));
                    }
                }
            }
            FanAction::Rpm(rpms) => {
                let mut applied_rpms: Vec<f32> = self
                    .applied
                    .as_ref()
                    .map(|(_, r)| r.clone())
                    .unwrap_or_default();
                applied_rpms.resize(rpms.len(), 0.0);
                let same_mode = self
                    .applied
                    .as_ref()
                    .is_some_and(|(m, _)| *m == self.mode);
                let mut wrote = false;
                for (i, rpm) in rpms.iter().enumerate() {
                    let skip = same_mode
                        && self.mode != Mode::Manual
                        && (rpm - applied_rpms[i]).abs() < deadband;
                    if skip {
                        continue;
                    }
                    let res = self
                        .hardware
                        .set_fan_mode(i, FanMode::Manual)
                        .and_then(|_| self.hardware.set_fan_target_rpm(i, *rpm));
                    match res {
                        Ok(()) => {
                            applied_rpms[i] = *rpm;
                            wrote = true;
                        }
                        Err(e) => status = format!("error rpm fan{i}: {e}"),
                    }
                }
                if wrote {
                    self.applied = Some((self.mode, applied_rpms));
                }
            }
            FanAction::Hold => {
                status = "hold".into();
            }
        }
```

NOTA: `is_some_and` es estable desde Rust 1.70 (el toolchain del repo lo soporta; si el compilador se queja, equivalente: `.map(|(m, _)| *m == X).unwrap_or(false)`).

- [ ] **Step 4: Run tests to verify they pass** — los 7 tests nuevos verdes + TODOS los existentes (`tick_auto_sets_all_fans_auto`, `tick_manual_applies_rpm_to_all_fans`, `rules_mode_triggers_rule_action`, `critical_temp_overrides_to_auto`, `update_config_resets_rules_state`, `history_grows_and_caps` y el resto de la suite) sin cambios. Suite completa verde y pristine.
- [ ] **Step 5: Commit** — `git add src/engine/controller.rs && git commit -m "feat(engine): deadband en controller — solo comandda SMC si el target cambia"`
