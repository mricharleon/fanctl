//! Widgets reutilizables: gauge de temperatura, sparkline, barra de RPM.

use crate::config::CurvePoint;
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    widgets::{Block, Gauge, Sparkline},
    Frame,
};

/// Color por temperatura: verde < 60, ámbar < 80, rojo >= 80.
pub fn temp_color(celsius: f64) -> Color {
    if celsius < 60.0 {
        Color::Green
    } else if celsius < 80.0 {
        Color::Yellow
    } else {
        Color::Red
    }
}

pub fn render_temp_gauge(f: &mut Frame, area: Rect, sensor: &str, celsius: f64, max: f64) {
    let ratio = if max > 0.0 {
        (celsius / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let gauge = Gauge::default()
        .block(Block::default().title(format!("{sensor} {:.0}°C", celsius)))
        .ratio(ratio)
        .gauge_style(Style::default().fg(temp_color(celsius)));
    f.render_widget(gauge, area);
}

pub fn render_sparkline(f: &mut Frame, area: Rect, data: &[Option<u64>], scale_max: f64) {
    let spark = Sparkline::default()
        .data(data)
        .max(scale_max.max(1.0) as u64);
    f.render_widget(spark, area);
}

/// Ventana de historial para el sparkline: los `width` valores MÁS RECIENTES
/// (no los más viejos — el buffer guarda 150 y el área muestra menos), alineados
/// a la derecha con `None` de relleno a la izquierda cuando el historial es
/// más corto que el área (lo más reciente queda siempre en el borde derecho).
pub fn history_window(data: &[f64], width: usize) -> Vec<Option<u64>> {
    let start = data.len().saturating_sub(width);
    let pad = width.saturating_sub(data.len());
    std::iter::repeat_n(None, pad)
        .chain(
            data[start..]
                .iter()
                .map(|v| Some(v.round().max(0.0) as u64)),
        )
        .collect()
}

pub fn render_fan_bar(f: &mut Frame, area: Rect, index: usize, actual: f32, target: f32, max: f32) {
    let ratio = if max > 0.0 {
        (actual as f64 / max as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let gauge = Gauge::default()
        .block(Block::default().title(format!(
            "Fan{index} act {actual:.0} · obj {target:.0} · máx {max:.0} RPM"
        )))
        .ratio(ratio);
    f.render_widget(gauge, area);
}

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
    let (x1, y1) = (x1 as i64, y1 as i64);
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
    let y_label_w = format!("{y_max:.0}").len();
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

/// Parámetros del chart de curva temp→RPM.
pub struct CurveChartSpec<'a> {
    pub points: &'a [CurvePoint],
    pub min_rpm: f64,
    pub fan_max: Option<f32>,
    pub current_temp: Option<f64>,
    pub y_max: f64,
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CurvePoint;
    use ratatui::{backend::TestBackend, Terminal};

    fn pts() -> Vec<CurvePoint> {
        vec![
            CurvePoint {
                temp: 50.0,
                rpm: 1000.0,
            },
            CurvePoint {
                temp: 80.0,
                rpm: 4000.0,
            },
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

    /// Regresión: con auto-escala (max = el propio dato), temps casi constantes
    /// (74±1 °C) llenaban la barra por completo ('█') y se leía "todo al máximo".
    /// En 1 fila, 74 sobre escala fija 0-100 debe dar '▅' (5/8 de altura);
    /// con la auto-escala vieja (max=74) daría '█'.
    #[test]
    fn fixed_scale_keeps_bars_partial_for_high_constant_data() {
        let mut terminal = Terminal::new(TestBackend::new(10, 1)).unwrap();
        terminal
            .draw(|f| render_sparkline(f, f.area(), &[Some(74u64); 10], 100.0))
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(
            !text.contains('█'),
            "no debe llenar con escala fija: {text}"
        );
        assert!(text.contains('▅'), "altura parcial proporcional: {text}");
    }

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
        assert!(
            text.contains('◆') && text.contains('·') && text.contains('┊') && text.contains('•'),
            "glifos: {text}"
        );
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

    #[test]
    fn history_window_takes_most_recent_and_right_aligns() {
        // Histórico más corto que el área: relleno `None` a la izquierda,
        // lo más reciente siempre al borde derecho.
        assert_eq!(
            history_window(&[1.0, 2.0], 5),
            vec![None, None, None, Some(1), Some(2)]
        );
        // Buffer más largo que el área: los `width` MÁS RECIENTES (no los viejos).
        let data: Vec<f64> = (1..=10).map(|v| v as f64).collect();
        assert_eq!(history_window(&data, 3), vec![Some(8), Some(9), Some(10)]);
    }
}
