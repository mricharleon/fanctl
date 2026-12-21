//! Failsafes de seguridad (puro).

use crate::hardware::TempReading;

/// ¿Algún sensor configurado supera (>=) la temp crítica?
pub fn exceeds_critical(temps: &[TempReading], sensor: &str, critical: f64) -> bool {
    temps
        .iter()
        .filter(|t| t.sensor == sensor)
        .any(|t| t.celsius as f64 >= critical)
}

/// Clamp de RPM a [min, max].
pub fn clamp_rpm(rpm: f64, min: f64, max: f64) -> f64 {
    rpm.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_critical_temp() {
        let temps = vec![TempReading {
            sensor: "CPU".into(),
            celsius: 96.0,
        }];
        assert!(exceeds_critical(&temps, "CPU", 95.0));
        assert!(!exceeds_critical(&temps, "GPU", 95.0));
        let cool = vec![TempReading {
            sensor: "CPU".into(),
            celsius: 50.0,
        }];
        assert!(!exceeds_critical(&cool, "CPU", 95.0));
    }

    #[test]
    fn clamps_rpm() {
        assert_eq!(clamp_rpm(500.0, 1200.0, 5000.0), 1200.0);
        assert_eq!(clamp_rpm(6000.0, 1200.0, 5000.0), 5000.0);
        assert_eq!(clamp_rpm(3000.0, 1200.0, 5000.0), 3000.0);
    }
}
