# Curve Chart Axes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Agregar escalas numéricas a los ejes de la gráfica temp→RPM de la tab Curvas: ticks Y (`0`, `y_max/2`, `y_max`), ticks X (`0°`, `50°`, `100°`) y líneas de eje `│`/`─`/`└`.

**Architecture:** Helper puro `chart_layout(w, h, y_max) -> ChartLayout` (márgenes + fallback, testeable sin buffer) en `src/tui/widgets.rs`; `render_curve_chart` se reescribe para reservar márgenes (franja labels Y + columna eje, fila eje ─ + fila labels X) y dibujar contenido solo dentro del plot. Solo vista: sin cambios de engine/config/views.

**Tech Stack:** Rust edition 2021, ratatui 0.30.2; tests con `TestBackend` + aserciones de buffer.

**Spec:** `docs/superpowers/specs/2026-12-21-curve-chart-axes-design.md`

## Global Constraints

- TDD: test fallando antes de cada implementación; `cargo test` verde tras cada tarea.
- `cargo fmt` y `cargo clippy --all-targets` sin warnings antes de cada commit.
- Un commit por tarea; **nunca `git push`** sin pedido explícito.
- `cargo test` acepta UN solo filtro posicional: correr por nombre o la suite completa.
- Caracteres: ejes `│` (columna), `─` (fila), `└` (esquina); labels `°` en X. Glifos existentes del chart: curva `•`, puntos `◆`, bandas `·` (columnas pares del plot), vertical `┊` (solo filas del plot).
- Ticks Y: `0`, `y_max/2`, `y_max` enteros right-aligned en la franja (ancho `len(máx)`; el de mayor valor gana si colisionan filas). Ticks X: `0°` al inicio del plot, `100°` al final (`w-4`), `50°` centrado solo si `plot_w >= 12`.
- Fallback: si el plot resultante es `< 2×1` → chart sin labels/ejes en el área completa; guard existente `area.width < 8 || area.height < 2` → vacío (sin cambios).
- Orden de dibujo: ejes/labels → bandas → vertical → curva → puntos.

---

### Task 1: Helper puro `chart_layout`

**Files:**
- Modify: `src/tui/widgets.rs` (struct + func + `#[cfg(test)] mod tests`)

**Interfaces:**
- Produces:
  - `pub struct ChartLayout { pub plot_x: usize, pub plot_w: usize, pub plot_h: usize, pub labeled: bool, pub show_mid_x: bool }`
  - `pub fn chart_layout(width: usize, height: usize, y_max: f64) -> ChartLayout`

- [ ] **Step 1: Write the failing tests**

```rust
// en widgets.rs mod tests
#[test]
fn chart_layout_margins_and_fallback() {
    // 37x20, y_max 4800: franja 4 + espacio + columna │ → plot en col 6
    let l = chart_layout(37, 20, 4800.0);
    assert!(l.labeled);
    assert_eq!((l.plot_x, l.plot_w, l.plot_h), (6, 31, 18));
    assert!(l.show_mid_x); // 31 >= 12
    // Plot estrecho: labels sí, 50° no
    let l = chart_layout(12, 5, 4000.0);
    assert!(l.labeled);
    assert_eq!((l.plot_x, l.plot_w, l.plot_h), (6, 6, 3));
    assert!(!l.show_mid_x); // 6 < 12
    // Fallback: alto 2 → plot_h 0 < 1 → área completa sin labels
    let l = chart_layout(8, 2, 4000.0);
    assert!(!l.labeled);
    assert_eq!((l.plot_x, l.plot_w, l.plot_h), (0, 8, 2));
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test chart_layout_margins_and_fallback` → FAIL (función no existe).

- [ ] **Step 3: Implement helper**

