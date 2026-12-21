//! Vistas de la TUI: dispatch por tab + dashboard + reglas + curvas.

use crate::tui::app::{App, Tab};
use crate::tui::widgets;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};

pub fn render(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(f.area());
    render_header(f, chunks[0], app);
    match app.tab {
        Tab::Dashboard => render_dashboard(f, chunks[1], app),
        Tab::Rules => render_rules(f, chunks[1], app),
        Tab::Curve => render_curve(f, chunks[1], app),
    }
    render_footer(f, chunks[2], app);
}

fn render_header(f: &mut Frame, area: Rect, app: &App) {
    let tabs = ["Dashboard", "Rules", "Curve"];
    let spans: Vec<Span> = tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let active = i == app.tab as usize;
            let style = if active {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            Span::styled(format!(" {t} "), style)
        })
        .collect();
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_footer(f: &mut Frame, area: Rect, app: &App) {
    let mode = app
        .snapshot
        .as_ref()
        .map(|s| format!("{:?}", s.mode))
        .unwrap_or_else(|| "?".into());
    let status = if !app.status.is_empty() {
        app.status.clone()
    } else {
        app.snapshot
            .as_ref()
            .map(|s| s.status.clone())
            .unwrap_or_default()
    };
    let rule = app
        .snapshot
        .as_ref()
        .and_then(|s| s.active_rule.clone())
        .unwrap_or_else(|| "-".into());
    let text = format!("modo:{mode} regla:{rule} | {status} | q salir · 1/2/3 tabs · s guardar");
    f.render_widget(Paragraph::new(text), area);
}

fn render_dashboard(f: &mut Frame, area: Rect, app: &App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title("Dashboard (a:auto  m:manual  r:reglas  c:curva  +/-:RPM)");
    f.render_widget(&block, area);
    let area = block.inner(area);
    let Some(snap) = &app.snapshot else {
        f.render_widget(Paragraph::new("Esperando datos del SMC..."), area);
        return;
    };
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    // Izquierda: temperatura del sensor configurado (gauge + sparkline).
    let sensor = app.config.global.sensor.clone();
    let temp = snap.temps.iter().find(|t| t.sensor == sensor);
    if let Some(t) = temp {
        let left = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(1)])
            .split(cols[0]);
        widgets::render_temp_gauge(f, left[0], &sensor, t.celsius as f64, 100.0);
        // Escala fija 0-100 °C (la misma del gauge): la auto-escala sobre los
        // propios datos llenaba la barra con temps casi constantes y no era
        // legible (ver test en widgets.rs).
        let history = Block::default().title(format!(
            "Historial {sensor} (0-100°C · más reciente a la derecha)"
        ));
        f.render_widget(&history, left[1]);
        // Ventana de las lecturas MÁS RECIENTES alineada a la derecha: el
        // sparkline viejo tomaba las más viejas del buffer de 150 y el gráfico
        // quedaba congelado ~2 min atrás cuando el buffer se llenaba.
        let inner = history.inner(left[1]);
        let data = widgets::history_window(&snap.temp_history, inner.width as usize);
        widgets::render_sparkline(f, inner, &data, 100.0);
    } else {
        f.render_widget(
            Paragraph::new(format!("Sensor {sensor} no disponible")),
            cols[0],
        );
    }

    // Derecha: una barra por ventilador.
    if snap.fans.is_empty() {
        f.render_widget(Paragraph::new("Sin ventiladores detectados"), cols[1]);
    } else {
        let constraints: Vec<Constraint> =
            snap.fans.iter().map(|_| Constraint::Length(3)).collect();
        let fans_area = Layout::default()
            .direction(Direction::Vertical)
            .constraints(constraints)
            .split(cols[1]);
        for (i, fan) in snap.fans.iter().enumerate() {
            widgets::render_fan_bar(
                f,
                fans_area[i],
                fan.index,
                fan.actual_rpm,
                fan.target_rpm,
                fan.max_rpm,
            );
        }
    }
}

fn render_rules(f: &mut Frame, area: Rect, app: &App) {
    if app.config.rules.is_empty() {
        f.render_widget(
            Paragraph::new("Sin reglas. 'a' para agregar, 's' para guardar."),
            area,
        );
        return;
    }
    let items: Vec<ListItem> = app
        .config
        .rules
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let check = if r.enabled { "[x]" } else { "[ ]" };
            let cond = format!(
                "{} {} {:.0}",
                r.condition.sensor,
                fmt_op(r.condition.op),
                r.condition.value
            );
            let action = match &r.action {
                crate::config::Action::Auto => "auto".to_string(),
                crate::config::Action::Rpm { rpm } => format!("{rpm:.0} RPM"),
            };
            let dur = r
                .condition
                .for_secs
                .map(|s| format!(" por {}s", s))
                .unwrap_or_default();
            ListItem::new(Line::from(format!(
                "{check} {}. {cond} → {action}{dur}",
                i + 1
            )))
        })
        .collect();
    let mut state = ListState::default();
    state.select(Some(app.selected_rule.min(app.config.rules.len() - 1)));
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Reglas (espacio:toggle  d:borrar  a:nueva)"),
        )
        .highlight_style(Style::default().bg(Color::DarkGray));
    f.render_stateful_widget(list, area, &mut state);
}

