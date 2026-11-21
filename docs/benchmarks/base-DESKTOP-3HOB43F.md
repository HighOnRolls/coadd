# Benchmark base — DESKTOP-3HOB43F

- CPU: Intel Core i5-6500 @ 3,20 GHz, 4 núcleos físicos, 4 lógicos (sin hyper-threading), AVX2/FMA, sin AVX-512.
- RAM: 16 GB. Modelo: OLMoE-1B-7B-0924 Q4_K_M (sha256 `e8c15d00c56c…`), solo CPU.
- Fecha: 2026-11-21. Medición en release, 3 repeticiones + 1 calentamiento descartado.
- JSON de `dei bench --hilos 0`: `base-DESKTOP-3HOB43F.json`.

## Nuestros números (`dei bench`, llama-cpp-2 =0.1.161)

| hilos | pp512 (tok/s) | tg128 (tok/s) |
|---|---|---|
| 0 (llama.cpp usó su 4 fijo, ver T0.5) | 79,5 ± 6,3 | 24,3 ± 0,9 |
| 2 | 46,5 ± 0,1 | 20,7 ± 0,1 |
| 4 | 85,5 ± 1,2 | 24,2 ± 1,2 |

RAM física: 6035 MB tras cargar, 7125 MB de pico. Carga: 24,8 s (primera, archivo no cacheado) y 5,1 s (con el archivo en caché de disco).

Nota de T0.5: el JSON se midió con `--hilos 0`, que en ese momento llegaba a llama.cpp como 0 y este usa un 4 fijo (`GGML_DEFAULT_N_THREADS`, comprobado en su fuente). Desde T0.5 `--hilos 0` significa núcleos físicos y el JSON guarda `hilos` (usados) y `hilos_pedidos`; acá se completaron a mano con 4 y 0, que es lo que corresponde a esta corrida (el equipo tiene 4 núcleos físicos).

### RAM: de dónde salen los 6035 MB

Tamaños que informa llama.cpp (`dei bench --verbose --repeticiones 1`, 2026-11-21; MiB, igual que los MB de arriba):

| buffer | MiB |
|---|---|
| modelo mapeado del archivo (`CPU_Mapped`) | 4016,6 |
| modelo reempaquetado (`CPU_REPACK`, q4_K_8x8) | 3006,0 |
| caché KV (768 celdas, 16 capas, f16) | 96,0 |
| cómputo | 119,0 |

El archivo pesa 3,92 GiB (4,2 GB). El reempaquetado copia a memoria propia las matrices de atención y de expertos con un layout más rápido para la CPU (3006 MiB), y el mapeado queda además de eso: por eso la suma nominal (7238 MiB) supera al archivo.
- Hecho verificado: los cuatro tamaños de arriba, y que 4016,6 + 3006,0 + 96,0 + 119,0 = 7237,6 MiB es casi el pico medido (7125 MB, 1,6 % menos).
- Hipótesis (no medida): tras cargar quedan 6035 MB porque las páginas del archivo mapeado entran en la RAM a medida que se tocan; las del repack ya se leyeron al reempaquetar (de ahí ~3 GiB mapeados residentes más los 3006 MiB del repack) y el resto se completa durante las corridas hasta llegar al pico. No se comprobó contando páginas residentes.

## llama-bench oficial (release b12609, `llama-bench -m <modelo> -p 512 -n 128 -r 3`, CPU x64, backend `ggml-cpu-haswell`)

| hilos | pp512 (tok/s) | tg128 (tok/s) |
|---|---|---|
| por defecto (4) | 96,80 ± 2,55 | 21,96 ± 1,48 |
| 4 (`-t 4`, segunda corrida) | 107,38 ± 0,63 | 20,73 ± 0,37 |

## Comparación (nuestro `--hilos 4` contra llama-bench)

| | nuestro | llama-bench | diferencia |
|---|---|---|---|
| pp512 | 85,5 | 96,8 – 107,4 | −12 % a −20 % |
| tg128 | 24,2 | 20,7 – 22,0 | +10 % a +17 % |

Las dos corridas de llama-bench difieren entre sí un 11 % en pp512: el ruido de esta máquina es alto. Versiones: nuestro binario usa el llama.cpp que trae llama-cpp-sys-2 0.1.161 (commit `d81235049384`, deducido del submódulo de llama-cpp-rs, ver ADR 0012); llama-bench es b12609 (commit `3da11de1f`).
