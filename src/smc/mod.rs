//! Capa SMC: codec puro, transporte, descubrimiento de keys y hardware real.

pub mod codec;
pub mod keys;
pub mod sensors;
pub mod transport;

#[cfg(target_os = "macos")]
pub mod iokit;

use anyhow::{Context, Result};
use transport::SmcTransport;

use crate::hardware::{FanHardware, FanMode, FanReading, TempReading};
use crate::smc::codec::*;
use crate::smc::keys::*;

/// Hardware SMC genérico sobre cualquier `SmcTransport`.
pub struct SmcHardware<T: SmcTransport> {
    transport: T,
    fan_count: usize,
    mode_casing: ModeCasing,
    has_ftst: bool,
    temp_keys: Vec<(u32, String)>,
}

impl<T: SmcTransport> SmcHardware<T> {
    pub fn new(mut transport: T) -> Result<Self> {
        // Descubrir FNum
        let fan_count = Self::read_key_f64(&mut transport, FNUM_KEY)? as usize;
        // Probe de casing del modo: F0Md vs F0md
        let mode_casing = Self::probe_mode_casing(&mut transport)?;
        // ¿Existe Ftst?
        let has_ftst = Self::key_exists(&mut transport, FTST_KEY);
        // Descubrir sensores de temp (keys conocidas + probe)
        let temp_keys = Self::discover_temp_keys(&mut transport);

        Ok(SmcHardware {
            transport,
            fan_count,
            mode_casing,
            has_ftst,
            temp_keys,
        })
    }

    fn read_key_f64(transport: &mut T, key: u32) -> Result<f64> {
        // keyinfo
        let info_req = build_keyinfo_request(key);
        let info = transport.call(&info_req).context("keyinfo call")?;
        parse_response(&info)?;
        let data_size = u32::from_le_bytes([
            info[OFF_KEYINFO_DATA_SIZE],
            info[OFF_KEYINFO_DATA_SIZE + 1],
            info[OFF_KEYINFO_DATA_SIZE + 2],
            info[OFF_KEYINFO_DATA_SIZE + 3],
        ]);
        let data_type = u32::from_le_bytes([
            info[OFF_KEYINFO_DATA_TYPE],
            info[OFF_KEYINFO_DATA_TYPE + 1],
            info[OFF_KEYINFO_DATA_TYPE + 2],
            info[OFF_KEYINFO_DATA_TYPE + 3],
        ]);
        // T4-C2: un keyinfo malformado puede reportar data_size > capacidad del
        // payload (80-48=32 bytes); sin clamp el slice de abajo paniquea.
        let data_size = data_size.min((SMC_STRUCT_SIZE - OFF_BYTES) as u32); // capacidad del payload
                                                                             // read bytes
        let read_req = build_read_request(key, data_size);
        let out = transport.call(&read_req).context("read call")?;
        parse_response(&out)?;
        let bytes = &out[OFF_BYTES..OFF_BYTES + data_size as usize];
        decode_value(data_type, bytes).with_context(|| format!("decodifying key {}", unfourcc(key)))
    }

    fn key_exists(transport: &mut T, key: u32) -> bool {
        let req = build_keyinfo_request(key);
        match transport.call(&req) {
            Ok(out) => out[OFF_RESULT] == 0,
            Err(_) => false,
        }
    }

    fn probe_mode_casing(transport: &mut T) -> Result<ModeCasing> {
        if Self::key_exists(transport, fan_mode_key(0, ModeCasing::Upper)) {
            Ok(ModeCasing::Upper)
        } else if Self::key_exists(transport, fan_mode_key(0, ModeCasing::Lower)) {
            Ok(ModeCasing::Lower)
        } else {
            anyhow::bail!("no fan mode key found (F0Md/F0md)");
        }
    }

    fn discover_temp_keys(transport: &mut T) -> Vec<(u32, String)> {
        let candidates = [
            "TC0P", "Tp09", "Tp0T", "TPT0", "TG0P", "Tg0T", "TB0T", "TC0D", "TCGC",
        ];
        let mut out = Vec::new();
        for c in candidates {
            let k = fourcc(c);
            if Self::key_exists(transport, k) {
                if let Some(name) = sensors::sensor_name(c) {
                    // evitar duplicar el mismo nombre
                    if !out.iter().any(|(_, n)| n == name) {
                        out.push((k, name.to_string()));
                    }
                }
            }
        }
        out
    }