```rust
/// Layout del plot del chart: franja de labels Y (`len(máx)` + espacio) +
/// columna de eje `│`; fila de eje `─` + fila de labels X abajo. Fallback
/// (sin labels) si el plot resultante es menor a 2x1.
pub struct ChartLayout {
    pub plot_x: usize,
    pub plot_w: usize,
    pub plot_h: usize,
    pub labeled: bool,
    pub show_mid_x: bool,
}

pub fn chart_layout(width: usize, height: usize, y_max: f64) -> ChartLayout {
    let y_label_w = format!("{:.0}", y_max).len();
    let plot_x = y_label_w + 2; // franja + espacio + columna │
    let plot_w = width.saturating_sub(plot_x);
    let plot_h = height.saturating_sub(2); // fila ─ + fila labels X
    if plot_w < 2 || plot_h < 1 {
        return ChartLayout {
            plot_x: 0,
            plot_w: width,
            plot_h: height,
            labeled: false,
            show_mid_x: false,
        };
    }
    ChartLayout {
        plot_x,
        plot_w,
        plot_h,
        labeled: true,
        show_mid_x: plot_w >= 12,
    }
}
```

- [ ] **Step 4: Run tests to verify they pass** — `cargo test chart_layout_margins_and_fallback` verde; suite completa verde.
- [ ] **Step 5: Commit** — `git add src/tui/widgets.rs && git commit -m "feat(tui): chart_layout — márgenes de ejes y área del plot"`

---

### Task 2: Ejes y escalas en `render_curve_chart` + README

**Files:**
- Modify: `src/tui/widgets.rs` (`render_curve_chart` + tests)
- Modify: `README.md` (línea de la gráfica en Controles)

**Interfaces:**
- Consumes: `chart_layout`/`ChartLayout` (Task 1), `column_values`, `bresenham`, `CurvePoint`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn render_curve_chart_draws_axis_scales() {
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
    // escalas Y: 0 / 2000 / 4000
    assert!(text.contains("2000"), "Y mitad: {text}");
    assert!(text.contains("4000"), "Y máx: {text}");
    // ejes
    assert!(text.contains('│'), "eje Y: {text}");
    assert!(text.contains('─'), "eje X: {text}");
    assert!(text.contains('└'), "esquina: {text}");
    // escalas X
    assert!(text.contains("0°"), "X inicio: {text}");
    assert!(text.contains("50°"), "X mitad: {text}");
    assert!(text.contains("100°"), "X fin: {text}");
    // elementos existentes intactos
    assert!(text.contains('◆') && text.contains('·') && text.contains('┊') && text.contains('•'), "glifos: {text}");
}

