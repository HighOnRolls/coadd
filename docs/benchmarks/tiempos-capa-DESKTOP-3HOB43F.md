# Tiempo por capa — DESKTOP-3HOB43F

- Equipo: DESKTOP-3HOB43F · hilos usados: 4 (pedidos: 0) · fecha: 2026-11-21T20:08:08Z
- Modelo: OLMoE-1B-7B-0924-Q4_K_M.gguf (sha256 `e8c15d00c56c`) · llama.cpp `d81235049384` · llama-cpp-2 0.1.161
- CPU: CPU : SSE3 = 1 | SSSE3 = 1 | AVX = 1 | AVX2 = 1 | F16C = 1 | FMA = 1 | BMI2 = 1 | LLAMAFILE = 1 | OPENMP = 1 | REPACK = 1 |
- Prompts: prosa-en (303+128), prosa-es (306+128), codigo-rust (318+128), matematica (359+128), dialogo (299+128), datos (367+128) (hasta 128 tokens generados cada uno). Trazas por token en `trazas/DESKTOP-3HOB43F/` (no se commitean).

## Fase generada (promedio por token; 768 decodes)

| capa | atención (ms) | router (ms) | expertos (ms) |
|---|---|---|---|
| 0 | 1.07 | 0.06 | 1.95 |
| 1 | 1.03 | 0.06 | 1.98 |
| 2 | 0.94 | 0.06 | 1.78 |
| 3 | 0.97 | 0.08 | 1.77 |
| 4 | 0.98 | 0.07 | 1.94 |
| 5 | 0.91 | 0.06 | 1.73 |
| 6 | 0.90 | 0.05 | 1.72 |
| 7 | 0.91 | 0.06 | 1.95 |
| 8 | 0.97 | 0.07 | 1.76 |
| 9 | 0.94 | 0.07 | 1.73 |
| 10 | 0.92 | 0.06 | 1.92 |
| 11 | 0.95 | 0.05 | 1.74 |
| 12 | 0.92 | 0.06 | 1.76 |
| 13 | 0.95 | 0.06 | 1.96 |
| 14 | 1.00 | 0.05 | 1.94 |
| 15 | 0.95 | 0.06 | 1.91 |

Entrada 0.09 ms · salida 4.44 ms · fuera 0.04 ms · total 50.41 ms por decode.
**Expertos: 58.6 % del tiempo total.** Atención 30.4 %, router 2.0 %, resto (entrada, salida, fuera) 9.1 %.

## Fase prompt (promedio por decode; 6 decodes, 325 tokens en promedio)

| capa | atención (ms) | router (ms) | expertos (ms) |
|---|---|---|---|
| 0 | 52.64 | 1.17 | 222.16 |
| 1 | 49.78 | 1.28 | 212.96 |
| 2 | 44.79 | 1.02 | 230.42 |
| 3 | 45.58 | 0.98 | 215.99 |
| 4 | 47.99 | 1.13 | 202.74 |
| 5 | 44.43 | 1.01 | 216.04 |
| 6 | 43.58 | 0.98 | 218.96 |
| 7 | 43.17 | 0.94 | 205.34 |
| 8 | 48.98 | 1.17 | 237.66 |
| 9 | 50.16 | 1.61 | 245.58 |
| 10 | 57.49 | 1.45 | 246.22 |
| 11 | 59.19 | 4.03 | 264.45 |
| 12 | 53.95 | 2.27 | 256.25 |
| 13 | 60.33 | 1.82 | 242.10 |
| 14 | 56.62 | 1.68 | 235.45 |
| 15 | 55.60 | 2.02 | 234.60 |

Entrada 15.50 ms · salida 279.84 ms · fuera 8.13 ms · total 4829.20 ms por decode.
**Expertos: 76.3 % del tiempo total.** Atención 16.9 %, router 0.5 %, resto (entrada, salida, fuera) 6.3 %.

## Sobrecarga de la traza

tg con el prompt de referencia, 128 tokens, 3 repeticiones intercaladas por modo.

| modo | tg (tok/s) | caída |
|---|---|---|
| sin traza | 23.3 ± 1.0 | 0.0 % |
| solo tiempos | 23.9 ± 0.4 | -2.2 % |
| solo ruteo | 22.8 ± 2.2 | 2.5 % |
| tiempos y ruteo | 23.8 ± 0.3 | -1.8 % |

## Cómo leerlo

- Un segmento va de un tensor observado al siguiente: atención = `ffn_inp-N` desde el `l_out-(N-1)` anterior (la capa 0 desde `embd`); router = hasta `ffn_moe_topk-N`; expertos = hasta `l_out-N`; salida = hasta `result_output`. Entrada = del inicio del decode hasta `embd`; fuera = total menos la suma de segmentos.
- Observar un tensor obliga a ggml a cortar el grafo ahí y a sincronizar: los tiempos incluyen ese costo, que es el que mide la tabla de sobrecarga.
- Lo que tarda el propio callback (leer ids y pesos) no se cuenta en ningún segmento.
