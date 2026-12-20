# fanctl — Diseño

**Fecha:** 2026-12-20
**Estado:** aprobado por el usuario
**Objetivo:** controlador de ventiladores de terminal para macOS (Apple Silicon), ligero y alternativo a Macs Fan Control.

## Resumen

`fanctl` es una TUI monolítica en Rust que corre con `sudo` y permite:

- Monitorear temperaturas y RPM de ventiladores en tiempo real.
- Control manual: fijar RPM por ventilador o devolver a auto.
- Motor de reglas por umbrales (ej. "si temp < 60 °C durante 5 min → auto").
- Curvas de ventilador por puntos (temp → RPM con interpolación).
- Configuración persistente en TOML, editable desde la propia TUI.

Las reglas y curvas **solo se evalúan mientras la TUI está abierta** (decisión del usuario: sin daemon).

## Contexto técnico: SMC en Apple Silicon

El control de ventiladores se hace vía el `AppleSMC` de IOKit (struct de 80 bytes, selector 2).

### Keys relevantes

| Key | Tipo | Significado |
|---|---|---|
| `FNum` | ui8 | número de ventiladores |
| `F%dAc` | flt | RPM actual (solo lectura) |
| `F%dTg` | flt | RPM objetivo |
| `F%dMn` / `F%dMx` | flt | mínimo/máximo recomendado por firmware |
| `F%dMd` o `F%dmd` | ui8 | modo: 0 = auto, 1 = manual, 3 = sistema |
| `Ftst` | ui8 | flag de desbloqueo (solo M3/M4) |
| `Tp*` / `Tf*` etc. | — | sensores de temperatura |

En Apple Silicon todos los valores RPM son `f32` little-endian.

### Ruta de escritura (objetivo: M1/M2)

1. Escribir `F%dMd = 1` (manual) — en M1/M2 funciona directo como root.
2. Escribir `F%dTg = <rpm>` (objetivo).
3. Volver a auto: `F%dMd = 0`.

**Estrategia de portabilidad:** el código probea ambas variantes de casing (`F%dMd` y `F%dmd`) en runtime y, si la escritura directa falla con `0x82` y existe `Ftst`, ejecuta la secuencia de desbloqueo (`Ftst=1` → esperar → reintentar modo → `Ftst=0` al volver a auto). Así el mismo binario sirve en M1–M5 sin cambios.

### Privilegios

- Leer sensores/RPM: no requiere root.
- Escribir modo/RPM: **requiere root** (la TUI entera corre con `sudo`; decisión del usuario).

## Arquitectura

```
fanctl/
├── src/
│   ├── main.rs           # Entry point; TUI por defecto
│   ├── smc/              # #[cfg(target_os = "macos")]
│   │   ├── mod.rs        # FFI IOKit: abrir AppleSMC, read_key_info, read_key, write_key
│   │   ├── keys.rs       # Detección de keys: FNum, F%d*, Ftst, sensors; probe de casing
│   │   └── sensors.rs    # Nombres curados de sensores (CPU, GPU, etc.)
│   ├── engine/
│   │   ├── mod.rs        # Loop de control: evalúa cada poll_interval y escribe al SMC
│   │   ├── rules.rs      # Evaluación de reglas por umbrales + duración
│   │   ├── curve.rs      # Interpolación lineal temp → RPM
│   │   └── safety.rs     # Failsafe de temp crítica, cleanup de salida, clamping
│   ├── config.rs         # Carga/guardado TOML (~/.config/fanctl/config.toml)
│   └── tui/
│       ├── app.rs        # Estado de la app, tabs, manejo de eventos (crossterm)
│       ├── views.rs      # Dashboard, editor de reglas, editor de curvas
│       └── widgets.rs    # Gauges, sparklines, barras RPM
```

### Modelo de ejecución

- Un solo proceso con `sudo`.
- **Hilo de UI:** ratatui + crossterm, redraw ~4 Hz.
- **Hilo de evaluación:** cada `poll_interval_ms` (default 2000 ms) lee sensores, evalúa el motor y aplica la decisión al SMC.
- Comunicación entre hilos por canales (`std::sync::mpsc`): el hilo de evaluación publica snapshots de estado; la UI los consume.

### Modos globales

El usuario selecciona el modo en la TUI:

| Modo | Comportamiento |
|---|---|
| `auto` | `F%dMd = 0` en todos los ventiladores; el motor no escribe |
| `manual` | RPM fijo por ventilador fijado desde la TUI (no se persiste); pausa las reglas |
| `rules` | Evalúa reglas en orden; primera coincidencia gana; si ninguna aplica → `fallback` |
| `curve` | Interpola RPM desde la curva usando el sensor configurado |

El modo `manual` desde la TUI pausa las reglas hasta reactivarlas explícitamente.

## Configuración (TOML)

Ruta: `~/.config/fanctl/config.toml`. Se crea con defaults si no existe. Editable desde la TUI (los cambios se guardan al salir o con `s`).