#[test]
fn render_curve_chart_narrow_plot_omits_mid_x_label() {
    // 12x5 → plot_w 6 < 12: sin "50°", sí "100°"
    let mut terminal = Terminal::new(TestBackend::new(12, 5)).unwrap();
    terminal
        .draw(|f| {
            render_curve_chart(
                f,
                f.area(),
                &CurveChartSpec {
                    points: &pts(),
                    min_rpm: 1200.0,
                    fan_max: None,
                    current_temp: None,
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
    assert!(text.contains("100°"), "X fin: {text}");
    assert!(!text.contains("50°"), "sin X mitad: {text}");
}
```

- [ ] **Step 2: Run tests to verify they fail** — `cargo test render_curve_chart_draws_axis_scales` y `cargo test render_curve_chart_narrow_plot_omits_mid_x_label` → FAIL (no hay ejes/labels).

- [ ] **Step 3: Reescribir `render_curve_chart`** (reemplaza la función actual completa):

```rust
/// Dibuja el chart en `area` (celda a celda). Orden: ejes/labels → bandas →
/// vertical → curva → puntos. Degenerado si el área es menor a 8x2.
pub fn render_curve_chart(f: &mut Frame, area: Rect, spec: &CurveChartSpec) {
    if area.width < 8 || area.height < 2 {
        return;
    }
    let w = area.width as usize;
    let h = area.height as usize;
    let layout = chart_layout(w, h, spec.y_max);
    let buf = f.buffer_mut();
    let row = |rpm: f64| -> usize {
        layout.plot_h
            - 1
            - ((rpm / spec.y_max).clamp(0.0, 1.0) * (layout.plot_h - 1) as f64).round() as usize
    };
    let col = |temp: f64| -> usize {
        layout.plot_x
            + (temp.clamp(0.0, 100.0) / 100.0 * (layout.plot_w - 1) as f64).round() as usize
    };
    let mut set = |x: usize, y: usize, s: &str| {
        if x < w && y < h {
            buf[(area.x + x as u16, area.y + y as u16)].set_symbol(s);
        }
    };
    if layout.labeled {
        // ticks Y: 0, y_max/2, y_max right-aligned en la franja (el mayor gana)
        let y_label_w = layout.plot_x - 2;
        let mut put_label = |text: &str, x: usize, y: usize| {
            for (i, ch) in text.chars().enumerate() {
                set(x + i, y, &ch.to_string());
            }
        };
        for v in [0.0, spec.y_max / 2.0, spec.y_max] {
            let text = format!("{:.0}", v);
            put_label(&text, y_label_w - text.len(), row(v));
        }
        // ticks X: 0° inicio, 50° centro (si cabe), 100° fin
        let x_row = layout.plot_h + 1;
        put_label("0°", layout.plot_x, x_row);
        if layout.show_mid_x {
            put_label("50°", layout.plot_x + (layout.plot_w - 3) / 2, x_row);
        }
        put_label("100°", w - 4, x_row);
        // ejes: │ columna, ─ fila, └ esquina
        for r in 0..layout.plot_h {
            set(layout.plot_x - 1, r, "│");
        }
        for x in layout.plot_x..w {
            set(x, layout.plot_h, "─");
        }
        set(layout.plot_x - 1, layout.plot_h, "└");
    }
    // bandas clamped (punteadas, columnas pares del plot)
    let band = |rpm: f64, set: &mut dyn FnMut(usize, usize, &str)| {
        let r = row(rpm);
        for x in (0..layout.plot_w).step_by(2) {
            set(layout.plot_x + x, r, "·");
        }
    };
    band(spec.min_rpm, &mut set);
    if let Some(m) = spec.fan_max {
        band(m as f64, &mut set);
    }
    // vertical de la temp actual (solo filas del plot)
    if let Some(t) = spec.current_temp {
        let x = col(t);
        for r in 0..layout.plot_h {
            set(x, r, "┊");
        }
    }
    // curva por segmentos (Bresenham entre columnas consecutivas con valor)
    let vals = column_values(spec.points, layout.plot_w, 0.0, 100.0);
    for (i, v) in vals.iter().enumerate() {
        if i + 1 < vals.len() {
            if let (Some(a), Some(b)) = (v, &vals[i + 1]) {
                for (x, y) in bresenham(
                    (layout.plot_x + i) as u16,
                    row(*a) as u16,
                    (layout.plot_x + i + 1) as u16,
                    row(*b) as u16,
                ) {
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

NOTA de posiciones verificadas para los tests (20×5, y_max 4000): franja labels cols 0-3, `│` col 5, plot cols 6-19 filas 0-2, `─` fila 3, labels X fila 4 (`0°` 6-7, `50°` 11-13, `100°` 16-19). Para 12×5: plot cols 6-11, `100°` cols 8-11.

- [ ] **Step 4: Run tests to verify they pass** — los dos tests nuevos + `render_curve_chart_draws_all_elements` + tests de views (`curve_tab_renders_chart_beside_list` etc.) verdes; suite completa verde y pristine.
- [ ] **Step 5: README** — en la línea de Controles de Curvas, anexar al final `· escalas en ejes X/Y` (después de `bandas min_rpm/máx fan)`).
- [ ] **Step 6: Commit** — `git add src/tui/widgets.rs README.md && git commit -m "feat(tui): escalas en los ejes de la gráfica de curva (ticks Y, X °C, ejes │/─/└)"`
