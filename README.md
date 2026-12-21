# fanctl

Controlador de ventiladores de terminal para macOS Apple Silicon (M1/M2).
Alternativa ligera a Macs Fan Control, con reglas por umbrales y curvas temp→RPM.

## Requisitos

- **macOS Apple Silicon (M1/M2)** para control real de ventiladores (SMC). En
  Linux corre con hardware simulado (solo desarrollo).
- **Rust** (toolchain con `cargo`, edition 2021; probado con 1.100):

  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```

  Nota: si `cargo` no se reconoce tras instalar, abre una terminal nueva o
  ejecuta `source $HOME/.cargo/env` — rustup añade `~/.cargo/bin` al PATH, pero
  la sesión actual no lo recarga sola.

- **Xcode Command Line Tools** en el Mac (los usa el toolchain de Rust):

  ```bash
  xcode-select --install
  ```

- **sudo** para escribir al SMC (leer sensores no lo requiere, pero la TUI
  pide root para controlar los ventiladores).

## Uso

```bash
# Construir (en el Mac)
cargo build --release

# Ejecutar (requiere sudo para escribir al SMC)
sudo ./target/release/fanctl
```

La config se guarda en `~/.config/fanctl/config.toml` (`poll_interval_ms`,
`sensor`, `min_rpm`, `critical_temp`, `fallback`, `deadband_rpm`). El
controller solo escribe un nuevo target al SMC si cambia ≥ `deadband_rpm`
(default 150) respecto al último escrito, si cambió el modo, o en modo
manual — evita que el ruido de la temperatura haga fluctuar las RPM.

## Controles (TUI)

- `1` / `2` / `3`: tabs Dashboard / Reglas / Curvas
- **Dashboard:** `a` auto · `m` manual · `r` reglas · `c` curva · `+`/`-` RPM manual
- **Reglas:** `j`/`k` navegar · `espacio` toggle · `d` borrar · `a` nueva
- **Curvas:** `j`/`k` navegar · `+`/`-` temp · `r`/`t` rpm · `a` nueva · `d` borrar · `e` curva ON/OFF · gráfica temp→RPM a la derecha (curva, puntos ◆, temp actual ┊, bandas min_rpm/máx fan) · escalas en ejes X/Y
- `s`: guardar config
- `q` / `Ctrl-c`: salir (devuelve los ventiladores a auto)

> El modo curva del Dashboard solo aplica RPM si la curva está **ON** (tecla
> `e` en la tab Curvas). Con la curva OFF, el modo curva devuelve los
> ventiladores a auto. Por debajo del primer punto de la curva también se
> devuelve a auto (así los ventiladores pueden parar en frío); el preview del
> tab Curvas muestra `auto` en ese caso.

## Dashboard (tab 1)

- **Gauge** (arriba-izq): temperatura actual del sensor configurado, escala
  0-100 °C; verde < 60, ámbar < 80, rojo ≥ 80.
- **Historial** (abajo-izq): sparkline de las lecturas más recientes de temp
  (buffer de 150 ≈ 5 min con poll de 2 s; se dibuja la ventana del ancho del
  área, lo más reciente al borde derecho), misma escala 0-100 °C.
- **Barras de ventilador** (der): `act` = RPM actual, `obj` = RPM objetivo,
  `máx` = RPM máximo del fan; la barra se llena según act/máx.

## Seguridad

- Failsafe: si la temp supera `critical_temp` (default 95 °C), los ventiladores vuelven a auto.
- Al salir, los ventiladores vuelven a auto.
- Un reinicio siempre restaura el control del sistema.
- Escribir al SMC es una interfaz no documentada por Apple: úsalo bajo tu riesgo.

## Desarrollo en Linux

En no-macOS, `fanctl` corre con `MockHardware` (ventiladores simulados) para
desarrollar la TUI sin hardware real. La lógica (reglas, curvas, config, codec
SMC) se testea con `cargo test`.
