# E1 — ¿Se comprimen los expertos como base compartida + diferencias? (primera medición barata)

**Modelo:** Sonnet 5.5. **Tiempo:** tope 1 h 30. **Máquina:** solo la PC, sin MELINA. **Carpeta:** worktree `D:\dev\dei-par` con `CARGO_TARGET_DIR=D:\dev\cargo-target-par`. Rama `t/e1-base-delta` desde `origin/main`. **Sin push ni PR.**
**Dependencias permitidas:** Python con `pip install --user gguf numpy` (y `scipy` para la asignación húngara). No bajes modelos: usá `D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf`.

## Por qué
Línea E1 de `claude/pendientes.md`, ahora parte del foco del proyecto: modelos grandes en PCs comunes. Si los expertos de una capa se pueden escribir como una base común más diferencias de rango bajo, el modelo ocupa menos memoria y disco, entran modelos más grandes y se lee menos del SSD. Antecedentes:
- MC-SMoE (MIT) alinea las neuronas de los expertos por permutación.
- D²-MoE (Apache-2.0) mide la energía singular del delta **sin alinear**.
- MoBE y Sub-MoE sugieren que, sin alinear, el rango efectivo es alto.

**Nadie publicó el delta antes y después de alinear para OLMoE ni para Qwen3.** El hueco es real.

## Qué hacer (`scripts/e1-base-delta.py`, reimplementación propia; anotá las ideas de MC-SMoE y D²-MoE en THIRD_PARTY.md)
1. Leé con `gguf` los tensores de expertos de OLMoE (`blk.N.ffn_{gate,up,down}_exps`) y descuantizalos a f32. Si `gguf` no descuantiza Q4_K, hacelo con su `quants.dequantize`. Si no hay forma, pará y reportá.
2. **Por capa** (todas, o 8 repartidas si tarda demasiado), con los 64 expertos y para gate/up/down:
   - **Sin alinear:** base = promedio de los expertos. Para cada experto, delta = experto − base. Energía acumulada de los valores singulares del delta en r = 8, 16, 32, 64, 128 (fracción de la norma de Frobenius al cuadrado), promediada sobre expertos.
   - **Alineado:** permutá las neuronas intermedias de cada experto (filas de gate/up y columnas de down **con la misma permutación**: así el experto queda funcionalmente idéntico, y verificalo con una entrada aleatoria) para que se parezcan al experto de referencia. Usá asignación húngara sobre la similitud coseno de las filas de gate concatenadas con up. Recalculá base y delta, y la misma curva.
   - **Nulo:** delta contra una base de ceros (el experto entero): la misma curva.
3. **Compresión equivalente:** para el r donde el delta alineado capture el 90 % de la energía, calculá cuántos bytes ocuparía "base + deltas de rango r" contra los 64 expertos originales, en f16 y en Q4 aproximado.
4. **Calidad (si queda tiempo, si no anotalo):** reconstruí una capa con base + delta de rango r y medí el error relativo de la salida del experto sobre 512 vectores de activación aleatorios con la escala de los reales. No hace falta KLD del modelo entero en esta tarea.
5. Tabla con código en `docs/reportes/E1-crudos/resumen.md` y JSON completo. Reporte `docs/reportes/E1.md` con las cinco líneas.

**PREDICCIÓN REGISTRADA (Opus):** sin alinear, r = 64 captura < 50 % de la energía del delta, apenas mejor que el nulo. Alineado, r = 64 captura 60–75 %. Si alineado no supera en 10 puntos al sin alinear, E1 se archiva o queda como apuesta de baja prioridad.

**TERMINADO:** script, tabla, JSON y reporte commiteados en la rama. Sin push ni PR.
