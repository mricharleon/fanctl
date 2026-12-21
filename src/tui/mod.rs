//! Orquestación de la TUI: terminal, hilos, event loop.

pub mod app;
pub mod views;
pub mod widgets;

use anyhow::Result;
use crossterm::{
    event::{self, Event},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::engine::controller::Controller;
use crate::engine::{Command, Mode, Snapshot};
use crate::hardware::FanHardware;
use crate::tui::app::App;

/// Arranca la TUI. El hilo de evaluación posee el hardware y el controller;
/// al detectar que la UI salió (canal de comandos cerrado), devuelve los
/// ventiladores a auto antes de terminar (cleanup determinista).
pub fn run<H: FanHardware + Send + 'static>(
    hardware: H,
    config: Config,
    config_path: PathBuf,
) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
    let (snap_tx, snap_rx) = mpsc::channel::<Snapshot>();

    // Clone antes de mover `config` al hilo de evaluación.
    let app_config = config.clone();
    let handle = std::thread::spawn(move || {
        let mut controller = Controller::new(hardware, config);
        let mut last_tick = Instant::now();
        // Reloj monotónico para `now_ms` (reglas `for_secs`); `last_tick` solo
        // marca cadencia. Desvía la línea del brief según ruling del
        // controller: con `last_tick.elapsed()` now_ms sería constante y las
        // reglas con for_secs nunca dispararían.
        let start = Instant::now();
        loop {
            // Drena comandos; si el canal se cierra (la UI salió), cleanup y salir.
            let mut quit = false;
            loop {
                match cmd_rx.try_recv() {
                    Ok(cmd) => controller.apply_command(cmd),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        quit = true;
                        break;
                    }
                }
            }
            if quit {
                cleanup(&mut controller);
                return;
            }

            let interval = controller.config().global.poll_interval_ms;
            if last_tick.elapsed() >= Duration::from_millis(interval) {
                let now = start.elapsed().as_millis() as u64;
                let snap = controller.tick(now);
                if snap_tx.send(snap).is_err() {
                    cleanup(&mut controller);
                    return;
                }
                last_tick = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    });

    let mut app = App::new(app_config);
    let result = event_loop(&mut terminal, &mut app, &cmd_tx, &snap_rx, &config_path);

    // Soltar cmd_tx -> el hilo de evaluación detecta la desconexión y hace cleanup.
    drop(cmd_tx);
    // T12-M1: se traga el panic del hilo (join -> Err); Finding 1 eliminó el único vector de panic conocido (clamp min_rpm>max_rpm).
    let _ = handle.join();

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    result
}

/// Devuelve los ventiladores a auto (cleanup al salir).
fn cleanup<H: FanHardware>(controller: &mut Controller<H>) {
    controller.apply_command(Command::SetMode(Mode::Auto));
    let _ = controller.tick(0);
}

fn event_loop<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    cmd_tx: &mpsc::Sender<Command>,
    snap_rx: &mpsc::Receiver<Snapshot>,
    config_path: &Path,
) -> Result<()>
where
    // `?` sobre `terminal.draw` necesita que el error del backend convierta a
    // `anyhow::Error` (requiere Send + Sync + 'static; el trait Backend de
    // ratatui 0.30 solo exige `core::error::Error`).
    B::Error: Send + Sync + 'static,
{
    loop {
        terminal.draw(|f| views::render(f, app))?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) => {
                    if let Some(cmd) = app.handle_key(key) {
                        let _ = cmd_tx.send(cmd);
                    }
                    if app.config_dirty {
                        let _ = cmd_tx.send(Command::UpdateConfig(app.config.clone()));
                        app.config_dirty = false;
                    }
                    if app.needs_save {
                        match app.config.save(config_path) {
                            Ok(_) => app.status = "config guardada".into(),
                            Err(e) => app.status = format!("error al guardar: {e}"),
                        }
                        app.needs_save = false;
                    }
                    if app.should_quit {
                        break;
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
        while let Ok(snap) = snap_rx.try_recv() {
            app.on_snapshot(snap);
        }
    }
    Ok(())
}
