## tanda 1

control llama-bench: media 1.759 tok/s (n=10)

| corrida | muestras tok/s | media | vs control | fallos de pagina (M) | pico WS (GB) |
|---|---|---|---|---|---|
| 01-ctl1 | 1.71, 2.07 | 1.893 | +7.6 % | 5.26 | 13.7 |
| 02-dei1 | 1.07, 0.98 | 1.022 | -41.9 % | 14.17 | 13.6 |
| 03-poll0 | 1.74, 1.81 | 1.777 | +1.0 % | 5.28 | 13.8 |
| 04-ctl2 | 1.71, 1.74 | 1.721 | -2.1 % | 5.28 | 13.7 |
| 05-t4 | 1.41, 1.65 | 1.531 | -12.9 % | 5.25 | 13.7 |
| 06-t8 | 1.85, 1.80 | 1.826 | +3.8 % | 5.27 | 13.7 |
| 07-ctl3 | 1.80, 1.68 | 1.739 | -1.1 % | 5.28 | 13.7 |
| 08-strict | 1.70, 1.73 | 1.711 | -2.7 % | 5.29 | 13.7 |
| 09-prio2 | 1.73, 1.73 | 1.733 | -1.5 % | 5.30 | 13.8 |
| 10-ctl4 | 1.68, 1.82 | 1.749 | -0.6 % | 5.24 | 13.9 |
| 11-nowarm | 1.61, 1.56 | 1.581 | -10.1 % | 5.48 | 14.0 |
| 12-t12 | 2.02, 1.90 | 1.960 | +11.5 % | 5.32 | 13.8 |
| 13-dei2 | 1.08, 1.04 | 1.058 | -39.9 % | 14.10 | 13.8 |
| 14-ctl5 | 1.66, 1.72 | 1.691 | -3.8 % | 5.28 | 13.7 |

DEI: media 1.040 (n=4); nulo "DEI = llama-bench" (1.759) erra +69.1 % respecto de DEI

## tanda 2

control llama-bench: media 1.738 tok/s (n=6)

| corrida | muestras tok/s | media | vs control | fallos de pagina (M) | pico WS (GB) |
|---|---|---|---|---|---|
| 01-ctl6 | 1.78, 1.81 | 1.799 | +3.5 % | 5.22 | 13.8 |
| 02-dei3 | 1.03, 1.06 | 1.043 | -40.0 % | 13.97 | 13.8 |
| 03-deialea1 | 1.01, 1.01 | 1.009 | -42.0 % | 14.00 | 13.8 |
| 04-ctl7 | 1.69, 1.74 | 1.719 | -1.1 % | 5.31 | 13.7 |
| 05-deialea2 | 1.02, 1.05 | 1.034 | -40.5 % | 14.01 | 13.8 |
| 06-dei4 | 1.04, 0.95 | 0.995 | -42.8 % | 13.87 | 13.8 |
| 07-ctl8 | 1.73, 1.67 | 1.697 | -2.3 % | 5.26 | 13.8 |
| 08-deialea12 | 1.12, 1.15 | 1.133 | -34.8 % | 14.07 | 13.8 |

DEI: media 1.043 (n=10); nulo "DEI = llama-bench" (1.738) erra +66.7 % respecto de DEI

## tanda 3

control llama-bench: media 1.738 tok/s (n=6)

| corrida | muestras tok/s | media | vs control | fallos de pagina (M) | pico WS (GB) |
|---|---|---|---|---|---|
| 01-ctl9 | 1.73, 1.79 | 1.760 | +1.3 % | 5.26 | 13.8 |
| 02-deialea3 | 2.13, 2.18 | 2.155 | +24.0 % | 5.83 | 13.8 |
| 03-deialea4 | 2.07, 2.50 | 2.284 | +31.4 % | 5.53 | 13.7 |
| 04-ctl10 | 1.67, 1.77 | 1.720 | -1.0 % | 5.31 | 13.6 |
| 05-dei5 | 1.03, 1.06 | 1.045 | -39.9 % | 14.02 | 13.7 |
| 06-ctl11 | 1.69, 1.78 | 1.733 | -0.3 % | 5.25 | 13.9 |

DEI: media 1.828 (n=6); nulo "DEI = llama-bench" (1.738) erra -4.9 % respecto de DEI

## tanda 4

control llama-bench: media 4.195 tok/s (n=6)

| corrida | muestras tok/s | media | vs control | fallos de pagina (M) | pico WS (GB) |
|---|---|---|---|---|---|
| 01-ctlq1 | 4.25, 4.18 | 4.217 | +0.5 % | 4.99 | 13.7 |
| 02-deiq1 | 3.51, 3.42 | 3.462 | -17.5 % | 8.17 | 13.6 |
| 04-ctlq2 | 4.15, 4.21 | 4.179 | -0.4 % | 5.04 | 13.6 |
| 06-deiq2 | 3.46, 3.75 | 3.602 | -14.1 % | 8.19 | 13.7 |
| 07-ctlq3 | 4.16, 4.22 | 4.188 | -0.2 % | 5.02 | 13.6 |

DEI: media 3.532 (n=4); nulo "DEI = llama-bench" (4.195) erra +18.8 % respecto de DEI

## tanda 5

control llama-bench: media 4.088 tok/s (n=4)

| corrida | muestras tok/s | media | vs control | fallos de pagina (M) | pico WS (GB) |
|---|---|---|---|---|---|
| 01-ctlq4 | 4.28, 4.12 | 4.199 | +2.7 % | 5.04 | 13.6 |
| 02-dealeq3 | 4.02, 3.93 | 3.975 | -2.8 % | 7.62 | 13.6 |
| 03-dealeq4 | 3.93, 3.93 | 3.931 | -3.9 % | 7.69 | 13.6 |
| 04-ctlq5 | 3.87, 4.09 | 3.978 | -2.7 % | 5.04 | 13.6 |
| 05-deiq3 | 3.30, 3.74 | 3.518 | -14.0 % | 8.53 | 13.6 |

DEI: media 3.518 (n=2); nulo "DEI = llama-bench" (4.088) erra +16.2 % respecto de DEI

## resumen

| caso | n | media tok/s | vs llama-bench |
|---|---|---|---|
| gpt-oss llama-bench | 22 | 1.747 | +0.0 % |
| gpt-oss DEI greedy | 14 | 1.029 | -41.1 % |
| gpt-oss DEI aleatorio | 4 | 2.219 | +27.0 % |
| Q6 llama-bench | 10 | 4.152 | +0.0 % |
| Q6 DEI greedy | 6 | 3.528 | -15.0 % |
| Q6 DEI aleatorio | 4 | 3.953 | -4.8 % |
