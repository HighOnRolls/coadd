# T1.27 resumen de exp2 (generado por validar-t127.py)

tok/s de generacion. A: se descarta la 1a muestra de llama-bench. B/X: dei (calentamiento ya descartado).

| corrida | variante | muestras validas | mediana corrida | todas (sin descartar) |
|---|---|---|---|---|
| 01-auto-A | A | 5.062, 4.901 | 4.982 | 4.804, 5.062, 4.901 |
| 02-mmap-A | A | 4.826, 4.845 | 4.836 | 4.524, 4.826, 4.845 |
| 03-dio-A | A | 3.501, 3.665 | 3.583 | 3.265, 3.501, 3.665 |
| 04-repack0-A | A | 5.107, 5.139 | 5.123 | 4.779, 5.107, 5.139 |
| 05-lazyoff-A | A | 5.018, 4.869 | 4.943 | 4.648, 5.018, 4.869 |
| 06-auto2-A | A | 4.775, 4.707 | 4.741 | 4.572, 4.775, 4.707 |

| variante | n | mediana | min | max | vs A (%) | nulo (DEI = llama-bench) error % |
|---|---|---|---|---|---|---|
| A | 12 | 4.857 | 3.501 | 5.139 | - | - |
