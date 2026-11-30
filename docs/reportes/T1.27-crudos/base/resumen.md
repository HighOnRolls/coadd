# T1.27 resumen de base (generado por validar-t127.py)

tok/s de generacion. A: se descarta la 1a muestra de llama-bench. B/X: dei (calentamiento ya descartado).

| corrida | variante | muestras validas | mediana corrida | todas (sin descartar) |
|---|---|---|---|---|
| 01-A | A | 5.406, 5.232, 5.554 | 5.406 | 5.298, 5.406, 5.232, 5.554 |
| 02-B | B | 4.268, 4.260, 4.281 | 4.268 | 4.268, 4.260, 4.281 |
| 03-A | A | 5.330, 5.184, 5.446 | 5.330 | 5.229, 5.330, 5.184, 5.446 |
| 04-B | B | 4.252, 4.233, 4.238 | 4.238 | 4.252, 4.233, 4.238 |
| 05-A | A | 5.390, 5.181, 5.431 | 5.390 | 5.215, 5.390, 5.181, 5.431 |
| 06-B | B | 4.293, 4.255, 4.357 | 4.293 | 4.293, 4.255, 4.357 |

| variante | n | mediana | min | max | vs A (%) | nulo (DEI = llama-bench) error % |
|---|---|---|---|---|---|---|
| A | 9 | 5.390 | 5.181 | 5.554 | - | - |
| B | 9 | 4.260 | 4.233 | 4.357 | -21.0 | 21.0 |