    /// Escribe una key ui8 (modo) con reintentos.
    fn write_ui8(transport: &mut T, key: u32, value: u8) -> Result<()> {
        let payload = encode_ui8(value);
        let req = build_write_request(key, fourcc("ui8 "), 1, &payload);
        let out = transport.call(&req)?;
        parse_response(&out).map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// Escribe una key flt (target RPM).
    fn write_flt(transport: &mut T, key: u32, value: f32) -> Result<()> {
        let payload = encode_flt(value);
        let req = build_write_request(key, fourcc("flt "), 4, &payload);
        let out = transport.call(&req)?;
        parse_response(&out).map_err(|e| anyhow::anyhow!("{e}"))
    }
}

impl<T: SmcTransport> FanHardware for SmcHardware<T> {
    fn fan_count(&self) -> usize {
        self.fan_count
    }

    fn read_fans(&mut self) -> Result<Vec<FanReading>> {
        let mut fans = Vec::with_capacity(self.fan_count);
        for i in 0..self.fan_count {
            let actual = Self::read_key_f64(&mut self.transport, fan_actual_key(i)).unwrap_or(0.0);
            let target = Self::read_key_f64(&mut self.transport, fan_target_key(i)).unwrap_or(0.0);
            let min = Self::read_key_f64(&mut self.transport, fan_min_key(i)).unwrap_or(0.0);
            let max = Self::read_key_f64(&mut self.transport, fan_max_key(i)).unwrap_or(5000.0);
            let mode_val =
                Self::read_key_f64(&mut self.transport, fan_mode_key(i, self.mode_casing))
                    .unwrap_or(0.0);
            fans.push(FanReading {
                index: i,
                actual_rpm: actual as f32,
                target_rpm: target as f32,
                min_rpm: min as f32,
                max_rpm: max as f32,
                mode: FanMode::from_smc(mode_val as u8),
            });
        }
        Ok(fans)
    }

    fn read_temps(&mut self) -> Result<Vec<TempReading>> {
        let mut temps = Vec::new();
        for (key, name) in &self.temp_keys {
            if let Ok(v) = Self::read_key_f64(&mut self.transport, *key) {
                temps.push(TempReading {
                    sensor: name.clone(),
                    celsius: v as f32,
                });
            }
        }
        Ok(temps)
    }

