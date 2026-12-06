# E3d parte A: simulacion de politicas de cache (gpt-oss-120b, bloque 7-35 de MELINA)

Traza: E3a (6 prompts, 768 tokens generados, cache fria por prompt; el prompt entra al cache). Capacidad: 6 GB (spec; no hay working set medido de T3.x para el bloque 7-35) - tronco 0.96 GB (33.3 MB/capa, de E3a) = 380 de 3712 expertos (10.2 %). Sin cache: 1533 MB/token (29 capas x 4 x 13.22 MB).

Supuesto de tok/s: el token es espera de disco + un resto fijo. Calibrado con E3c: 1.955 tok/s = 512 ms, 257 MB a 0.55 GB/s = 467 ms de disco, resto fijo 44 ms. Columna 'a 0,55 GB/s' = el disco sigue rindiendo como en E3c (cache propia con lecturas chicas); columna 'a 2,83 GB/s' = lecturas grandes como E3a (b) (hipotesis, solo vale si la politica lee en bloques de 4,4 MB).

| politica | aciertos | MB leidos/token | tok/s a 0,55 GB/s | ganancia vs (1) | tok/s a 2,83 GB/s | ganancia vs (1) |
|---|---|---|---|---|---|---|
| (1) LRU de paginas (64 KiB) | 57.4 % | 661 | 0.80 | +0.0 % | 3.60 | +0.0 % |
| (2) LRU de expertos enteros | 57.7 % | 649 | 0.82 | +1.7 % | 3.65 | +1.5 % |
| (3a) LFU envejecido, vida media 16 tokens | 53.1 % | 719 | 0.74 | -7.9 % | 3.35 | -7.0 % |
| (3b) LFU envejecido, vida media 64 tokens | 39.4 % | 929 | 0.58 | -28.1 % | 2.68 | -25.5 % |
| (3c) LFU envejecido, vida media 256 tokens | 37.0 % | 966 | 0.56 | -30.9 % | 2.59 | -28.0 % |
| (4) tronco fijo + 50 % mas usados del pedido + 50 % LRU | 57.0 % | 660 | 0.80 | +0.1 % | 3.61 | +0.1 % |
| nulo: conjunto fijo al azar | 9.7 % | 1385 | 0.39 | -51.4 % | 1.87 | -48.0 % |
| sin cache | 0.0 % | 1533 | 0.35 | -56.0 % | 1.71 | -52.6 % |

Validacion contra E3c: la LRU de paginas predice 661 MB/token; se midieron 257 MB/token (error +157 %). Nulo 'sin cache' predice 1533 MB (error +497 %).

## Barrido de capacidad (MB leidos/token; E3c midio 257): la capacidad de 6 GB de la spec no explica lo medido

| capacidad | (2) LRU expertos | (3a) LFU 16 | (4) fijar+LRU | ganancia (4) vs (2) a 0,55 GB/s | ganancia mejor vs (2) a 2,83 GB/s |
|---|---|---|---|---|---|
| 6 GB | 649 | 719 | 660 | -1.5 % | +0.0 % |
| 10 GB | 406 | 389 | 416 | -2.2 % | +3.3 % |
| 14 GB | 241 | 247 | 260 | -6.9 % | +0.0 % |
| 18 GB | 163 | 161 | 163 | -0.0 % | +0.7 % |
| 22 GB | 118 | 115 | 119 | -0.7 % | +1.3 % |
| 30 GB | 59 | 58 | 81 | -21.4 % | +0.3 % |
