//! Keys SMC: constantes FourCC y helpers de descubrimiento.

use crate::smc::codec::fourcc;

/// Casing de la key de modo de ventilador (F0Md vs F0md varía por chip).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeCasing {
    Upper, // F%dMd
    Lower, // F%dmd
}

pub fn fan_actual_key(fan: usize) -> u32 {
    fourcc(&format!("F{fan}Ac"))
}
pub fn fan_target_key(fan: usize) -> u32 {
    fourcc(&format!("F{fan}Tg"))
}
pub fn fan_min_key(fan: usize) -> u32 {
    fourcc(&format!("F{fan}Mn"))
}
pub fn fan_max_key(fan: usize) -> u32 {
    fourcc(&format!("F{fan}Mx"))
}
pub fn fan_mode_key(fan: usize, casing: ModeCasing) -> u32 {
    match casing {
        ModeCasing::Upper => fourcc(&format!("F{fan}Md")),
        ModeCasing::Lower => fourcc(&format!("F{fan}md")),
    }
}

// `fourcc` no es `const fn`, así que estos valores son los FourCC
// precomputados: 'F''N''u''m' = 0x464E756D y 'F''t''s''t' = 0x46747374.
// El test `fourcc_constants_match` verifica que coinciden con `fourcc(..)`.
pub const FNUM_KEY: u32 = 0x464E_756D;
pub const FTST_KEY: u32 = 0x4674_7374;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourcc_constants_match() {
        assert_eq!(FNUM_KEY, fourcc("FNum"));
        assert_eq!(FTST_KEY, fourcc("Ftst"));
    }
}
