# E3a — Semana rápida "nodo que pagina": microbenchmark del NVMe + traza de ruteo de gpt-oss en MELINA

- **Modelo:** Sonnet 5.5. **Tope:** 1 h 45. **MELINA por Wi-Fi** (exclusiva: nada más la usa mientras corre) + PC para orquestar. Copia `D:\dev\dei-f3`, `CARGO_TARGET_DIR=D:\dev\cargo-target-f3`, rama desde `origin/main`. Binario de MELINA: `C:\Users\dei\dei-nodo\fase2\dei.exe` (main). Si hace falta un binario de la rama en MELINA, copialo como `dei-E3a.exe` y borralo al terminar. **No cortes ni borres bloques en MELINA.** Escribí solo en `C:\Users\dei\e3a\` o `C:\DEI\`.
- **Contexto:** `claude/kimi-k3-in-c-analisis.md` (en el proyecto; resumen): MELINA (15,4 GB, NVMe) lee del disco por mmap su bloque gpt-oss en cada token. Idea A: cambiar los fallos de página de mmap (sincrónicos, chicos, profundidad de cola 1) por lecturas en lote de las franjas gate/up/down de los expertos elegidos, apenas se conoce el top-k. T1.35 archivó "prefetch por ReadFile" (no cambió la velocidad: sin RAM libre, la lectura iba a la caché del sistema). T2.18: el nodo no tiene memoria privada grande y llama.cpp ya hace `PrefetchVirtualMemory` del archivo entero al cargar.

## 1. Microbenchmark del NVMe (corte temprano)
- Sobre `C:\Users\dei\dei-nodo\gpt-oss-120b-MXFP4.gguf` (59 GB), sin caché del sistema (`FILE_FLAG_NO_BUFFERING`, alineado), 30 s por caso, 3 vueltas alternadas:
  (a) lecturas de 64 KiB de a una (QD1) en offsets al azar;
  (b) lecturas de ~4,4 MB (el tamaño real de una franja de experto de gpt-oss: calculalo de la cabecera del GGUF) de a una;
  (c) 12 lecturas de ~4,4 MB **en paralelo** (o con E/S solapada) en offsets al azar.
- Una herramienta chica en Rust (ejemplo en `crates/dei-ggml/examples/` o binario de prueba) o PowerShell/C# si es más simple; crudos en CSV.
- **Predicción de Opus (anotala antes de medir):** (a) 150–400 MB/s, (b) 1,0–1,8 GB/s, (c) 2,0–3,2 GB/s; (c)/(a) ≥ 5×. **Corte:** si (c) no lee ≥ 2× más rápido que (a), la idea A se archiva y la traza (paso 2) igual se hace (sirve para la caché de expertos).

## 2. Traza de ruteo con texto real
- `dei trazar` (ya existe, T0.5/T0.6) con gpt-oss-120b completo en MELINA, prompts de `docs/benchmarks/prompts-ruteo.json`, 128 tokens por prompt, al menos 3 prompts. Si correr el modelo entero es inviable en tiempo (> 40 min), trazar solo las capas 21–35 con el bloque `C:\Users\dei\dei-nodo\gptoss-21-35.gguf` (si `trazar` acepta bloques; si no, decirlo y usar el modelo entero con menos tokens).
- Salida: por token y capa, los expertos elegidos. Resumen (con código): expertos distintos por capa, cuántos cubren el 50/80/95 % de las elecciones, repetición entre tokens consecutivos (¿cuántos expertos del token anterior se repiten?), y bytes por token que habría que leer si nada estuviera en RAM.
- Simulación offline (con código, sobre la traza): con ~10 GB de RAM para el bloque, aciertos de (i) caché tipo LRU, (ii) fijar tronco + expertos más frecuentes, (iii) "expertos del token anterior". Tabla de aciertos → bytes a leer del disco por token.

## Terminado
Reporte `docs/reportes/E3a.md` (cinco líneas) con las dos tablas, la predicción contra lo medido y la decisión del corte (sigue A o se archiva). Crudos en `docs/reportes/E3a-crudos/` (la traza puede ir comprimida si pesa > 20 MB). `cargo fmt/clippy/test` en verde si hubo código. Rama `t/e3a-traza-nvme`. Al terminar: 0 procesos `dei` tuyos en PC y MELINA, y el C: de MELINA con el espacio libre de al empezar (± 1 GB).