    fn set_fan_mode(&mut self, index: usize, mode: FanMode) -> Result<()> {
        let mode_key = fan_mode_key(index, self.mode_casing);
        // En M3/M4 puede requerir desbloqueo Ftst si el modo actual es System(3).
        let needs_unlock = self.has_ftst
            && Self::read_key_f64(&mut self.transport, mode_key).unwrap_or(0.0) as u8 == 3;
        if needs_unlock {
            Self::write_ui8(&mut self.transport, FTST_KEY, 1)?;
            // reintento hasta que el modo acepte (hasta ~5s). Si se agotan los
            // reintentos sin ningún intento exitoso, se propaga el último error
            // en vez de silenciarse (T4-C1: un Ok aquí haría creer al llamador
            // que el modo se escribió cuando nunca aterrizó).
            let mut last_err: Option<anyhow::Error> = None;
            for _ in 0..50 {
                match Self::write_ui8(&mut self.transport, mode_key, mode.to_smc()) {
                    Ok(()) => {
                        last_err = None;
                        break;
                    }
                    Err(e) => {
                        last_err = Some(e);
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
            if let Some(e) = last_err {
                // Liberar Ftst best-effort aunque la escritura de modo no haya aterrizado.
                let _ = Self::write_ui8(&mut self.transport, FTST_KEY, 0);
                return Err(anyhow::anyhow!(
                    "set_fan_mode: mode write for fan {index} (key {}) failed after all retries: {e}",
                    unfourcc(mode_key)
                ));
            }
        } else {
            Self::write_ui8(&mut self.transport, mode_key, mode.to_smc())?;
        }
        // Al volver a auto y haber usado Ftst, liberar Ftst.
        if mode == FanMode::Auto && needs_unlock {
            let _ = Self::write_ui8(&mut self.transport, FTST_KEY, 0);
        }
        Ok(())
    }

    fn set_fan_target_rpm(&mut self, index: usize, rpm: f32) -> Result<()> {
        Self::write_flt(&mut self.transport, fan_target_key(index), rpm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smc::transport::MockTransport;

    fn smc_with_fans(n: usize) -> MockTransport {
        let mut t = MockTransport::new();
        t.insert_ui8("FNum", n as f64, false);
        for i in 0..n {
            t.insert_flt(&format!("F{i}Ac"), 2000.0 + i as f64, false);
            t.insert_flt(&format!("F{i}Tg"), 0.0, true);
            t.insert_flt(&format!("F{i}Mn"), 1200.0, false);
            t.insert_flt(&format!("F{i}Mx"), 5000.0, false);
            t.insert_ui8(&format!("F{i}Md"), 0.0, true); // mode upper, writable
        }
        t.insert_flt("TC0P", 50.0, false); // CPU temp
        t
    }

    #[test]
    fn discovers_fan_count_and_temps() {
        let t = smc_with_fans(2);
        let hw = SmcHardware::new(t).unwrap();
        assert_eq!(hw.fan_count(), 2);
        assert_eq!(hw.mode_casing, ModeCasing::Upper);
    }

    #[test]
    fn reads_fans_and_temps() {
        let t = smc_with_fans(1);
        let mut hw = SmcHardware::new(t).unwrap();
        let fans = hw.read_fans().unwrap();
        assert_eq!(fans.len(), 1);
        assert!((fans[0].actual_rpm - 2000.0).abs() < 1.0);
        assert!((fans[0].max_rpm - 5000.0).abs() < 1.0);
        let temps = hw.read_temps().unwrap();
        assert!(temps.iter().any(|t| t.sensor == "CPU"));
    }

    #[test]
    fn sets_fan_mode_and_target() {
        let t = smc_with_fans(1);
        let mut hw = SmcHardware::new(t).unwrap();
        hw.set_fan_mode(0, FanMode::Manual).unwrap();
        hw.set_fan_target_rpm(0, 4000.0).unwrap();
        // verificar que el target se escribió
        let fans = hw.read_fans().unwrap();
        assert!((fans[0].target_rpm - 4000.0).abs() < 1.0);
    }

    #[test]
    fn write_failure_propagates() {
        let mut t = smc_with_fans(1);
        t.fail_write = true;
        let mut hw = SmcHardware::new(t).unwrap();
        // FNum/keys de mode son writable=false para FNum; set_fan_mode escribe F0Md (writable)
        // con fail_write=true la escritura debe fallar
        assert!(hw.set_fan_mode(0, FanMode::Manual).is_err());
    }

    /// Ftst *success* path (T4-C1 fix): exercise the unlock branch without the
    /// slow 50×100ms sleeps. Ftst exists + F0Md starts at System(3) => needs_unlock
    /// is true; Manual(1) lands on the first attempt, so the loop breaks immediately.
    #[test]
    fn ftst_unlock_success_sets_mode() {
        let mut t = MockTransport::new();
        t.insert_ui8("FNum", 1.0, false);
        t.insert_ui8("F0Md", 3.0, true); // System(3) -> dispara la rama Ftst unlock
        t.insert_ui8("Ftst", 0.0, true); // Ftst existe y es writable -> has_ftst=true
        let mut hw = SmcHardware::new(t).unwrap();
        hw.set_fan_mode(0, FanMode::Manual).unwrap();
        // el modo aterrizó: F0Md quedó en 1 (Manual) y se puede leer de vuelta
        let fans = hw.read_fans().unwrap();
        assert_eq!(fans[0].mode, FanMode::Manual);
    }

    /// T4-C2 regression: un keyinfo malformado que reporta data_size mayor que la
    /// capacidad del payload (32 bytes) debe clamparse sin paniquear al slice.
    /// Sin el clamp en read_key_f64, `&out[48..88]` paniquea (buffer de 80 bytes).
    #[test]
    fn malformed_keyinfo_data_size_is_clamped() {
        let mut t = smc_with_fans(1);
        // FNum malformado: data_size=40 > 32 bytes de capacidad del payload
        t.keys.get_mut(&FNUM_KEY).unwrap().data_size = 40;
        let hw = SmcHardware::new(t).unwrap();
        assert_eq!(hw.fan_count(), 1);
    }
}