fn render_curve(f: &mut Frame, area: Rect, app: &App) {
    // Split 50/50: lista de puntos a la izquierda, gráfica temp→RPM a la derecha.
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);
    let mut lines: Vec<Line> = Vec::new();
    if app.config.curve.points.is_empty() {
        lines.push(Line::from(
            "Sin puntos. 'a' para agregar, 's' para guardar.",
        ));
    } else {
        for (i, p) in app.config.curve.points.iter().enumerate() {
            lines.push(Line::from(format!(
                "{}. {:.0}°C → {:.0} RPM",
                i + 1,
                p.temp,
                p.rpm
            )));
        }
    }
    // Preview: la temp actual proyectada sobre la curva, ya con el clamp real
    // del engine (min_rpm + máx por fan): lo que se ve acá es lo que se comanda.
    if let Some(snap) = &app.snapshot {
        if let Some(t) = snap
            .temps
            .iter()
            .find(|t| t.sensor == app.config.global.sensor)
        {
            let rpm_str =
                match crate::engine::curve::interpolate(&app.config.curve.points, t.celsius as f64)
                {
                    Some(r) => {
                        let rpms = crate::engine::clamp_rpm_for_fans(&app.config, &snap.fans, r);
                        if rpms.is_empty() {
                            "-".to_string()
                        } else {
                            let lo = rpms.iter().copied().fold(f32::INFINITY, f32::min);
                            let hi = rpms.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                            if (hi - lo).abs() < 0.5 {
                                format!("{lo:.0} RPM")
                            } else {
                                format!("{lo:.0}-{hi:.0} RPM")
                            }
                        }
                    }
                    // Curva no aplica (sin puntos o temp debajo del primer
                    // punto): el engine comanda Auto.
                    None => "auto".into(),
                };
            lines.push(Line::from(format!(
                "→ actual {:.0}°C ⇒ {rpm_str}",
                t.celsius
            )));
        }
    }
    let items: Vec<ListItem> = lines.into_iter().map(ListItem::new).collect();
    let mut state = ListState::default();
    if !app.config.curve.points.is_empty() {
        state.select(Some(
            app.selected_point.min(app.config.curve.points.len() - 1),
        ));
    }
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(format!(
            "Curva [{}] (+/-:temp  r/t:rpm  a:nueva  d:borrar  e:ON/OFF)",
            if app.config.curve.enabled {
                "ON"
            } else {
                "OFF"
            }
        )))
        .highlight_style(Style::default().bg(Color::DarkGray));
    f.render_stateful_widget(list, cols[0], &mut state);

    // Gráfica temp→RPM a la derecha: y_max = máx(puntos, min_rpm, fan_max),
    // temp actual como vertical ┊, bandas punteadas de min_rpm y máx fan.
    let fan_max = app
        .snapshot
        .as_ref()
        .and_then(|s| {
            s.fans
                .iter()
                .map(|f| f.max_rpm as f64)
                .max_by(|a, b| a.partial_cmp(b).unwrap())
        })
        .map(|m| m as f32);
    let y_max = crate::tui::widgets::curve_chart_y_max(
        &app.config.curve.points,
        app.config.global.min_rpm,
        fan_max,
    );
    let current_temp = app
        .snapshot
        .as_ref()
        .and_then(|s| {
            s.temps
                .iter()
                .find(|t| t.sensor == app.config.global.sensor)
        })
        .map(|t| t.celsius as f64);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!("Curva (0-{y_max:.0} RPM)"));
    f.render_widget(&block, cols[1]);
    widgets::render_curve_chart(
        f,
        block.inner(cols[1]),
        &widgets::CurveChartSpec {
            points: &app.config.curve.points,
            min_rpm: app.config.global.min_rpm,
            fan_max,
            current_temp,
            y_max,
        },
    );
}

