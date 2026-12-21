//! Widgets reutilizables: gauge de temperatura, sparkline, barra de RPM.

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

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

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
