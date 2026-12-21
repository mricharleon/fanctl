use anyhow::Result;
use fanctl::config::Config;

fn main() -> Result<()> {
    // En macOS, escribir al SMC (controlar ventiladores) requiere root.
    #[cfg(target_os = "macos")]
    {
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("fanctl requiere sudo para controlar los ventiladores.");
            eprintln!("Uso: sudo fanctl");
            std::process::exit(1);
        }
    }

    let config_path = Config::default_path();
    let config = Config::load(&config_path)?;

    #[cfg(target_os = "macos")]
    {
        let transport = fanctl::smc::iokit::IOKitTransport::open()?;
        let hardware = fanctl::smc::SmcHardware::new(transport)?;
        fanctl::tui::run(hardware, config, config_path)?;
    }

    #[cfg(not(target_os = "macos"))]
    {
        eprintln!(
            "fanctl controla ventiladores reales solo en macOS (AppleSMC)."
        );
        eprintln!(
            "En {} se usa hardware simulado (MockHardware) para desarrollo.",
            std::env::consts::OS
        );
        let hardware = fanctl::hardware::mock::MockHardware::new(2);
        fanctl::tui::run(hardware, config, config_path)?;
    }

    Ok(())
}