# Design: deadband RPM anti-fluctuación en el Controller

**Fecha:** 2026-12-21 · **Estado:** aprobado (diseño revisado con el usuario)

## Contexto

Hoy el controller reescribe el SMC en **cada tick** (poll `poll_interval_ms` =
2000 ms) con el target interpolado de la temperatura instantánea
(`engine/controller.rs`, rama `FanAction::Rpm`, sin dedupe). El ruido del
sensor (±1-2 °C) se traduce en un comando RPM distinto cada 2 s (≈ ±100-200
RPM de vaivén con curvas típicas). El usuario pidió frenar la fluctuación y
eligió **deadband por cambio**. También se confirmó: **sin offset intencional
por fan** — un solo target clampado por máx (`clamp_rpm_for_fans`) ya aplica
los máx distintos de fan0/fan1 cuando el target lo exige.

## Objetivo

Comandar el SMC solo cuando el target cambia de forma significativa
(≥ `deadband_rpm`), al cambiar de modo, o en el primer comando; el modo
Manual evade el deadband (intención explícita del usuario). `Auto` se
deduplica también. El snapshot/dashboard no cambia (las lecturas siguen cada
poll; solo se deduplican las escrituras).

## Diseño

### Semántica (vive en `Controller::tick`, no en `decide()`)

`decide()` sigue siendo puro y calcula el target ideal; el deadband decide si
**comanda**. Estado nuevo en `Controller`:

```rust
applied: Option<(Mode, Vec<f32>)>  // último modo comandado + RPM por fan
```

- `FanAction::Rpm(rpms)`: por fan `i`, se escribe (`set_fan_mode(Manual)` +
  `set_fan_target_rpm`) si se cumple alguno:
  - `applied` es `None` (primer comando) o `applied.0 != self.mode` (cambió
    el modo software desde el último comando), o
  - `self.mode == Mode::Manual` (bypass: los ajustes del usuario nunca se
    bloquean), o
  - `|rpms[i] − applied.1[i]| ≥ config.global.deadband_rpm`.
  Si no → se omite la escritura (el fan sigue en el último target comandado).
  En éxito, `applied.1[i] = rpms[i]`; en error SMC, `applied` de ese fan no
  se actualiza (reintenta el tick siguiente). Si TODAS las escrituras fallan,
  `applied` no cambia.
- `FanAction::Auto`: se comandda solo si el último modo comandado no era
  `Auto` (hoy se reescribe Auto cada tick inútilmente). Si hubo algún error,
  `applied` no se setea (reintento completo; escribir Auto es idempotente).
- `FanAction::Hold`: sin escritura (como hoy), `applied` intacto.
- El failsafe de temp crítica (decide→Auto) queda cubierto: al volver a
  Curve/Rules, `applied.0 != mode` fuerza la escritura.

### Config

- `GlobalConfig.deadband_rpm: f64`, default **150.0**, clave TOML
  `deadband_rpm` (solo archivo de config, sin editor en TUI — igual que
  `poll_interval_ms`, YAGNI).

### Efectos colaterales

- Snapshot/dashboard idénticos: lecturas de hardware y sparkline siguen cada
  poll; solo cambian las escrituras SMC.
- Manual: comportamiento idéntico al de hoy (siempre escribe).
- Reglas/Curve: saltos ≥ deadband pasan siempre; el vaivén chico muere.
- README: extender la línea de config (`~/.config/fanctl/config.toml`) con
  `deadband_rpm` y una frase de qué hace.

## Testing (TDD, MockHardware ya registra `mode_calls`/`target_calls` y tiene
`fail_writes`)

- Config: default 150.0 en `empty_toml_uses_real_defaults`; parseo explícito
  (sample con `deadband_rpm = 200`).
- Controller (curva 40→2000 / 80→6000, temp 60 ⇒ 4000 RPM):
  - target idéntico en 2 ticks → 1 sola escritura.
  - cambio ≥ deadband (60→62 °C ⇒ 4000→4200) → segunda escritura.
  - cambio < deadband (60→61 °C ⇒ 4000→4100) → omitida.
  - Manual con delta 50 (< 150) → sí escribe (bypass).
  - Auto estable: 2 ticks → `mode_calls` = fan_count (no 2×fan_count).
  - cambio de modo con mismo RPM (Manual 4000 → Curve 4000) → escribe.
  - `fail_writes` en el primer tick → `applied` intacto → tick siguiente
    reintenta y escribe.
- Tests existentes del controller/decide verdes sin cambios (el primer
  comando siempre se escribe).

## No-objetivos

- Offset/multiplicador por fan (confirmado: un solo target + clamp por máx).
- Editor de `deadband_rpm` en la TUI.
- Suavizado de temperatura (media móvil) — alternativa descartada por el usuario.
- Cambiar `poll_interval_ms` ni el loop de la TUI.
