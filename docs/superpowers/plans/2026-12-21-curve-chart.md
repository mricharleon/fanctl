# Curve Chart Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Mostrar en la tab Curvas una gráfica temp→RPM (curva por segmentos, puntos `◆`, temp actual vertical, bandas clamped `min_rpm`/máx fan).

**Architecture:** Helpers puros en `src/tui/widgets.rs` (muestreo de columnas reusando `engine::curve::interpolate`, Bresenham, cálculo de `y_max`) + renderer `render_curve_chart` que dibuja celda a celda en el buffer; `views.rs` reorganiza la tab 3 en split 50/50 (lista izquierda, chart derecha). Solo vista: sin cambios de engine/config.

**Tech Stack:** Rust edition 2021, ratatui 0.30.2, crossterm; tests con `TestBackend` + aserciones de buffer.

**Spec:** `docs/superpowers/specs/2026-12-21-curve-chart-design.md`

## Global Constraints

- TDD: test fallando antes de cada implementación; `cargo test` verde tras cada tarea.
- `cargo fmt` y `cargo clippy --all-targets` sin warnings antes de cada commit.
- Un commit por tarea; **nunca `git push`** sin pedido explícito.
- Caracteres del chart: curva `•`, puntos `◆`, bandas `·` (columnas pares), vertical `┊`.
- X fija 0-100 °C; `y_max` = máx(puntos, `min_rpm`, fan_max, 1000) redondeado arriba a cientos.
- Orden de dibujo (sobrescritura): bandas → vertical → curva → puntos.
- Degradación: `area.width < 8 || area.height < 2` → chart vacío, sin panic.

---

### Task 1: Helpers puros (column_values, bresenham, curve_chart_y_max)

**Files:**
- Modify: `src/tui/widgets.rs` ( funcs + `#[cfg(test)] mod tests`)

**Interfaces:**
- Produces:
  - `pub fn column_values(points: &[CurvePoint], width: usize, t0: f64, t1: f64) -> Vec<Option<f64>>`
  - `pub fn bresenham(x0: u16, y0: u16, x1: u16, y1: u16) -> Vec<(u16, u16)>`
  - `pub fn curve_chart_y_max(points: &[CurvePoint], min_rpm: f64, fan_max: Option<f32>) -> f64`

- [ ] **Step 1: Write the failing tests**

```rust
// en widgets.rs mod tests
use crate::config::CurvePoint;

fn pts() -> Vec<CurvePoint> {
    vec![
        CurvePoint { temp: 50.0, rpm: 1000.0 },
        CurvePoint { temp: 80.0, rpm: 4000.0 },
    ]
}

#[test]
fn column_values_samples_and_none_below_first() {
    // width 11 → temp = 10*x; x<5 → None; x=5 → 1000; x=8 → 4000; x=10 → 4000 (plano)
    let v = column_values(&pts(), 11, 0.0, 100.0);
    assert_eq!(v[3], None);
    assert_eq!(v[5], Some(1000.0));
    assert_eq!(v[8], Some(4000.0));
    assert_eq!(v[10], Some(4000.0));
}

#[test]
fn bresenham_endpoints_inclusive() {
    let p = bresenham(0, 0, 4, 2);
    assert_eq!(p.first(), Some(&(0, 0)));
    assert_eq!(p.last(), Some(&(4, 2)));
    assert_eq!(bresenham(2, 3, 2, 3), vec![(2, 3)]);
}

#[test]
fn curve_chart_y_max_rules() {
    assert_eq!(curve_chart_y_max(&pts(), 1200.0, None), 4000.0);
    assert_eq!(curve_chart_y_max(&pts(), 1200.0, Some(5000.0)), 5000.0);
    assert_eq!(curve_chart_y_max(&[], 1200.0, None), 1200.0);
    assert_eq!(curve_chart_y_max(&[], 50.0, None), 1000.0);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test column_values bresenham curve_chart_y_max` → FAIL (no existen).

- [ ] **Step 3: Implement helpers**

