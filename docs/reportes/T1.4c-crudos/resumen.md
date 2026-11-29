## M1: MELINA sola, Q6_K, 6 hilos (A = llama-bench tg128, C = `dei bloque medir --entero`), intercalados
| Camino | tg por par (tok/s) | mediana |
|---|---|---|
| A llama-bench | 4.29 / 4.64 / 4.66 | 4.64 |
| C dei --entero | 3.81 / 3.78 / 3.82 | 3.81 |

M1 = max de las medianas = 4.64 tok/s (llama-bench).

## Repartido (f32, bloque principal con precarga, bloque de MELINA con --mmap, 128 decodes, 3 repeticiones)
| Modo | tg por rep. (tok/s) | tg mediana | ms/tok mediana | p95 ms | max ms |
|---|---|---|---|---|---|
| wifi | 7.09 / 7.15 / 6.79 | 7.09 | 138.3 | 155.6 | 212 |
| cable | 7.70 / 7.70 / 7.72 | 7.70 | 126.5 | 145.2 | 178 |

## Desglose por token y tiempo quieto de cada nodo (mediana de las medianas por repeticion)
| Modo | ms/token | calculo principal (0..=17) | calculo MELINA (18..=47 + salida) | red + resto | quieto principal (ms, %) | quieto MELINA (ms, %) |
|---|---|---|---|---|---|---|
| wifi | 138.3 | 44.2 | 79.0 | 15.1 | 94.1 (68 %) | 59.3 (43 %) |
| cable | 126.5 | 44.3 | 79.0 | 3.2 | 82.3 (65 %) | 47.5 (38 %) |

Prediccion: quieto principal ~65-70 %, MELINA ~35 %; nulo 50 % / 50 %.

## Prediccion contra medido y contra el nulo ("repartido = M1")
| Que | Prediccion (rango) | Medido | Error pred. | Nulo y su error | Resultado |
|---|---|---|---|---|---|
| M1 | 4.10 (3.6-4.6) | 4.64 | -11.6 % | n/a | fuera del rango |
| Repartido wifi | 5.75 (5.0-6.5) | 7.09 | -19.0 % | 4.64 (-34.7 %) | fuera del rango; le gana al nulo |
| Repartido cable | 6.25 (5.5-7.0) | 7.70 | -18.8 % | 4.64 (-39.8 %) | fuera del rango; le gana al nulo |
| Puerta 1 (Wi-Fi / M1 >= 1,10) | pasa (1,15-1,6x) | 1.530 x | | nulo 1,000 x (no pasa) | **PASA** |
| Cable / M1 | | 1.661 x | | | |

## Tokens (prompt fijo, greedy, 32 tokens)
| Comparacion | comparados | identicos | primer distinto |
|---|---|---|---|
| referencia M1 (32) contra wifi (32) | 32 | si | None |
| referencia M1 (32) contra cable (32) | 32 | si | None |

## Paginacion (muestreo cada ~1 s; columnas: hora, RAM libre, fallos de pagina/s, paginas leidas/s)
Los fallos incluyen la carga inicial del bloque; las "paginas leidas/s" son lecturas de disco por paginacion (en MELINA con --mmap incluyen leer el bloque).
| Modo | Maquina | muestras | RAM libre min (GB) | fallos/s mediana | fallos/s p95 | paginas leidas/s mediana | p95 | max | muestras con >1000 pag/s |
|---|---|---|---|---|---|---|---|---|---|
| wifi | principal | 393 | 1.30 | 7727 | 126172 | 26229 | 31456 | 39673 | 307 |
| wifi | melina | 520 | 0.20 | 665 | 58063 | 0 | 1480 | 46793 | 32 |
| cable | principal | 393 | 1.32 | 20449 | 130653 | 27510 | 31650 | 92642 | 310 |
| cable | melina | 511 | 1.86 | 639 | 65710 | 0 | 1526 | 32327 | 34 |

## RAM libre (bytes; hora, momento, principal, MELINA)
2026-11-29T08:14:03,medir-inicio,8001298432,13298749440
2026-11-29T08:16:27,M1-par1,7968763904,13514506240
2026-11-29T08:18:53,M1-par2,7982809088,13653999616
2026-11-29T08:21:18,M1-par3,7978217472,13749145600
2026-11-29T08:29:41,wifi-tras-reps,10072760320,4038696960
2026-11-29T08:31:14,wifi-tras-tokens,10069409792,2211393536
2026-11-29T08:31:19,medir-fin,10114310144,2202005504
2026-11-29T08:37:34,medir-inicio,9825542144,13525757952
2026-11-29T08:44:55,wifi-tras-reps,10234142720,3642990592
2026-11-29T08:46:27,wifi-tras-tokens,11042529280,1921138688
2026-11-29T08:53:45,cable-tras-reps,10741895168,3790389248
2026-11-29T08:55:16,cable-tras-tokens,10998960128,1903177728
2026-11-29T08:55:27,medir-fin,11053432832,13741002752
2026-11-29T09:01:25,medir-inicio,11055968256,13630058496
2026-11-29T09:08:41,wifi-tras-reps,10715533312,3638304768
2026-11-29T09:10:13,wifi-tras-tokens,10977996800,1789440000
2026-11-29T09:17:30,cable-tras-reps,10962542592,3715747840
2026-11-29T09:19:02,cable-tras-tokens,10846588928,1889443840
2026-11-29T09:19:13,medir-fin,10909663232,13780447232

