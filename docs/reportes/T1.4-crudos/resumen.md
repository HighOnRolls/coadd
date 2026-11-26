## M1 (MELINA sola, modelo entero con mmap, `bloque medir`)
| Hilos | tg bloque unico por rep. (tok/s) | mediana | tg entero por rep. (tok/s) | mediana |
|---|---|---|---|---|
| 4 | 2.36 / 2.33 / 2.40 / 2.29 / 2.30 | 2.33 | 1.62 / 1.99 / 1.76 / 1.77 / 2.10 | 1.77 |
| 6 | 2.19 / 2.32 / 2.32 / 2.45 / 2.59 | 2.32 | 1.54 / 2.04 / 1.86 / 2.04 / 2.06 | 2.04 |

M1 elegido: 4 hilos, 2.33 tok/s (mediana de `tg_bloques_tps`, mismo camino de codigo que el repartido).

## Repartido (f32, precarga, TCP_NODELAY, 128 decodes, 5 repeticiones)
| Modo | tg por rep. (tok/s) | tg mediana | ms/tok mediana | p95 ms | >80 ms por rep. | >1,5 x mediana por rep. | max ms |
|---|---|---|---|---|---|---|---|
| wifi | 8.52 / 8.72 / 8.49 / 8.80 / 8.85 | 8.72 | 111.0 | 130.7 | 128 / 128 / 128 / 128 / 128 | 4 / 0 / 0 / 0 / 0 | 230 |
| cable | 9.52 / 9.47 / 9.14 / 9.43 / 9.44 | 9.44 | 103.0 | 122.5 | 128 / 128 / 128 / 128 / 128 | 0 / 0 / 0 / 0 / 0 | 143 |

## Desglose por token (mediana de las medianas por repeticion)
| Modo | ms/token total | calculo coordinador (bloque 0..=25) | calculo nodo (26..=47 + salida) | calculo suma | red + resto (total - calculo) |
|---|---|---|---|---|---|
| wifi | 111.0 | 50.1 | 50.3 | 100.4 | 10.6 |
| cable | 103.0 | 50.2 | 49.7 | 99.9 | 3.1 |

Estimacion de Opus: ~132 ms por token de calculo con este modelo.

## Criterio de la puerta 1 (ADR 0017) y prediccion contra medido
| Que | Prediccion | Medido | Error de la prediccion | Nulo ("repartido = M1") y su error | Resultado |
|---|---|---|---|---|---|
| M1 (MELINA sola) | 5.20 tok/s | 2.33 | +123.3 % | n/a | |
| Repartido wifi | 6.80 (rango 6.0-7.4) | 8.72 | -22.0 % | 2.33 (-73.3 %) | no cumplida (rango); le gana al nulo |
| Repartido cable | 7.20 (rango 6.5-7.8) | 9.44 | -23.7 % | 2.33 (-75.3 %) | no cumplida (rango); le gana al nulo |
| Puerta 1: Wi-Fi >= 1,10 x M1 y >= 2 tok/s | pasa (1,18 x) | 3.743 x M1, 8.72 tok/s | | nulo: 1,000 x (no pasa) | **PASA** |
| Cable / M1 | | 4.053 x | | | |

## Tokens (prompt fijo, greedy, 32 tokens)
| Comparacion | tokens | identicos | primer token distinto |
|---|---|---|---|
| M1 (referencia, 32) contra wifi (32) | 32 comparados | si | None |
| M1 (referencia, 32) contra cable (32) | 32 comparados | si | None |

## RAM libre (bytes; columnas: hora, momento, principal, MELINA)
2026-11-25T21:41:24,preparar-inicio,10946314240,9927467008
2026-11-25T21:42:22,preparar-inicio,10964295680,9960677376
2026-11-25T21:50:35,preparar-fin,10861117440,10538790912
2026-11-25T21:52:07,medir-inicio,10842464256,10451836928
2026-11-25T22:26:01,M1-fin,10761617408,13415493632
2026-11-25T22:30:47,medir-fin,12850634752,13068644352
2026-11-25T22:41:05,medir-inicio,12849266688,13034577920
2026-11-25T22:53:56,wifi-tras-reps,12544733184,3538669568
2026-11-25T22:55:56,wifi-tras-tokens,12483477504,3585957888
2026-11-25T23:08:30,cable-tras-reps,12675440640,3686391808
2026-11-25T23:10:25,cable-tras-tokens,12585607168,3665309696
2026-11-25T23:10:32,medir-fin,12634394624,12523249664

RAM libre minima de la principal durante la corrida de tokens (wifi): 2.46 GB (203 muestras)
RAM libre minima de la principal durante la corrida de tokens (cable): 2.59 GB (198 muestras)