```rust
/// Muestreo de la curva por columna X: temp = t0 + (t1-t0)*x/(width-1);
/// valor vía engine::curve::interpolate. None bajo el primer punto.
pub fn column_values(points: &[CurvePoint], width: usize, t0: f64, t1: f64) -> Vec<Option<f64>> {
    (0..width)
        .map(|x| {
            let temp = if width <= 1 {
                t0
            } else {
                t0 + (t1 - t0) * x as f64 / (width - 1) as f64
            };
            crate::engine::curve::interpolate(points, temp)
        })
        .collect()
}

/// Puntos enteros (x, y) de la línea de (x0,y0) a (x1,y1), inclusivos.
pub fn bresenham(x0: u16, y0: u16, x1: u16, y1: u16) -> Vec<(u16, u16)> {
    let dx = (x1 as i64 - x0 as i64).abs();
    let dy = -(y1 as i64 - y0 as i64).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let (mut x, mut y) = (x0 as i64, y0 as i64);
    let mut pts = Vec::new();
    loop {
        pts.push((x as u16, y as u16));
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    pts
}

/// y_max del chart: máx(puntos, min_rpm, fan_max, 1000) redondeado arriba a cientos.
pub fn curve_chart_y_max(points: &[CurvePoint], min_rpm: f64, fan_max: Option<f32>) -> f64 {
    let raw = points
        .iter()
        .map(|p| p.rpm.max(0.0))
        .fold(f64::MIN, f64::max)
        .max(min_rpm)
        .max(fan_max.map(|m| m as f64).unwrap_or(0.0))
        .max(1000.0);
    ((raw / 100.0).ceil() * 100.0).max(1000.0)
}
```

- [ ] **Step 4: Run tests to verify they pass** — `cargo test` verde.
- [ ] **Step 5: Commit** — `git add src/tui/widgets.rs && git commit -m "feat(tui): helpers puros del chart de curva (column_values, bresenham, y_max)"`

---

### Task 2: Renderer `render_curve_chart`

**Files:**
- Modify: `src/tui/widgets.rs`

**Interfaces:**
- Consumes: `column_values`, `bresenham` (Task 1); `crate::config::CurvePoint`.
- Produces: `pub struct CurveChartSpec<'a> { points: &'a [CurvePoint], min_rpm: f64, fan_max: Option<f32>, current_temp: Option<f64>, y_max: f64 }` y `pub fn render_curve_chart(f: &mut Frame, area: Rect, spec: &CurveChartSpec)`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn render_curve_chart_draws_all_elements() {
    let mut terminal = Terminal::new(TestBackend::new(20, 5)).unwrap();
    terminal
        .draw(|f| {
            render_curve_chart(
                f,
                f.area(),
                &CurveChartSpec {
                    points: &pts(),
                    min_rpm: 1200.0,
                    fan_max: None,
                    current_temp: Some(65.0),
                    y_max: 4000.0,
                },
            )
        })
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains('◆'), "puntos: {text}");
    assert!(text.contains('·'), "bandas: {text}");
    assert!(text.contains('┊'), "vertical: {text}");
    assert!(text.contains('•'), "curva: {text}");
}
```

- [ ] **Step 2: Run test to verify it fails** — FAIL (no existe `render_curve_chart`).
- [ ] **Step 3: Implement renderer**

```rust
pub struct CurveChartSpec<'a> {
    pub points: &'a [CurvePoint],
    pub min_rpm: f64,
    pub fan_max: Option<f32>,
    pub current_temp: Option<f64>,
    pub y_max: f64,
}

