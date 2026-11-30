| caso | medido tok/s | predicho | error % | nulo (repartido = MELINA sola, dei) | error nulo % |
|---|---|---|---|---|---|
| repartido (PC 0-5 + MELINA 6-35), 3 corridas x 129 | 1.351 (min 1.340, max 1.359) | 0.9 | 33 | 1.02 | 24 |
| M1 MELINA sola, dei bloque medir | 1.025 | 0.7 | 32 | - | - |
| M1 MELINA sola, llama-bench | 1.749 | 0.7 | 60 | - | - |
| PC sola (HDD), llama-bench 16 tokens | 0.1241 | 0.05 | 60 | - | - |

Cociente repartido / M1 (dei): 1.32; repartido / M1 (llama-bench): 0.77. Prediccion: 1,25; Opus: >= 1,5.
tok/s primeros 32 / ultimos 32 tokens (media de las 3 corridas): 1.697 / 1.185
Fase A, disco de MELINA: lectura media 304 MB/s, maxima 3178 MB/s; RAM libre minima 0.00 GB
Fase M1, disco de MELINA: lectura media 594 MB/s, maxima 3259 MB/s; RAM libre minima 0.21 GB
