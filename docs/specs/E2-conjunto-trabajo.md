# E2 — Conjunto de trabajo por conversación y etiquetas de expertos (sin medir nada nuevo)

**Fase:** investigación (línea E de `claude/pendientes.md`) · **Modelo:** Haiku 5.5 · **Duración estimada:** 30–45 min (tope 1 h 30) · **Depende de:** trazas de T0.5 en `D:\dev\dei\trazas\DESKTOP-3HOB43F\` (fuera del git: leelas desde esa ruta absoluta) y el lector de trazas de T0.6 (`crates/dei-cli/src/analisis/`).
**Carpeta:** worktree `D:\dev\dei-par` con `CARGO_TARGET_DIR=D:\dev\cargo-target-par`. Rama `t/e2-conjunto-trabajo` desde `origin/main`. **Sin push ni PR** (Opus revisa y sube).
**Se puede cortar sin riesgo:** no toca código del motor ni mide en MELINA.

## Objetivo
Responder con datos que ya existen dos preguntas de las líneas E2 y E4:
1. ¿Cuántos expertos distintos usa una conversación del total? Si es una fracción chica, una cadena podría pasar por menos nodos (menos saltos).
2. ¿Qué "atiende" cada experto? Una etiqueta gratis, sacada del texto de los tokens que lo eligen.

## Qué hacer
1. **Subcomando `dei analizar-conjunto`.** Reutilizá el lector y la validación de trazas de `crates/dei-cli/src/analisis/` (sin crate nuevo). Opciones: `--trazas <carpeta>` y `--docs <carpeta>`.
2. **Métricas,** por prompt, por capa y en total, separadas por fase (`prompt` / `generado`):
   - **Conjunto de trabajo:** expertos distintos usados en el prompt / E (E sale de los datos). Curva acumulada de expertos distintos tras 16, 32, 64, 128 y todos los tokens.
   - **Cobertura del 90 %:** mínimo número de expertos que cubren el 90 % de las selecciones del prompt, por capa.
   - **Contra base:** el mismo conjunto de trabajo con los tokens barajados entre prompts (semilla fija, `StdRng::seed_from_u64`, 20 repeticiones, media). Si observado ≈ barajado, no hay conjunto propio por conversación.
   - **Nodos teóricos:** si cada nodo guardara N expertos por capa (N ∈ {16, 32}), ¿cuántos "bloques de expertos" tocaría la conversación? (cuenta simple, documentada en el código).
3. **Etiquetas de expertos.** Si las trazas traen el texto o el id de cada token (revisá el formato de T0.5; si solo hay id, decodificá con el tokenizador del GGUF vía la FFI existente; si eso no está disponible sin código nuevo de FFI, saltá este punto y anotalo en "Desvíos"):
   - Por capa y experto: los 15 tokens más frecuentes entre los que lo eligen, con conteo, excluyendo los que aparecen en el top de todos los expertos (las stopwords del propio modelo).
   - Marca simple por experto: fracción de tokens que son puntuación, dígitos, espacios/sufijos y palabras completas.
4. **Salidas:**
   - `docs/benchmarks/conjunto-<equipo>.json`: todas las métricas, el equipo, el sha256 del modelo y la semilla.
   - `docs/benchmarks/conjunto-<equipo>.md`: tablas resumidas. Solo hechos medidos; la interpretación la hace Opus.
5. **Tests** con trazas sintéticas:
   - un prompt que usa siempre los mismos 8 expertos → conjunto 8/E y cobertura 8;
   - prompts con conjuntos disjuntos → barajado mayor que observado;
   - etiquetas: un experto que solo ve dígitos → fracción de dígitos 1.
6. **Cierre:** `docs/ARQUITECTURA.md` con el comando nuevo y el reporte `docs/reportes/E2.md` con las cinco líneas de siempre.

**PREDICCIÓN REGISTRADA (Opus, antes de correr):** en la fase `prompt`, una conversación de ~128 tokens usa entre el 50 y el 80 % de los expertos de cada capa (el conjunto propio existe pero no es chico), y la cobertura del 90 % baja a 25–40 %. Si el observado supera el 85 %, la idea de cadenas más cortas por conversación (E2) se archiva.

**TERMINADO:** comando funcionando sobre las trazas reales, tests verdes, JSON y MD generados, reporte escrito. Sin push ni PR.
**COMANDO DE PRUEBA:** `cargo fmt --all -- --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; cargo run -p dei-cli -- analizar-conjunto --trazas D:\dev\dei\trazas\DESKTOP-3HOB43F`

## Agregado de Opus (14:30): localidad temporal para el prefetch de expertos
Esta métrica es la que más importa. Decide si vale "precargar los expertos del próximo token mientras el nodo está quieto", la apuesta principal después del análisis de mesh-llm.
- **Reúso inmediato:** por capa, en la fase generado (y aparte en prompt), qué fracción de los expertos elegidos en el token t ya habían sido elegidos en el token t−1. Repetilo con una ventana de los últimos k tokens (k = 1, 2, 4, 8, 16) y con el conjunto acumulado de la conversación hasta t−1.
- **Predicción simple:** si en el token t se precargan los M expertos más usados en la ventana reciente (M = top-k del modelo, 2×, 4× y 8× top-k), qué fracción de los expertos realmente elegidos estaba precargada (tasa de acierto). Dalo por capa y en total.
- **Nulo:** la misma tasa de acierto precargando M expertos al azar (semilla fija, 20 repeticiones), y precargando los M más populares globales (sin mirar la conversación).
- Guardalo en el mismo JSON y MD, en una sección "localidad". **Predicción registrada (Opus):** con M = 4× top-k, ventana de 16, acierto ≥ 60 % en generado, contra ≤ 35 % del azar.