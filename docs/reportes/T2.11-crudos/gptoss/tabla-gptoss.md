# T2.10 - Bateria con 3 maquinas (generado por scripts/validar-t210.py)

RTT (ping, 10 muestras, medido antes de la bateria): PC-servidor 64 ms (63-66), MELINA-servidor 64 ms (64-65). El servidor es una **VM de centro de datos con IP publica** (no es un equipo domestico); por internet se entra siempre por el relay de la PC.


## gpt-oss-120b MXFP4 (128 tokens, greedy, texto de T1.34, 3 vueltas en una sesion, calentamiento descartado)

| config | nodos | red | por vuelta (tok/s) | n | media | rango | vs MELINA sola | vs mejor sola |
|---|---|---|---|---|---|---|---|---|
| S-MEL | MELINA sola | ninguna | 1.25, 1.18, 1.21 | 3 | 1.21 | 1.18-1.25 | - | 1.00x |
| R3 | PC + MELINA + servidor | LAN + internet por relay (RTT 64 ms) | 2.71, 2.73, 2.75 | 3 | 2.73 | 2.71-2.75 | 2.25x | 2.25x |

| config | N maquinas | tok/s (media) | RAM sumada (GB) | modelo (GB) | RAM / modelo |
|---|---|---|---|---|---|
| S-MEL | 1 | 1.21 | 16.0 | 63.4 | 0.25 |
| R3 | 3 | 2.73 | 47.9 | 63.4 | 0.76 |

### Prediccion de Opus y nulo (nulo = igual a la mejor maquina sola de esa noche = 1.21 tok/s)

| config | medido (media) | rango medido | prediccion | rango predicho | error pred. (%) | error nulo (%) | dentro del rango | pred. le gana al nulo |
|---|---|---|---|---|---|---|---|---|
| R3 | 2.73 | 2.71-2.75 | 2.7 | 2.0-3.5 | 1.1 | 55.6 | si | si |

Para las solas el nulo es la mejor sola de la noche (si es ella misma, error 0 y no valida nada); el nulo es el que cuenta para las repartidas.
