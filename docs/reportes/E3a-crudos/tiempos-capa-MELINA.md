# Tiempo por capa — MELINA

- Equipo: MELINA · hilos usados: 6 (pedidos: 0) · fecha: 2026-12-05T09:18:12Z
- Modelo: gpt-oss-120b-MXFP4.gguf (sha256 `omitido (--s`) · llama.cpp `d81235049384` · llama-cpp-2 0.1.161
- CPU: CPU : SSE3 = 1 | SSSE3 = 1 | AVX = 1 | AVX2 = 1 | F16C = 1 | FMA = 1 | BMI2 = 1 | LLAMAFILE = 1 | OPENMP = 1 | REPACK = 1 |
- Prompts: prosa-es (243+128), dialogo (285+128), datos (355+128) (hasta 128 tokens generados cada uno). Trazas por token en `trazas/MELINA/` (no se commitean).

## Fase generada (promedio por token; 384 decodes)

| capa | atención (ms) | router (ms) | expertos (ms) |
|---|---|---|---|
| 0 | 2.08 | 0.14 | 48.16 |
| 1 | 2.85 | 0.14 | 47.28 |
| 2 | 2.76 | 0.14 | 30.52 |
| 3 | 2.70 | 0.14 | 23.40 |
| 4 | 2.67 | 0.14 | 30.56 |
| 5 | 2.67 | 0.14 | 27.31 |
| 6 | 2.63 | 0.14 | 42.46 |
| 7 | 2.78 | 0.14 | 36.29 |
| 8 | 2.68 | 0.14 | 27.46 |
| 9 | 2.73 | 0.14 | 24.05 |
| 10 | 2.56 | 0.13 | 21.27 |
| 11 | 2.50 | 0.13 | 20.40 |
| 12 | 2.36 | 0.13 | 18.73 |
| 13 | 2.48 | 0.13 | 16.71 |
| 14 | 2.40 | 0.13 | 30.35 |
| 15 | 2.58 | 0.14 | 26.43 |
| 16 | 2.58 | 0.14 | 25.83 |
| 17 | 2.57 | 0.13 | 24.45 |
| 18 | 2.53 | 0.14 | 24.78 |
| 19 | 2.63 | 0.14 | 24.60 |
| 20 | 2.55 | 0.13 | 22.50 |
| 21 | 2.58 | 0.13 | 28.36 |
| 22 | 2.49 | 0.13 | 26.18 |
| 23 | 2.48 | 0.13 | 19.53 |
| 24 | 2.36 | 0.13 | 19.07 |
| 25 | 2.39 | 0.12 | 16.93 |
| 26 | 2.40 | 0.13 | 19.89 |
| 27 | 2.30 | 0.14 | 16.70 |
| 28 | 2.30 | 0.13 | 18.51 |
| 29 | 2.36 | 0.12 | 21.85 |
| 30 | 2.23 | 0.12 | 24.53 |
| 31 | 2.30 | 0.12 | 22.13 |
| 32 | 2.31 | 0.12 | 20.21 |
| 33 | 2.25 | 0.12 | 18.71 |
| 34 | 2.12 | 0.11 | 20.36 |
| 35 | 2.19 | 0.11 | 18.37 |

Entrada 0.73 ms · salida 28.64 ms · fuera 0.40 ms · total 1028.76 ms por decode.
**Expertos: 88.0 % del tiempo total.** Atención 8.7 %, router 0.5 %, resto (entrada, salida, fuera) 2.9 %.

## Fase prompt (promedio por decode; 3 decodes, 294 tokens en promedio)

| capa | atención (ms) | router (ms) | expertos (ms) |
|---|---|---|---|
| 0 | 114.65 | 1.50 | 3475.29 |
| 1 | 70.33 | 1.59 | 1889.03 |
| 2 | 68.76 | 1.47 | 1694.90 |
| 3 | 60.23 | 2.02 | 2033.80 |
| 4 | 65.41 | 1.96 | 1593.43 |
| 5 | 65.76 | 2.47 | 1739.60 |
| 6 | 83.35 | 2.13 | 1857.46 |
| 7 | 81.21 | 1.86 | 1885.39 |
| 8 | 80.51 | 2.54 | 1746.84 |
| 9 | 91.09 | 3.73 | 1757.90 |
| 10 | 84.25 | 3.51 | 1681.89 |
| 11 | 85.99 | 2.79 | 1863.06 |
| 12 | 98.06 | 3.47 | 1977.92 |
| 13 | 96.03 | 3.64 | 1951.06 |
| 14 | 121.05 | 3.98 | 2286.45 |
| 15 | 94.47 | 3.80 | 1856.69 |
| 16 | 98.99 | 3.54 | 1606.41 |
| 17 | 96.86 | 3.47 | 1803.49 |
| 18 | 98.46 | 3.40 | 1679.84 |
| 19 | 96.71 | 3.91 | 1761.14 |
| 20 | 94.03 | 3.37 | 2062.75 |
| 21 | 95.84 | 4.67 | 1812.54 |
| 22 | 97.39 | 3.71 | 1777.79 |
| 23 | 99.86 | 3.93 | 1788.82 |
| 24 | 93.95 | 3.96 | 2446.36 |
| 25 | 100.41 | 3.55 | 1986.17 |
| 26 | 107.03 | 3.88 | 2274.66 |
| 27 | 97.24 | 3.74 | 2134.62 |
| 28 | 100.96 | 3.67 | 2072.64 |
| 29 | 99.10 | 5.32 | 2544.07 |
| 30 | 96.04 | 4.12 | 1970.14 |
| 31 | 97.30 | 3.92 | 2577.90 |
| 32 | 98.62 | 3.82 | 1992.24 |
| 33 | 100.61 | 3.72 | 1747.95 |
| 34 | 98.11 | 3.72 | 1541.77 |
| 35 | 98.81 | 3.62 | 1350.77 |

Entrada 131.69 ms · salida 1789.39 ms · fuera 120.49 ms · total 75711.37 ms por decode.
**Expertos: 92.8 % del tiempo total.** Atención 4.4 %, router 0.2 %, resto (entrada, salida, fuera) 2.7 %.

## Sobrecarga de la traza

tg con el prompt de referencia, 128 tokens, 3 repeticiones intercaladas por modo.

| modo | tg (tok/s) | caída |
|---|---|---|

## Cómo leerlo

- Un segmento va de un tensor observado al siguiente: atención = `ffn_inp-N` desde el `l_out-(N-1)` anterior (la capa 0 desde `embd`); router = hasta `ffn_moe_topk-N`; expertos = hasta `l_out-N`; salida = hasta `result_output`. Entrada = del inicio del decode hasta `embd`; fuera = total menos la suma de segmentos.
- Observar un tensor obliga a ggml a cortar el grafo ahí y a sincronizar: los tiempos incluyen ese costo, que es el que mide la tabla de sobrecarga.
- Lo que tarda el propio callback (leer ids y pesos) no se cuenta en ningún segmento.
