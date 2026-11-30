# T1.27 resumen de pequeno (generado por validar-t127.py)

tok/s de generacion. A: se descarta la 1a muestra de llama-bench. B/X: dei (calentamiento ya descartado).

| corrida | variante | muestras validas | mediana corrida | todas (sin descartar) |
|---|---|---|---|---|
| 01-A | A | 32.922, 33.035, 32.957 | 32.957 | 32.995, 32.922, 33.035, 32.957 |
| 01-B | B | 32.611, 32.632, 32.832 | 32.632 | 32.611, 32.632, 32.832 |
| 02-A | A | 33.126, 33.084, 33.071 | 33.084 | 33.046, 33.126, 33.084, 33.071 |
| 02-B | B | 32.830, 32.830, 32.810 | 32.830 | 32.830, 32.830, 32.810 |
| 03-A | A | 33.091, 33.095, 33.040 | 33.091 | 33.024, 33.091, 33.095, 33.040 |
| 03-B | B | 32.867, 32.810, 32.743 | 32.810 | 32.867, 32.810, 32.743 |

| variante | n | mediana | min | max | vs A (%) | nulo (DEI = llama-bench) error % |
|---|---|---|---|---|---|---|
| A | 9 | 33.071 | 32.922 | 33.126 | - | - |
| B | 9 | 32.810 | 32.611 | 32.867 | -0.8 | 0.8 |
