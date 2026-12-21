//! MockHardware: implementación de FanHardware en memoria para tests.

use crate::hardware::{FanHardware, FanMode, FanReading, TempReading};

#[derive(Debug, Clone)]
pub struct MockHardware {
    pub fans: Vec<FanReading>,
    pub temps: Vec<TempReading>,
    pub mode_calls: Vec<(usize, FanMode)>,
    pub target_calls: Vec<(usize, f32)>,
    pub fail_writes: bool,
}

impl MockHardware {
    pub fn new(fan_count: usize) -> Self {
        let fans = (0..fan_count)
            .map(|i| FanReading {
                index: i,
                actual_rpm: 0.0,
                target_rpm: 0.0,
                min_rpm: 1200.0,
                max_rpm: 5000.0,
                mode: FanMode::Auto,
            })
            .collect();
        MockHardware {
            fans,
            temps: vec![TempReading {
                sensor: "CPU".into(),
                celsius: 45.0,
            }],
            mode_calls: Vec::new(),
            target_calls: Vec::new(),
            fail_writes: false,
        }
    }
}

impl FanHardware for MockHardware {
    fn fan_count(&self) -> usize {
        self.fans.len()
    }

    fn read_fans(&mut self) -> anyhow::Result<Vec<FanReading>> {
        Ok(self.fans.clone())
    }

    fn read_temps(&mut self) -> anyhow::Result<Vec<TempReading>> {
        Ok(self.temps.clone())
    }

    fn set_fan_mode(&mut self, index: usize, mode: FanMode) -> anyhow::Result<()> {
        if self.fail_writes {
            anyhow::bail!("mock: write failure");
        }
        self.mode_calls.push((index, mode));
        if let Some(f) = self.fans.iter_mut().find(|f| f.index == index) {
            f.mode = mode;
        }
        Ok(())
    }

    fn set_fan_target_rpm(&mut self, index: usize, rpm: f32) -> anyhow::Result<()> {
        if self.fail_writes {
            anyhow::bail!("mock: write failure");
        }
        self.target_calls.push((index, rpm));
        if let Some(f) = self.fans.iter_mut().find(|f| f.index == index) {
            f.target_rpm = rpm;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::{FanHardware, FanMode, TempReading};

    #[test]
    fn mock_reads_configured_fans_and_temps() {
        let mut hw = MockHardware::new(2);
        hw.temps = vec![TempReading {
            sensor: "CPU".into(),
            celsius: 55.0,
        }];
        let fans = hw.read_fans().unwrap();
        assert_eq!(fans.len(), 2);
        assert_eq!(hw.fan_count(), 2);
        let temps = hw.read_temps().unwrap();
        assert_eq!(temps[0].celsius, 55.0);
    }

    #[test]
    fn mock_records_write_calls() {
        let mut hw = MockHardware::new(1);
        hw.set_fan_mode(0, FanMode::Manual).unwrap();
        hw.set_fan_target_rpm(0, 4000.0).unwrap();
        assert_eq!(hw.mode_calls, vec![(0, FanMode::Manual)]);
        assert_eq!(hw.target_calls, vec![(0, 4000.0)]);
        assert_eq!(hw.fans[0].mode, FanMode::Manual);
        assert_eq!(hw.fans[0].target_rpm, 4000.0);
    }

    #[test]
    fn mock_can_simulate_write_failure() {
        let mut hw = MockHardware::new(1);
        hw.fail_writes = true;
        assert!(hw.set_fan_mode(0, FanMode::Manual).is_err());
    }
}