fn fmt_op(op: crate::config::Op) -> &'static str {
    match op {
        crate::config::Op::Below => "<",
        crate::config::Op::Above => ">",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, CurvePoint};
    use crate::engine::{Mode, Snapshot};
    use crate::hardware::{FanMode, FanReading, TempReading};
    use ratatui::{backend::TestBackend, Terminal};

    fn fake_snapshot() -> Snapshot {
        Snapshot {
            fans: vec![FanReading {
                index: 0,
                actual_rpm: 2000.0,
                target_rpm: 2000.0,
                min_rpm: 1200.0,
                max_rpm: 5000.0,
                mode: FanMode::Auto,
            }],
            temps: vec![TempReading {
                sensor: "CPU".into(),
                celsius: 55.0,
            }],
            mode: Mode::Auto,
            active_rule: None,
            manual_rpm: None,
            status: String::new(),
            temp_history: vec![50.0, 55.0, 60.0],
            rpm_history: vec![vec![2000.0, 2000.0]],
        }
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    #[test]
    fn dashboard_without_snapshot_shows_waiting() {
        let app = App::new(Config::default());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        assert!(buffer_text(&terminal).contains("Esperando"));
    }

    #[test]
    fn dashboard_shows_mode_hints_in_title() {
        let app = App::new(Config::default());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("a:auto"), "hints de modo: {text}");
        assert!(text.contains("r:reglas"), "hints de modo: {text}");
        assert!(text.contains("c:curva"), "hints de modo: {text}");
        assert!(text.contains("+/-:RPM"), "hints de modo: {text}");
    }

    #[test]
    fn dashboard_with_snapshot_renders_fan_and_temp() {
        let mut app = App::new(Config::default());
        app.on_snapshot(fake_snapshot());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("Fan0"), "debe mostrar el fan: {text}");
        assert!(text.contains("CPU"), "debe mostrar el sensor CPU: {text}");
    }

    #[test]
    fn dashboard_sparkline_has_history_label() {
        let mut app = App::new(Config::default());
        app.on_snapshot(fake_snapshot());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("Historial"), "sparkline etiquetado: {text}");
    }

    #[test]
    fn dashboard_history_shows_most_recent_window() {
        let mut app = App::new(Config::default());
        let mut snap = fake_snapshot();
        // 63 lecturas viejas a 10 °C + 37 recientes a 90 °C; el ancho del área
        // en TestBackend 80x24 es 37. El gráfico debe mostrar las recientes
        // (barras altas, muchos '█'); las viejas darían barras bajas (~1 '█').
        snap.temp_history = std::iter::repeat_n(10.0, 63)
            .chain(std::iter::repeat_n(90.0, 37))
            .collect();
        app.on_snapshot(snap);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        let full_bars = text.matches('█').count();
        assert!(
            full_bars > 100,
            "ventana reciente (90 °C) = barras altas: {full_bars} '█'"
        );
    }

    #[test]
    fn fan_bar_shows_actual_target_and_max() {
        let mut app = App::new(Config::default());
        app.on_snapshot(fake_snapshot());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        // fake_snapshot: Fan0 act=2000 obj=2000 máx=5000
        assert!(text.contains("act 2000"), "actual visible: {text}");
        assert!(text.contains("obj 2000"), "objetivo visible: {text}");
        assert!(text.contains("máx 5000"), "máximo visible: {text}");
    }

    #[test]
    fn rules_tab_renders() {
        let mut app = App::new(Config::default());
        app.on_snapshot(fake_snapshot());
        app.tab = Tab::Rules;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        assert!(buffer_text(&terminal).contains("reglas"));
    }

    #[test]
    fn curve_tab_renders() {
        let mut app = App::new(Config::default());
        app.on_snapshot(fake_snapshot());
        app.tab = Tab::Curve;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        assert!(buffer_text(&terminal).contains("Curva"));
    }

    #[test]
    fn curve_tab_shows_enabled_state_in_title() {
        let mut app = App::new(Config::default());
        app.tab = Tab::Curve;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("[OFF]"), "estado OFF visible: {text}");

        let mut app_on = App::new(Config::default());
        app_on.config.curve.enabled = true;
        app_on.tab = Tab::Curve;
        let mut terminal_on = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal_on.draw(|f| render(f, &app_on)).unwrap();
        assert!(
            buffer_text(&terminal_on).contains("[ON]"),
            "estado ON visible"
        );
    }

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
        assert!(
            text.contains("1. 50°C → 1000 RPM"),
            "lista presente: {text}"
        );
    }

    #[test]
    fn curve_preview_shows_clamped_command_not_raw() {
        let mut app = App::new(Config::default());
        app.config.curve.points = vec![
            CurvePoint {
                temp: 55.0,
                rpm: 0.0,
            },
            CurvePoint {
                temp: 70.0,
                rpm: 3000.0,
            },
        ];
        // fake_snapshot: CPU 55.0 (cae exacto en el primer punto → 0 crudo) y
        // Fan0 max=5000; min_rpm default 1200 → se comanda 1200.
        app.on_snapshot(fake_snapshot());
        app.tab = Tab::Curve;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("⇒ 1200 RPM"),
            "preview = valor comandado (clamped): {text}"
        );
        assert!(
            !text.contains("⇒ 0 RPM"),
            "preview no debe ser crudo: {text}"
        );
    }

    #[test]
    fn curve_preview_below_first_point_shows_auto() {
        let mut app = App::new(Config::default());
        app.config.curve.points = vec![CurvePoint {
            temp: 55.0,
            rpm: 0.0,
        }];
        // fake_snapshot trae CPU 55.0; lo bajo a 42 (debajo del primer punto).
        let mut snap = fake_snapshot();
        snap.temps[0].celsius = 42.0;
        app.snapshot = Some(snap);
        app.tab = Tab::Curve;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| render(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("⇒ auto"), "preview auto: {text}");
    }
}
