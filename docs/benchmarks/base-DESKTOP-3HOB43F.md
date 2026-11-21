# Benchmark base — DESKTOP-3HOB43F

- CPU: Intel Core i5-6500 @ 3,20 GHz, 4 núcleos físicos, 4 lógicos (sin hyper-threading), AVX2/FMA, sin AVX-512.
- RAM: 16 GB. Modelo: OLMoE-1B-7B-0924 Q4_K_M (sha256 `e8c15d00c56c…`), solo CPU.
- Fecha: 2026-11-21. Medición en release, 3 repeticiones + 1 calentamiento descartado.
- JSON de `dei bench --hilos 0`: `base-DESKTOP-3HOB43F.json`.

## Nuestros números (`dei bench`, llama-cpp-2 =0.1.161)

| hilos | pp512 (tok/s) | tg128 (tok/s) |
|---|---|---|
| 0 (decide llama.cpp) | 79,5 ± 6,3 | 24,3 ± 0,9 |
| 2 | 46,5 ± 0,1 | 20,7 ± 0,1 |
| 4 | 85,5 ± 1,2 | 24,2 ± 1,2 |

RAM física: 6035 MB tras cargar, 7125 MB de pico. Carga: 24,8 s (primera, archivo no cacheado) y 5,1 s (con el archivo en caché de disco).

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

Las dos corridas de llama-bench difieren entre sí un 11 % en pp512: el ruido de esta máquina es alto. Versiones: nuestro binario usa el llama.cpp que trae llama-cpp-sys-2 0.1.161 (commit no verificado); llama-bench es b12609 (commit `3da11de1f`).
