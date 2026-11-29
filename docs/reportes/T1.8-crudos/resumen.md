## M1: MELINA sola, Q6_K, 6 hilos (A = llama-bench tg128, C = `dei bloque medir --entero`)
| Camino | corridas (T1.4c x3 + T1.8 x2) | mediana | min | max |
|---|---|---|---|---|
| A llama-bench | 4.29 / 4.64 / 4.66 / 4.35 / 4.70 | 4.64 | 4.29 | 4.70 |
| C dei --entero | 3.81 / 3.78 / 3.82 / 4.06 / 3.97 | 3.82 | 3.78 | 4.06 |
| A solo T1.8 | 4.35 / 4.70 | 4.52 | 4.35 | 4.70 |

M1 = max de las medianas (las 5 corridas) = 4.64 tok/s; solo T1.4c = 4.64.

## Repartido (f32, 128 decodes, 3 repeticiones por pasada). Orden T1.8: cable, wifi, cable, wifi
| Modo | Origen | tg por rep. (tok/s) | mediana | min | max |
|---|---|---|---|---|---|
| wifi | T1.4c | 7.09 / 7.15 / 6.79 | 7.09 | 6.79 | 7.15 |
| cable | T1.4c | 7.70 / 7.70 / 7.72 | 7.70 | 7.70 | 7.72 |
| cable | T1.8 pasada 1 | 7.70 / 7.67 / 7.62 | 7.67 | 7.62 | 7.70 |
| wifi | T1.8 pasada 1 | 7.02 / 7.13 / 7.24 | 7.13 | 7.02 | 7.24 |
| cable | T1.8 pasada 2 | 7.66 / 7.68 / 7.65 | 7.66 | 7.65 | 7.68 |
| wifi | T1.8 pasada 2 | 7.23 / 7.22 / 7.22 | 7.22 | 7.22 | 7.23 |

## Todas las corridas juntas (T1.4c + T1.8)
| Modo | n | mediana | min | max | vs M1 | nulo "= M1" (error) |
|---|---|---|---|---|---|---|
| wifi | 9 | 7.15 | 6.79 | 7.24 | 1.542 x | 4.64 (-35.1 %) |
| cable | 9 | 7.68 | 7.62 | 7.72 | 1.656 x | 4.64 (-39.6 %) |

Solo T1.8 (6 corridas por modo):
- wifi: mediana 7.22, min 7.02, max 7.24, vs M1 1.557 x
- cable: mediana 7.67, min 7.62, max 7.70, vs M1 1.653 x

## Efecto del orden (T1.8): pasada 1 (cable antes de wifi) contra pasada 2
| Modo | pasada 1 (mediana) | pasada 2 (mediana) | dif. % | T1.4c (wifi antes de cable) | dif. T1.4c vs T1.8 % |
|---|---|---|---|---|---|
| cable | 7.67 | 7.66 | -0.1 | 7.70 | -0.4 |
| wifi | 7.13 | 7.22 | +1.2 | 7.09 | +1.7 |

## Desglose por token (mediana de las medianas por repeticion)
| Modo | Origen | ms/token | calculo principal | calculo MELINA | red + resto | quieto principal | quieto MELINA |
|---|---|---|---|---|---|---|---|
| wifi | T1.4c | 138.3 | 44.2 | 79.0 | 15.1 | 94.1 (68 %) | 59.3 (43 %) |
| cable | T1.4c | 126.5 | 44.3 | 79.0 | 3.2 | 82.3 (65 %) | 47.5 (38 %) |
| cable | T1.8 pasada 1 | 127.2 | 44.5 | 79.2 | 3.6 | 82.8 (65 %) | 48.1 (38 %) |
| wifi | T1.8 pasada 1 | 135.7 | 44.5 | 78.8 | 12.3 | 91.2 (67 %) | 56.9 (42 %) |
| cable | T1.8 pasada 2 | 127.0 | 44.4 | 79.0 | 3.6 | 82.6 (65 %) | 48.0 (38 %) |
| wifi | T1.8 pasada 2 | 135.7 | 44.5 | 79.0 | 12.1 | 91.1 (67 %) | 56.6 (42 %) |

## Prediccion (Opus) contra medido y contra el nulo
| Que | Prediccion | Medido | Nulo | Veredicto |
|---|---|---|---|---|
| Puerta 1 repetida, Wi-Fi (mediana T1.8) | 6,6-7,6 tok/s; >= 1,10 x M1 | 7.22 (1.557 x M1) | 4.64 (= M1; error -35.8 %) | dentro del rango; pasa |
| Diferencia por el orden | < 5 % | cable 0.1 %, wifi 1.2 % (pasada 2 contra pasada 1) | n/a | cumple |