/// Dibuja el chart en `area` (celda a celda). Orden: bandas → vertical →
/// curva → puntos. Degenerado si el área es menor a 8x2.
pub fn render_curve_chart(f: &mut Frame, area: Rect, spec: &CurveChartSpec) {
    if area.width < 8 || area.height < 2 {
        return;
    }
    let w = area.width as usize;
    let h = area.height as usize;
    let buf = f.buffer_mut();
    let row = |rpm: f64| -> usize {
        h - 1 - ((rpm / spec.y_max).clamp(0.0, 1.0) * (h - 1) as f64).round() as usize
    };
    let col = |temp: f64| -> usize {
        (temp.clamp(0.0, 100.0) / 100.0 * (w - 1) as f64).round() as usize
    };
    let mut set = |x: usize, y: usize, s: &str| {
        if x < w && y < h {
            buf[(area.x + x as u16, area.y + y as u16)].set_symbol(s);
        }
    };
    // bandas clamped (punteadas, columnas pares)
    let band = |rpm: f64, set: &mut dyn FnMut(usize, usize, &str)| {
        let r = row(rpm);
        for x in (0..w).step_by(2) {
            set(x, r, "·");
        }
    };
    band(spec.min_rpm, &mut set);
    if let Some(m) = spec.fan_max {
        band(m as f64, &mut set);
    }
    // vertical de la temp actual
    if let Some(t) = spec.current_temp {
        let x = col(t);
        for r in 0..h {
            set(x, r, "┊");
        }
    }
    // curva por segmentos (Bresenham entre columnas consecutivas con valor)
    let vals = column_values(spec.points, w, 0.0, 100.0);
    for (i, v) in vals.iter().enumerate() {
        if i + 1 < vals.len() {
            if let (Some(a), Some(b)) = (v, &vals[i + 1]) {
                for (x, y) in bresenham(i as u16, row(*a) as u16, (i + 1) as u16, row(*b) as u16) {
                    set(x as usize, y as usize, "•");
                }
            }
        }
    }
    // puntos
    for p in spec.points {
        set(col(p.temp), row(p.rpm), "◆");
    }
}
```

- [ ] **Step 4: Run tests to verify they pass** — `cargo test` verde.
- [ ] **Step 5: Commit** — `git add src/tui/widgets.rs && git commit -m "feat(tui): render_curve_chart (curva, puntos, vertical temp, bandas clamped)"`

---

### Task 3: Layout de la tab 3 + README

**Files:**
- Modify: `src/tui/views.rs` (`render_curve`)
- Modify: `README.md` (sección Controles, línea Curvas)

**Interfaces:**
- Consumes: `CurveChartSpec`, `render_curve_chart`, `curve_chart_y_max` (Tasks 1-2).

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn curve_tab_renders_chart_beside_list() {
    let mut app = App::new(Config::default());
    app.config.curve.points = vec![CurvePoint {
        temp: 50.0,
        rpm: 1000.0,
    }];
    app.on_snapshot(fake_snapshot()); // CPU 55.0, Fan0 max 5000
    app.tab = Tab::Curve;
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| render(f, &app)).unwrap();
    let text = buffer_text(&terminal);
    assert!(text.contains("Curva (0-"), "bloque del chart: {text}");
    assert!(text.contains('◆'), "puntos visibles: {text}");
    assert!(text.contains("1. 50°C → 1000 RPM"), "lista presente: {text}");
}
```

- [ ] **Step 2: Run test to verify it fails** — FAIL (no hay chart en la tab).
- [ ] **Step 3: Implement layout**

En `render_curve`, envolver el cuerpo actual: split horizontal 50/50; la lista
(`List` + su Block con `[ON/OFF]`) va en `cols[0]`; en `cols[1]` un Block con
título `Curva (0-{y_max:.0} RPM)` y dentro `render_curve_chart` con:

```rust
let fan_max = app
    .snapshot
    .as_ref()
    .and_then(|s| s.fans.iter().map(|f| f.max_rpm as f64).max_by(|a, b| a.partial_cmp(b).unwrap()));
let y_max = crate::tui::widgets::curve_chart_y_max(
    &app.config.curve.points,
    app.config.global.min_rpm,
    fan_max.map(|m| m as f32),
);
let current_temp = app
    .snapshot
    .as_ref()
    .and_then(|s| s.temps.iter().find(|t| t.sensor == app.config.global.sensor))
    .map(|t| t.celsius as f64);
```

y `render_curve_chart(f, block.inner(cols[1]), &CurveChartSpec { points: &app.config.curve.points, min_rpm: app.config.global.min_rpm, fan_max, current_temp, y_max })`.

README, línea Curvas: añadir al final `· gráfica temp→RPM a la derecha (curva, puntos ◆, temp actual ┊, bandas min_rpm/máx fan)`.

- [ ] **Step 4: Run tests to verify they pass** — `cargo test` verde (incluye los tests de tab existentes: `curve_tab_renders` sigue viendo "Curva" en el título del chart; `[ON]/[OFF]` sigue en la lista).
- [ ] **Step 5: Commit** — `git add src/tui/views.rs README.md && git commit -m "feat(tui): tab Curvas con gráfica temp→RPM al lado de la lista (50/50)"`