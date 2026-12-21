//! Transporte SMC: trait + MockTransport para testear SmcHardware en Linux.

use crate::smc::codec::*;

pub trait SmcTransport {
    /// Realiza una llamada struct (selector 2) con un buffer de 80 bytes.
    fn call(&mut self, input: &[u8; SMC_STRUCT_SIZE]) -> anyhow::Result<[u8; SMC_STRUCT_SIZE]>;
}

#[derive(Debug, Clone)]
pub struct MockTransport {
    pub keys: std::collections::HashMap<u32, MockKey>,
    pub calls: Vec<[u8; SMC_STRUCT_SIZE]>,
    pub writes: Vec<(u32, Vec<u8>)>,
    pub fail_write: bool,
}

#[derive(Debug, Clone)]
pub struct MockKey {
    pub data_type: u32,
    pub data_size: u32,
    pub value: f64,
    pub writable: bool,
}

impl MockTransport {
    pub fn new() -> Self {
        MockTransport {
            keys: std::collections::HashMap::new(),
            calls: Vec::new(),
            writes: Vec::new(),
            fail_write: false,
        }
    }

    pub fn insert_flt(&mut self, key: &str, value: f64, writable: bool) {
        self.keys.insert(
            fourcc(key),
            MockKey {
                data_type: fourcc("flt "),
                data_size: 4,
                value,
                writable,
            },
        );
    }

    pub fn insert_ui8(&mut self, key: &str, value: f64, writable: bool) {
        self.keys.insert(
            fourcc(key),
            MockKey {
                data_type: fourcc("ui8 "),
                data_size: 1,
                value,
                writable,
            },
        );
    }
}

impl Default for MockTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl SmcTransport for MockTransport {
    fn call(&mut self, input: &[u8; SMC_STRUCT_SIZE]) -> anyhow::Result<[u8; SMC_STRUCT_SIZE]> {
        self.calls.push(*input);
        let key = u32::from_le_bytes([
            input[OFF_KEY],
            input[OFF_KEY + 1],
            input[OFF_KEY + 2],
            input[OFF_KEY + 3],
        ]);
        let cmd = input[OFF_DATA8];
        let mut out = [0u8; SMC_STRUCT_SIZE];

        match cmd {
            CMD_READ_KEYINFO => {
                let Some(k) = self.keys.get(&key) else {
                    out[OFF_RESULT] = 0x84;
                    return Ok(out);
                };
                out[OFF_KEYINFO_DATA_SIZE..OFF_KEYINFO_DATA_SIZE + 4]
                    .copy_from_slice(&k.data_size.to_le_bytes());
                out[OFF_KEYINFO_DATA_TYPE..OFF_KEYINFO_DATA_TYPE + 4]
                    .copy_from_slice(&k.data_type.to_le_bytes());
                Ok(out)
            }
            CMD_READ_BYTES => {
                let Some(k) = self.keys.get(&key) else {
                    out[OFF_RESULT] = 0x84;
                    return Ok(out);
                };
                let payload = match unfourcc(k.data_type).as_str() {
                    "flt " => encode_flt(k.value as f32).to_vec(),
                    "ui8 " => encode_ui8(k.value as u8).to_vec(),
                    _ => vec![0u8; k.data_size as usize],
                };
                let n = payload.len().min(SMC_STRUCT_SIZE - OFF_BYTES);
                out[OFF_BYTES..OFF_BYTES + n].copy_from_slice(&payload[..n]);
                Ok(out)
            }
            CMD_WRITE_BYTES => {
                let Some(k) = self.keys.get_mut(&key) else {
                    out[OFF_RESULT] = 0x84;
                    return Ok(out);
                };
                if self.fail_write || !k.writable {
                    out[OFF_RESULT] = 0x82;
                    return Ok(out);
                }
                let payload: Vec<u8> = input[OFF_BYTES..OFF_BYTES + k.data_size as usize].to_vec();
                self.writes.push((key, payload.clone()));
                if let Some(v) = decode_value(k.data_type, &payload) {
                    k.value = v;
                }
                Ok(out)
            }
            _ => {
                out[OFF_RESULT] = 0x82;
                Ok(out)
            }
        }
    }
}
