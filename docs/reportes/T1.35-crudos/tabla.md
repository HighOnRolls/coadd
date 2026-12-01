## A. Puerta Q6 en una sola sesion (256 tokens, prompt real de T1.34, intercalado)

| caso | n | media tok/s | min | max | predicho | error % |
|---|---|---|---|---|---|---|
| repartido T1.4c (servir + API) | 3 | 7.130 | 7.080 | 7.160 | 7.0 | 1.8 |
| MELINA sola, DEI `--sin-repack` | 3 | 5.333 | 5.200 | 5.500 | 5.3 | 0.6 |
| MELINA sola, llama-server sin repack | 3 | 5.142 | 5.093 | 5.177 | 5.3 | 3.1 |

**Puerta Q6 = repartido / mejor MELINA sola (DEI) = 7.130 / 5.333 = 1.337x** (rango 1.287x a 1.377x: minimo del repartido / maximo de la sola, y al reves).

| modelo | puerta | predicho | error % | nulo (repartido = MELINA sola = 1,00x) | error nulo % |
|---|---|---|---|---|---|
| puerta Q6 | 1.337 | 1.32 | 1.3 | 1.00 | 25.2 |

El modelo le gana al nulo: si.

## B. gpt-oss repartido, `--prefetch-expertos M` en el nodo de MELINA (128 tokens, 2 vueltas intercaladas)

Fallos de pagina y bytes leidos con ReadFile: contadores del proceso del nodo (psapi / GetProcessIoCounters) al ultimo muestreo de 1 s; `read_bytes` = lo que lee el prefetch (el mmap no cuenta). Las estadisticas internas del prefetch (tareas completadas/cortadas) no las imprime el nodo: no estan registradas.

| M | tok/s por vuelta | media | vs M=0 % | error del nulo (M=0) % | fallos de pagina (media) | read_bytes MB (media) | RAM libre min GB |
|---|---|---|---|---|---|---|---|
| 0 | 1.951 / 1.819 | 1.885 | +0.0 | 0.0 | 10,397,204 | 53,043 | 0.25 |
| 8 | 1.894 / 1.866 | 1.880 | -0.3 | 0.3 | 10,479,866 | 100,848 | 0.24 |
| 16 | 1.883 / 1.815 | 1.849 | -1.9 | 1.9 | 10,407,284 | 102,606 | 0.17 |
| 32 | 1.868 / 1.844 | 1.856 | -1.6 | 1.6 | 10,445,832 | 106,219 | 0.24 |

Umbral de ruido: 7.0 % (el mayor entre 3 % y la dispersion relativa de M=0). Menor M que empeora mas alla del ruido: **ninguno**.

Prediccion: M=0 1.3 tok/s (medido 1.885, error 31.0 %); M=8/16 entre -5 % y +5 %; M=32 entre -15 % y 0 %.
