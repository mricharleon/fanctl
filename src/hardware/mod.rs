use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FanMode {
    Auto,
    Manual,
    System,
}

impl FanMode {
    pub fn to_smc(self) -> u8 {
        match self {
            FanMode::Auto => 0,
            FanMode::Manual => 1,
            FanMode::System => 3,
        }
    }

    pub fn from_smc(v: u8) -> Self {
        match v {
            0 => FanMode::Auto,
            1 => FanMode::Manual,
            _ => FanMode::System,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FanReading {
    pub index: usize,
    pub actual_rpm: f32,
    pub target_rpm: f32,
    pub min_rpm: f32,
    pub max_rpm: f32,
    pub mode: FanMode,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TempReading {
    pub sensor: String,
    pub celsius: f32,
}

pub trait FanHardware {
    fn fan_count(&self) -> usize;
    fn read_fans(&mut self) -> anyhow::Result<Vec<FanReading>>;
    fn read_temps(&mut self) -> anyhow::Result<Vec<TempReading>>;
    fn set_fan_mode(&mut self, index: usize, mode: FanMode) -> anyhow::Result<()>;
    fn set_fan_target_rpm(&mut self, index: usize, rpm: f32) -> anyhow::Result<()>;
}

pub mod mock;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_smc_roundtrip() {
        assert_eq!(FanMode::Auto.to_smc(), 0);
        assert_eq!(FanMode::Manual.to_smc(), 1);
        assert_eq!(FanMode::System.to_smc(), 3);
        assert_eq!(FanMode::from_smc(0), FanMode::Auto);
        assert_eq!(FanMode::from_smc(1), FanMode::Manual);
        assert_eq!(FanMode::from_smc(3), FanMode::System);
        // fallback documentado: valores desconocidos → System
        assert_eq!(FanMode::from_smc(2), FanMode::System);
        assert_eq!(FanMode::from_smc(255), FanMode::System);
    }
}
