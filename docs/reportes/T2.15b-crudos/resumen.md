| binario | caso | rep | falla | ausencia | siguiente | 503 en siguiente | pasos al respaldo | vueltas al principal | pausa falla (s) |
|---|---|---|---|---|---|---|---|---|---|
| A | muerto | 1 | 200 | 200 | 200 | 0 | 1 | 1 | 53.5 |
| A | muerto | 2 | 200 | 200 | 200 | 0 | 1 | 1 | 1.9 |
| A | muerto | 3 | 200 | 200 | 200 | 0 | 1 | 1 | 1.5 |
<!-- A-muerto: lineas 503/rechazo en logs servir: 0 -->
| B | muerto | 1 | 200 | 200 | 200 | 0 | 1 | 1 | 4.0 |
| B | muerto | 2 | 200 | 200 | 200 | 0 | 1 | 1 | 1.8 |
| B | muerto | 3 | 200 | 200 | 200 | 0 | 1 | 1 | 1.5 |
<!-- B-muerto: lineas 503/rechazo en logs servir: 0 -->
| A | congelado | 1 | 200 | 200 | 200 | 0 | 1 | 1 | 53.7 |
| A | congelado | 2 | 200 | 200 | 200 | 0 | 1 | 1 | 10.8 |
| A | congelado | 3 | 200 | 200 | 200 | 0 | 1 | 1 | 10.8 |
<!-- A-congelado: lineas 503/rechazo en logs servir: 0 -->
| B | congelado | 1 | 200 | 200 | 200 | 0 | 1 | 1 | 13.7 |
| B | congelado | 2 | 200 | 200 | 200 | 0 | 1 | 1 | 11.3 |
| B | congelado | 3 | 200 | 200 | 200 | 0 | 1 | 1 | 11.0 |
<!-- B-congelado: lineas 503/rechazo en logs servir: 0 -->
