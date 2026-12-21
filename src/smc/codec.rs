//! Codec SMC puro: FourCC, encode/decode de valores, construcción/parseo de
//! buffers de 80 bytes. Platform-independent (testeable en Linux).

use std::fmt;

pub const SMC_STRUCT_SIZE: usize = 80;
pub const OFF_KEY: usize = 0;
pub const OFF_KEYINFO_DATA_SIZE: usize = 28;
pub const OFF_KEYINFO_DATA_TYPE: usize = 32;
pub const OFF_RESULT: usize = 40;
pub const OFF_STATUS: usize = 41;
pub const OFF_DATA8: usize = 42;
pub const OFF_DATA32: usize = 44;
pub const OFF_BYTES: usize = 48;

pub const CMD_READ_BYTES: u8 = 5;
pub const CMD_WRITE_BYTES: u8 = 6;
pub const CMD_GET_KEY_FROM_INDEX: u8 = 8;
pub const CMD_READ_KEYINFO: u8 = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmcError {
    KeyNotFound,
    BadCommand,
    NotPrivileged,
    Other(u32),
}

impl fmt::Display for SmcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SmcError::KeyNotFound => write!(f, "SMC key not found (0x84)"),
            SmcError::BadCommand => write!(f, "SMC bad command (0x82)"),
            SmcError::NotPrivileged => write!(f, "SMC not privileged (need root)"),
            SmcError::Other(c) => write!(f, "SMC error 0x{c:x}"),
        }
    }
}

impl std::error::Error for SmcError {}

/// Empaqueta 4 chars ASCII en un u32 (primer char en el byte más significativo).
pub fn fourcc(s: &str) -> u32 {
    let b = s.as_bytes();
    assert!(b.len() == 4, "FourCC debe ser 4 bytes: {s:?}");
    ((b[0] as u32) << 24) | ((b[1] as u32) << 16) | ((b[2] as u32) << 8) | (b[3] as u32)
}

