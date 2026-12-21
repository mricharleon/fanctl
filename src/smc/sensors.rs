//! Nombres curados de sensores de temperatura SMC.

/// Mapea una key de temperatura SMC a un nombre amigable.
pub fn sensor_name(key: &str) -> Option<&'static str> {
    Some(match key {
        // Apple Silicon comunes
        "TC0P" => "CPU",
        "Tp09" => "CPU",
        "Tp0T" => "CPU",
        "TPT0" => "CPU",
        "TG0P" => "GPU",
        "Tg0T" => "GPU",
        "TB0T" => "battery",
        "TW0P" => "warning",
        // Intel comunes
        "TC0D" => "CPU",
        "TC0E" => "CPU",
        "TCGC" => "CPU",
        "Tb3T" => "battery",
        _ => return None,
    })
}

/// ¿La key parece un sensor de temperatura? (prefijos conocidos)
pub fn is_temp_key(key: &str) -> bool {
    let mut chars = key.chars();
    let first = chars.next().unwrap_or(' ');
    matches!(first, 'T' | 't')
}
