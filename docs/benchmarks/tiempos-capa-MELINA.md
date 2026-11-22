# Tiempo por capa — MELINA

- Equipo: MELINA · hilos usados: 6 (pedidos: 6) · fecha: 2026-11-22T14:16:05Z
- Modelo: OLMoE-1B-7B-0924-Q4_K_M.gguf (sha256 `e8c15d00c56c`) · llama.cpp `d81235049384` · llama-cpp-2 0.1.161
- CPU: CPU : SSE3 = 1 | SSSE3 = 1 | AVX = 1 | AVX2 = 1 | F16C = 1 | FMA = 1 | BMI2 = 1 | LLAMAFILE = 1 | OPENMP = 1 | REPACK = 1 |
- Prompts: prosa-en (303+128), prosa-es (306+128), codigo-rust (318+128), matematica (359+128), dialogo (299+128), datos (367+128) (hasta 128 tokens generados cada uno). Trazas por token en `trazas/MELINA/` (no se commitean).

## Fase generada (promedio por token; 768 decodes)

| capa | atención (ms) | router (ms) | expertos (ms) |
|---|---|---|---|
| 0 | 0.92 | 0.05 | 1.81 |
| 1 | 0.87 | 0.04 | 1.78 |
| 2 | 0.82 | 0.04 | 1.58 |
| 3 | 0.83 | 0.04 | 1.55 |
| 4 | 0.86 | 0.04 | 1.76 |
| 5 | 0.81 | 0.04 | 1.56 |
| 6 | 0.81 | 0.04 | 1.55 |
| 7 | 0.81 | 0.04 | 1.76 |
| 8 | 0.86 | 0.04 | 1.56 |
| 9 | 0.81 | 0.04 | 1.55 |
| 10 | 0.80 | 0.04 | 1.74 |
| 11 | 0.86 | 0.04 | 1.54 |
| 12 | 0.81 | 0.04 | 1.55 |
| 13 | 0.87 | 0.04 | 1.76 |
| 14 | 0.86 | 0.04 | 1.75 |
| 15 | 0.85 | 0.04 | 1.75 |

Entrada 0.10 ms · salida 4.38 ms · fuera 0.05 ms · total 45.25 ms por decode.
**Expertos: 58.7 % del tiempo total.** Atención 29.7 %, router 1.5 %, resto (entrada, salida, fuera) 10.0 %.

## Fase prompt (promedio por decode; 6 decodes, 325 tokens en promedio)

| capa | atención (ms) | router (ms) | expertos (ms) |
|---|---|---|---|
| 0 | 38.38 | 0.94 | 185.58 |
| 1 | 36.97 | 0.82 | 196.19 |
| 2 | 35.75 | 0.81 | 179.10 |
| 3 | 32.08 | 0.76 | 185.16 |
| 4 | 35.93 | 0.83 | 180.53 |
| 5 | 35.88 | 0.82 | 181.37 |
| 6 | 32.00 | 0.75 | 169.00 |
| 7 | 31.89 | 0.75 | 156.78 |
| 8 | 28.70 | 0.68 | 136.61 |
| 9 | 26.35 | 0.65 | 138.60 |
| 10 | 25.98 | 0.64 | 128.20 |
| 11 | 25.48 | 0.64 | 129.52 |
| 12 | 27.21 | 0.81 | 140.63 |
| 13 | 27.53 | 0.66 | 124.55 |
| 14 | 28.82 | 0.68 | 142.44 |
| 15 | 28.82 | 0.64 | 127.20 |

Entrada 17.90 ms · salida 143.06 ms · fuera 9.72 ms · total 3181.78 ms por decode.
**Expertos: 78.6 % del tiempo total.** Atención 15.6 %, router 0.4 %, resto (entrada, salida, fuera) 5.4 %.

## Sobrecarga de la traza

tg con el prompt de referencia, 128 tokens, 3 repeticiones intercaladas por modo.

| modo | tg (tok/s) | caída |
|---|---|---|
| sin traza | 22.4 ± 1.2 | 0.0 % |
| solo tiempos | 23.7 ± 0.5 | -6.0 % |
| solo ruteo | 23.9 ± 0.1 | -6.7 % |
| tiempos y ruteo | 23.9 ± 0.1 | -6.9 % |

## Cómo leerlo

- Un segmento va de un tensor observado al siguiente: atención = `ffn_inp-N` desde el `l_out-(N-1)` anterior (la capa 0 desde `embd`); router = hasta `ffn_moe_topk-N`; expertos = hasta `l_out-N`; salida = hasta `result_output`. Entrada = del inicio del decode hasta `embd`; fuera = total menos la suma de segmentos.
- Observar un tensor obliga a ggml a cortar el grafo ahí y a sincronizar: los tiempos incluyen ese costo, que es el que mide la tabla de sobrecarga.
- Lo que tarda el propio callback (leer ids y pesos) no se cuenta en ningún segmento.