```toml
[global]
poll_interval_ms = 2000
sensor = "CPU"           # sensor que usan reglas y curva
min_rpm = 1200           # piso de RPM cuando el motor controla
critical_temp = 95       # por encima → auto inmediato (failsafe)
fallback = "auto"        # acción si ninguna regla aplica: "auto" | "curve"

[[rules]]
name = "silencioso"
enabled = true
condition = { sensor = "CPU", op = "below", value = 60, for_secs = 300 }
action = "auto"

[[rules]]
name = "refuerzo"
enabled = true
condition = { sensor = "CPU", op = "above", value = 85 }
action = { rpm = 5000 }

[curve]
enabled = false
points = [
  { temp = 40, rpm = 2000 },
  { temp = 70, rpm = 4000 },
  { temp = 90, rpm = 6000 },
]
```

### Semántica de reglas

- `op`: `below` | `above` (solo estos dos en v1).
- `for_secs`: la condición debe mantenerse continua durante N segundos antes de disparar. Si la condición se rompe, el temporizador se resetea.
- `action`: `"auto"` | `{ rpm = N }`.
- Evaluación: orden declarativo (arriba → abajo), primera regla cuyo `condition` se cumple **y** su duración se completó → se aplica su `action` y se deja de evaluar el resto.
- Una regla sin `for_secs` dispara inmediatamente al cumplirse.

### Semántica de curvas

- Puntos ordenados por `temp`; interpolación lineal entre puntos.
- Por debajo del primer punto → RPM del primer punto. Por encima del último → RPM del último.
- El resultado se clamp a `[min_rpm, F%dMx]`.

## Seguridad

1. **Failsafe de temp crítica:** el hilo de evaluación verifica `critical_temp` en cada tick *antes* que las reglas; si se supera → `auto` inmediato en todos los ventiladores, sin importar el modo.
2. **Cleanup en salida:** panic hook + catch de Ctrl-C/`q` escriben `auto` antes de terminar. (Si el proceso muere de golpe, el SMC conserva el último estado hasta reinicio — limitación documentada.)
3. **Clamping:** todo RPM objetivo se limita a `[min_rpm, F%dMx]` del hardware.
4. **Reintentos:** error de escritura SMC (ej. `0x82`) → hasta 3 reintentos con backoff de 100 ms → si persiste, `auto` + mensaje de error visible en el footer de la TUI.

## TUI

Tres tabs + overlays, tema oscuro, zonas de color verde/ámbar/rojo por temperatura:

1. **Dashboard:** gauges de temperatura con sparkline de histórico (~5 min), barras de RPM por ventilador (actual vs objetivo), modo actual, regla activa resaltada, footer con estado y errores.
2. **Reglas:** lista con toggle on/off por regla, editor inline (crear/editar/borrar/reordenar), guardado inmediato en TOML.
3. **Curvas:** editor de puntos + preview en vivo de dónde cae la temperatura actual sobre la curva.

Atajos: `1/2/3` cambiar tab, `?` ayuda, `q` salir (con cleanup), `s` forzar guardado.

## Manejo de errores

- Key inexistente (`0x84`): se omite ese ventilador/sensor con aviso en el footer; no aborta.
- Ventiladores sin lectora (MacBook Air): `fanctl` arranca, solo muestra temperaturas, y lo indica claramente.
- Errores de SMC write: ver sección Seguridad.
- Config corrupta: backup del archivo + defaults, con aviso.

## Testing

- **Lógica pura** (curvas, evaluación de reglas, duration tracking, parseo de config): unit tests que corren en Linux (este VPS) mediante `#[cfg]` gates.
- **FFI SMC:** `#[cfg(target_os = "macos")]`; compilación y pruebas de integración en el Mac del usuario (`cargo build` nativo arm64). El desarrollo en Linux valida que el proyecto compila y la lógica es correcta; el hardware se prueba en el Mac.
- Prueba de humo manual en Mac: lectura de sensores, fijar RPM, volver a auto, matar el proceso y verificar estado.

## Dependencias

`ratatui`, `crossterm`, `serde` + `toml`, `anyhow`, `libc` (FFI). Nada más. (Sin `clap` en v1: la TUI es el único entry point; se evaluaría si aparecen subcommands.)

## Fuera de alcance (v1)

- Daemon / launchd / reglas en background con TUI cerrada.
- Soporte Intel (el diseño deja la puerta abierta vía probe de keys).
- Web UI, perfiles múltiples, control de voltaje/energía.
- Curvas con histéresis o suavizado (interpolación lineal simple).

## Riesgos

- **M2 sin verificar publicado:** la ruta directa funciona en M1 (verificado) y M4/M5 (verificado por terceros); M2 es "desconocido" en la literatura. El probe de casing + fallback `Ftst` cubre ambos casos; se valida en hardware del usuario.
- **Escritura al SMC es una interfaz no documentada por Apple:** el riesgo se mitiga con el failsafe de temp crítica y el cleanup de salida; un reinicio siempre restaura el control del sistema.