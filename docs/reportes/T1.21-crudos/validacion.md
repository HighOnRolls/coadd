# T1.21 - validacion del arranque (generado por scripts/validar-t121.py)

Regimen = 71.51 ms (estimador). Medidos: media 128 = 120.8, media 512 = 86.2, tokens 97-128 = 89.1, tokens 385-512 = 74.3 ms.

## Ajuste (exceso sobre el regimen)

| ajuste con | a (ms) | tau (tokens) | exceso total S (s) |
|---|---|---|---|
| 128 | 132.4 | 51 | 6.75 |
| 512 | 111.3 | 55 | 6.12 |
| 128+512 | 124.4 | 52 | 6.47 |

## Validacion cruzada (error de la media de ms por token)

| candidata | ajusta 128 -> predice 512 | ajusta 512 -> predice 128 | error absoluto medio |
|---|---|---|---|
| nulo: sin arranque | 71.5 ms (-17.1 %) | 71.5 ms (-40.8 %) | 28.9 % |
| A: a y tau libres | 84.6 ms (-1.9 %) | 114.3 ms (-5.4 %) | 3.7 % |
| B: S = k x GB, tau fijo | 84.7 ms (-1.8 %) | 113.6 ms (-5.9 %) | 3.8 % |

Elegida (menor error cruzado): **A: a y tau libres**. Constantes finales (ajuste con 128+512): a = 124.43 ms, tau = 52 tokens, S = 6.470 s para 15.4 GB (420.2 ms por GB y por token-equivalente).

## Predicho / medido / nulo (error = (predicho - medido) / medido)

| caso | predicho | medido | error modelo | nulo | error nulo |
|---|---|---|---|---|---|
| coordinador 0-29, media 128 tokens (con arranque) | 117.3 ms | 120.8 ms | -2.9 % | 71.5 ms | -40.8 % |
| coordinador 0-29, media 512 tokens (con arranque) | 84.0 ms | 86.2 ms | -2.6 % | 71.5 ms | -17.1 % |
| coordinador 0-29, regimen (tokens 385-512) | 71.5 ms | 74.3 ms | -3.7 % | 117.5 ms | +58.2 % |
| nodo principal 30-47, regimen (tokens 385-512) | 52.6 ms | 65.4 ms | -19.6 % | 44.2 ms | -32.5 % |
| nodo principal 30-47, media 128 tokens | 52.6 ms | 58.9 ms | -10.6 % | 44.2 ms | -24.9 % |
| reparto completo por Wi-Fi, regimen (385-512) | 7.18 tok/s | 6.76 tok/s | +6.3 % | 3.82 tok/s | -43.5 % |
| reparto completo por Wi-Fi, primeros 128 | 5.40 tok/s | 5.36 tok/s | +0.9 % | 3.82 tok/s | -28.7 % |

Nodo principal, medias por corrida de 513: 65.1, 62.4, 61.3 ms; de 129: 59.3, 58.7, 58.7, 58.7 ms. Red = L 12.1 + salto 3.0 ms (L de T1.12b, derivada de un medido de Wi-Fi: no es validacion independiente).

Nulos: bloque = T1.19 por cable (117.5 ms); nodo = caso de ajuste de la principal (44.2 ms, T1.4c); reparto = MELINA sola (3.82 tok/s, T1.8).

Texto para el codigo: ARRANQUE_A_MS = 124.43; ARRANQUE_TAU = 52; GB_REF = 15.4
