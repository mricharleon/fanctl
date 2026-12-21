# Design: gráfica de curva temp→RPM en la tab Curvas

**Fecha:** 2026-12-21 · **Estado:** aprobado (secciones revisadas con el usuario)

## Contexto

La tab Curvas (tab 3) solo lista los puntos numéricamente y una línea de preview.
El usuario pidió una gráfica para ver la curva según los puntos creados. Los
incidentes recientes mostraron por qué la visualización importa: un punto
`55°→0 RPM` se comandaba a `min_rpm` (1200) por el clamp del engine, algo
invisible en la lista.

## Objetivo

Gráfica temp→RPM en la tab 3 que muestre: curva lineal por segmentos, puntos
creados, temperatura actual (vertical), y bandas clamped del engine
(`min_rpm` piso, máx del fan techo). Solo vista: no modifica engine ni config.

## Diseño

### Ejes y semántica

- **X:** fija 0-100 °C (misma escala que gauge/historial del Dashboard).
- **Y:** 0..`y_max` = máx(fan_max si hay fans, máx de los puntos, `min_rpm`),
  redondeado hacia arriba a cientos; mínimo 1000.
- **Curva:** lineal entre puntos ordenados por temp; sobre el último punto →
  plana (semántica del engine); bajo el primer punto → sin línea (engine = Auto).
- **Bandas:** líneas punteadas horizontales en `min_rpm` y en `fan_max` (esta
  última solo si hay fans detectados).
- **Temp actual:** columna vertical punteada (`┊`) en su columna X.
- **Puntos:** marcador `◆` en cada (temp, rpm).

### Componentes

- `src/tui/widgets.rs`:
  - `column_values(points, width, t0, t1) -> Vec<Option<f64>>`: muestreo por
    columna reusando `engine::curve::interpolate`; `None` bajo el primer punto.
  - Bresenham entre columnas consecutivas con valor (curva continua).
  - `render_curve_chart(f, area, spec)`: dibuja bandas, curva, puntos, vertical.
- `src/tui/views.rs render_curve`: split horizontal 50/50; izquierda = lista
  actual (preview + `[ON/OFF]`), derecha = `Block` título
  `Curva (0-{y_max} RPM)` con el chart.

### Casos borde

- Sin puntos → bandas + vertical, sin curva.
- Sin fans → sin banda de techo.
- Ancho < 8 columnas → chart vacío, sin panic.

## Testing (TDD)

- Helpers puros: `column_values` (None bajo primer punto, plano sobre último),
  Bresenham (endpoints exactos).
- Views: buffer contiene `◆`, punteado y `┊`; lista presente.
- Layout 50/50 no rompe el render en 80×24.

## No-objetivos

- Ejes con ticks numéricos (la lista muestra valores exactos; YAGNI).
- Editar puntos desde la gráfica (la edición sigue por teclado en la lista).
- Mostrar el RPM comandado clamped como línea separada (las bandas ya explican
  el clamp; el preview da el valor exacto).