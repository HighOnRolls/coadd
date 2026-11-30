# T1.27 resumen de exp4 (generado por validar-t127.py)

tok/s de generacion. A: se descarta la 1a muestra de llama-bench. B/X: dei (calentamiento ya descartado).

| corrida | variante | muestras validas | mediana corrida | todas (sin descartar) |
|---|---|---|---|---|
| 01-ngl0-A | A | 5.437, 5.154 | 5.296 | 5.124, 5.437, 5.154 |
| 02-def-A | A | 5.352, 5.175 | 5.263 | 5.191, 5.352, 5.175 |
| 03-ngl0b-A | A | 5.199, 4.939 | 5.069 | 5.061, 5.199, 4.939 |
| 04-defb-A | A | 5.470, 5.256 | 5.363 | 4.991, 5.470, 5.256 |

| variante | n | mediana | min | max | vs A (%) | nulo (DEI = llama-bench) error % |
|---|---|---|---|---|---|---|
| A | 8 | 5.227 | 4.939 | 5.470 | - | - |
