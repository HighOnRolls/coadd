| Variante | pedidos | mediana tok/s | min | max |
|---|---|---|---|---|
| viejo | 20 | 22.42 | 15.92 | 27.75 |
| nuevo | 20 | 24.94 | 20.28 | 27.03 |

nuevo / viejo (medianas): 1.113  (+11.3 %)

Por ronda (mediana de los 5 pedidos de cada arranque):

| ronda | viejo | nuevo | nuevo/viejo |
|---|---|---|---|
| 0 | 25.85 | 25.32 | 0.979 |
| 1 | 20.57 | 24.68 | 1.200 |
| 2 | 25.13 | 25.84 | 1.028 |
| 3 | 21.69 | 24.60 | 1.134 |

`timings.tok_s` (servidor) en el nuevo: mediana 24.94, contra 24.94 medido del lado del cliente con los trozos SSE.
dispersion viejo: desvio/media = 15.4 %
dispersion nuevo: desvio/media = 7.6 %
