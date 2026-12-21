# fanctl

Controlador de ventiladores de terminal para macOS Apple Silicon (M1/M2).
Alternativa ligera a Macs Fan Control, con reglas por umbrales y curvas temp→RPM.

## Uso

```bash
# Construir (en el Mac)
cargo build --release

# Ejecutar (requiere sudo para escribir al SMC)
sudo ./target/release/fanctl
```

La config se guarda en `~/.config/fanctl/config.toml`.

## Controles (TUI)

- `1` / `2` / `3`: tabs Dashboard / Reglas / Curvas
- **Dashboard:** `a` auto · `m` manual · `r` reglas · `c` curva · `+`/`-` RPM manual
- **Reglas:** `j`/`k` navegar · `espacio` toggle · `d` borrar · `a` nueva
- **Curvas:** `j`/`k` navegar · `+`/`-` temp · `r`/`t` rpm · `a` nueva · `d` borrar
- `s`: guardar config
- `q` / `Ctrl-c`: salir (devuelve los ventiladores a auto)

## Seguridad

- Failsafe: si la temp supera `critical_temp` (default 95 °C), los ventiladores vuelven a auto.
- Al salir, los ventiladores vuelven a auto.
- Un reinicio siempre restaura el control del sistema.
- Escribir al SMC es una interfaz no documentada por Apple: úsalo bajo tu riesgo.

## Desarrollo en Linux

En no-macOS, `fanctl` corre con `MockHardware` (ventiladores simulados) para
desarrollar la TUI sin hardware real. La lógica (reglas, curvas, config, codec
SMC) se testea con `cargo test`.