pub fn unfourcc(v: u32) -> String {
    let b = [(v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8];
    String::from_utf8_lossy(&b).into_owned()
}

/// Decodifica un valor SMC según su data type (FourCC). Apple Silicon usa
/// `flt ` (f32 LE); Intel usa `fpe2`/`sp78` (BE).
pub fn decode_value(data_type: u32, bytes: &[u8]) -> Option<f64> {
    match unfourcc(data_type).as_str() {
        "flt " => {
            if bytes.len() < 4 {
                return None;
            }
            Some(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f64)
        }
        "fpe2" => {
            if bytes.len() < 2 {
                return None;
            }
            let raw = ((bytes[0] as u16) << 8) | bytes[1] as u16; // BE
            Some(raw as f64 / 4.0)
        }
        "sp78" => {
            if bytes.len() < 2 {
                return None;
            }
            let raw = ((bytes[0] as u16) << 8) | bytes[1] as u16; // BE signed 8.8
            Some(raw as i16 as f64 / 256.0)
        }
        "ui8 " => Some(*bytes.first()? as f64),
        "ui16" => {
            if bytes.len() < 2 {
                return None;
            }
            let raw = ((bytes[0] as u16) << 8) | bytes[1] as u16;
            Some(raw as f64)
        }
        "ui32" => {
            if bytes.len() < 4 {
                return None;
            }
            let raw = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            Some(raw as f64)
        }
        "si8 " => Some(*bytes.first()? as i8 as f64),
        "si16" => {
            if bytes.len() < 2 {
                return None;
            }
            let raw = ((bytes[0] as u16) << 8) | bytes[1] as u16;
            Some(raw as i16 as f64)
        }
        _ => None,
    }
}

pub fn encode_flt(v: f32) -> [u8; 4] {
    v.to_le_bytes()
}

pub fn encode_ui8(v: u8) -> [u8; 1] {
    [v]
}

pub fn encode_fpe2(v: f32) -> [u8; 2] {
    let raw = (v * 4.0).round() as u16; // 14.2 fixed
    raw.to_be_bytes()
}

pub fn build_keyinfo_request(key: u32) -> [u8; SMC_STRUCT_SIZE] {
    let mut buf = [0u8; SMC_STRUCT_SIZE];
    buf[OFF_KEY..OFF_KEY + 4].copy_from_slice(&key.to_le_bytes());
    buf[OFF_DATA8] = CMD_READ_KEYINFO;
    buf
}

pub fn build_read_request(key: u32, data_size: u32) -> [u8; SMC_STRUCT_SIZE] {
    let mut buf = [0u8; SMC_STRUCT_SIZE];
    buf[OFF_KEY..OFF_KEY + 4].copy_from_slice(&key.to_le_bytes());
    buf[OFF_KEYINFO_DATA_SIZE..OFF_KEYINFO_DATA_SIZE + 4].copy_from_slice(&data_size.to_le_bytes());
    buf[OFF_DATA8] = CMD_READ_BYTES;
    buf
}

/// T3-M2: truncado defensivo; los callers actuales (write_ui8/write_flt) pasan payloads de <= 4 bytes.
pub fn build_write_request(
    key: u32,
    data_type: u32,
    data_size: u32,
    payload: &[u8],
) -> [u8; SMC_STRUCT_SIZE] {
    let mut buf = [0u8; SMC_STRUCT_SIZE];
    buf[OFF_KEY..OFF_KEY + 4].copy_from_slice(&key.to_le_bytes());
    buf[OFF_KEYINFO_DATA_SIZE..OFF_KEYINFO_DATA_SIZE + 4].copy_from_slice(&data_size.to_le_bytes());
    buf[OFF_KEYINFO_DATA_TYPE..OFF_KEYINFO_DATA_TYPE + 4].copy_from_slice(&data_type.to_le_bytes());
    let n = payload.len().min(SMC_STRUCT_SIZE - OFF_BYTES);
    buf[OFF_BYTES..OFF_BYTES + n].copy_from_slice(&payload[..n]);
    buf[OFF_DATA8] = CMD_WRITE_BYTES;
    buf
}

pub fn map_smc_error(code: u8) -> SmcError {
    match code {
        0x84 => SmcError::KeyNotFound,
        0x82 => SmcError::BadCommand,
        _ => SmcError::Other(code as u32),
    }
}

/// Verifica el campo `result` de la respuesta. Ok si result == 0.
pub fn parse_response(buf: &[u8; SMC_STRUCT_SIZE]) -> Result<(), SmcError> {
    let result = buf[OFF_RESULT];
    if result == 0 {
        Ok(())
    } else {
        Err(map_smc_error(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourcc_roundtrip() {
        assert_eq!(fourcc("F0Ac"), 0x46304163);
        assert_eq!(unfourcc(0x46304163), "F0Ac");
        assert_eq!(fourcc("flt "), 0x666C7420); // 'f','l','t',' '
        assert_eq!(fourcc("ui8 "), 0x75693820);
    }

    #[test]
    fn decode_flt_little_endian() {
        // 3000.0 f32 LE = 00 80 3b 45  (verificado contra smcFanControl)
        let bytes = [0x00u8, 0x80, 0x3B, 0x45];
        let v = decode_value(fourcc("flt "), &bytes).unwrap();
        assert!((v - 3000.0).abs() < 0.01);
    }

    #[test]
    fn decode_fpe2_big_endian_div4() {
        // raw 12000 (BE) -> 12000/4 = 3000.0
        let bytes = [(12000u16 >> 8) as u8, (12000u16 & 0xff) as u8];
        let v = decode_value(fourcc("fpe2"), &bytes).unwrap();
        assert!((v - 3000.0).abs() < 0.01);
    }

    #[test]
    fn decode_sp78_signed_8p8() {
        // 45.5 °C en sp78 = 45*256 + 128 = 11648 (BE), signed
        let raw: i16 = 11648;
        let bytes = [(raw >> 8) as u8, (raw & 0xff) as u8];
        let v = decode_value(fourcc("sp78"), &bytes).unwrap();
        assert!((v - 45.5).abs() < 0.01);
    }

    #[test]
    fn decode_ui8_and_ui16() {
        assert_eq!(decode_value(fourcc("ui8 "), &[7]).unwrap(), 7.0);
        let bytes = [0x0Bu8, 0x2Au8]; // 0x0B2A = 2858 BE
        assert_eq!(decode_value(fourcc("ui16"), &bytes).unwrap(), 2858.0);
    }

    #[test]
    fn decode_unknown_type_is_none() {
        assert!(decode_value(fourcc("????"), &[0]).is_none());
    }

    #[test]
    fn encode_flt_little_endian() {
        assert_eq!(encode_flt(3000.0), [0x00, 0x80, 0x3B, 0x45]);
    }

    #[test]
    fn encode_ui8_single_byte() {
        assert_eq!(encode_ui8(1), [1]);
    }

    #[test]
    fn encode_fpe2_big_endian() {
        // 3000.0 * 4 = 12000 -> BE
        assert_eq!(
            encode_fpe2(3000.0),
            [(12000u16 >> 8) as u8, (12000u16 & 0xff) as u8]
        );
    }

    #[test]
    fn build_keyinfo_request_sets_key_and_cmd() {
        let req = build_keyinfo_request(fourcc("F0Ac"));
        assert_eq!(&req[0..4], &fourcc("F0Ac").to_le_bytes());
        assert_eq!(req[OFF_DATA8], CMD_READ_KEYINFO);
        assert_eq!(req.len(), SMC_STRUCT_SIZE);
    }

    #[test]
    fn build_read_request_sets_size_and_cmd() {
        let req = build_read_request(fourcc("F0Ac"), 4);
        assert_eq!(&req[OFF_KEY..OFF_KEY + 4], &fourcc("F0Ac").to_le_bytes());
        assert_eq!(
            &req[OFF_KEYINFO_DATA_SIZE..OFF_KEYINFO_DATA_SIZE + 4],
            &4u32.to_le_bytes()
        );
        assert_eq!(req[OFF_DATA8], CMD_READ_BYTES);
    }

    #[test]
    fn build_write_request_sets_type_size_payload_cmd() {
        let payload = encode_flt(4000.0);
        let req = build_write_request(fourcc("F0Tg"), fourcc("flt "), 4, &payload);
        assert_eq!(
            &req[OFF_KEYINFO_DATA_TYPE..OFF_KEYINFO_DATA_TYPE + 4],
            &fourcc("flt ").to_le_bytes()
        );
        assert_eq!(
            &req[OFF_KEYINFO_DATA_SIZE..OFF_KEYINFO_DATA_SIZE + 4],
            &4u32.to_le_bytes()
        );
        assert_eq!(&req[OFF_BYTES..OFF_BYTES + 4], &payload);
        assert_eq!(req[OFF_DATA8], CMD_WRITE_BYTES);
    }

    #[test]
    fn parse_response_ok_and_errors() {
        let mut ok = [0u8; 80];
        ok[OFF_RESULT] = 0;
        assert!(parse_response(&ok).is_ok());

        let mut notfound = [0u8; 80];
        notfound[OFF_RESULT] = 0x84;
        assert_eq!(parse_response(&notfound), Err(SmcError::KeyNotFound));

        let mut badcmd = [0u8; 80];
        badcmd[OFF_RESULT] = 0x82;
        assert_eq!(parse_response(&badcmd), Err(SmcError::BadCommand));
    }

    #[test]
    fn map_smc_error_codes() {
        assert_eq!(map_smc_error(0x84), SmcError::KeyNotFound);
        assert_eq!(map_smc_error(0x82), SmcError::BadCommand);
        assert_eq!(map_smc_error(0x99), SmcError::Other(0x99));
    }
}
