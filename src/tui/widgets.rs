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

pub fn render_sparkline(f: &mut Frame, area: Rect, data: &[f64]) {
    let ints: Vec<u64> = data.iter().map(|v| (*v).round().max(0.0) as u64).collect();
    let max = ints.iter().copied().max().unwrap_or(1);
    let spark = Sparkline::default().data(&ints).max(max);
    f.render_widget(spark, area);
}

pub fn render_fan_bar(f: &mut Frame, area: Rect, index: usize, actual: f32, target: f32, max: f32) {
    let ratio = if max > 0.0 {
        (actual as f64 / max as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let gauge = Gauge::default()
        .block(Block::default().title(format!("Fan{index}  {actual:.0}/{target:.0} RPM")))
        .ratio(ratio);
    f.render_widget(gauge, area);
}
