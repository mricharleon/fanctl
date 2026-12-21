//! Diagnóstico SMC de solo lectura: ventiladores y sensores de temperatura.
//! Uso: `cargo run --release --example probe`
//!
//! No escribe al SMC; es seguro correrlo con fanctl abierto.

#[cfg(target_os = "macos")]
fn main() {
    use fanctl::hardware::FanHardware;
    use fanctl::smc::iokit::IOKitTransport;
    use fanctl::smc::SmcHardware;

    let transport = match IOKitTransport::open() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("ERROR abriendo AppleSMC: {e:#}");
            std::process::exit(1);
        }
    };
    let mut hw = match SmcHardware::new(transport) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("ERROR SmcHardware::new: {e:#}");
            std::process::exit(1);
        }
    };

    println!("fan_count = {}", hw.fan_count());
    match hw.read_fans() {
        Ok(fans) => {
            for f in &fans {
                println!(
                    "Fan{}: actual={:.0}  target={:.0}  min={:.0}  max={:.0}  mode={:?}",
                    f.index, f.actual_rpm, f.target_rpm, f.min_rpm, f.max_rpm, f.mode
                );
            }
        }
        Err(e) => println!("read_fans ERROR: {e:#}"),
    }
    match hw.read_temps() {
        Ok(temps) => {
            for t in &temps {
                println!("Temp {} = {:.1} C", t.sensor, t.celsius);
            }
        }
        Err(e) => println!("read_temps ERROR: {e:#}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("probe: solo macOS (AppleSMC); en otros OS la TUI usa MockHardware");
}
