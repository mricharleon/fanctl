# Design: escalas numéricas en los ejes de la gráfica temp→RPM

**Fecha:** 2026-12-21 · **Estado:** aprobado (diseño revisado con el usuario)

## Contexto

La gráfica de la tab Curvas (spec `2026-12-21-curve-chart-design.md`) muestra
curva, puntos, vertical de temp y bandas clamped, pero sin valores de
referencia: no se puede leer el RPM ni la temperatura de cada posición.
El usuario pidió ver las escalas de ambos ejes para visualizar mejor cada
punto dibujado. Enfoque elegido entre opciones: **márgenes + líneas de eje
│/─/└** (etiquetas fuera del plot, sin colisiones).

## Objetivo

Ejes con escala en la gráfica: ticks Y (`0`, `y_max/2`, `y_max`) y X
(`0°`, `50°`, `100°`), anclados por líneas de eje. El plot se encoge a los
márgenes; el resto del chart (curva, `◆`, `·`, `┊`) no cambia.

## Diseño

### Valores y formato

- **Y (RPM):** 3 ticks enteros — `0`, `y_max/2`, `y_max`. `y_max` es múltiplo
  de 100 y ≥ 1000 (garantía de `curve_chart_y_max`), así que la mitad siempre
  es entera (4800 → `0 / 2400 / 4800`). Right-aligned en la franja izquierda.
- **X (°C):** `0° / 50° / 100°` — `0°` al inicio del plot, `50°` centrado,
  `100°` al final. Si el plot queda < 12 columnas → solo `0°` y `100°`.

### Layout y componentes

- Estructura de márgenes: franja de labels Y (ancho `len(máx)+1`) → columna
  `│` → plot; fila `─` bajo el plot; fila de labels X abajo; esquina `└`.
- `src/tui/widgets.rs`:
  - Helper puro `chart_layout(width: usize, height: usize, y_max: f64) ->
    ChartLayout` con las dimensiones de plot y márgenes (testeable sin buffer).
  - `render_curve_chart` consume `ChartLayout`: dibuja ejes/labels primero y
    el contenido (bandas → vertical → curva → puntos) solo dentro del plot,
    reutilizando las closures `row()`/`col()` con las nuevas dims/offset.
- `views.rs` y el título `Curva (0-{y_max} RPM)` no cambian. README: anexar
  `· escalas en ejes X/Y` a la línea de la gráfica.

### Degradación

- Guard actual (`area.width < 8 || area.height < 2` → vacío) se mantiene.
- Si tras los márgenes el plot queda `< 2×1` → fallback: chart sin labels en
  el área completa. Nunca panic.

## Testing (TDD)

- `chart_layout`: márgenes correctos para varios `(w, h, y_max)`; casos de
  fallback dimensionado.
- Renderer en 20×5 con y_max 4000: buffer contiene `4000`, `2400`, `│`, `─`,
  `└`, `0°`, `50°`, `100°`; los glifos actuales (`◆ · ┊ •`) siguen presentes.
- Plot estrecho: solo `0°` y `100°`.
- Tests existentes de views/tab 3 siguen verdes (título y lista intactos).

## No-objetivos

- Más de 3 ticks por eje (YAGNI; la lista y el preview dan valores exactos).
- Escalas interactivas/editables.
- Cambiar la semántica de `y_max` (sigue múltiplo de 100, mínimo 1000).
