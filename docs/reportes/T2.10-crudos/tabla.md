# T2.10 - Bateria con 3 maquinas (generado por scripts/validar-t210.py)

RTT (ping, 10 muestras, medido antes de la bateria): PC-servidor 64 ms (63-66), MELINA-servidor 64 ms (64-65). El servidor es una **VM de centro de datos con IP publica** (no es un equipo domestico); por internet se entra siempre por el relay de la PC.


## gpt-oss-120b MXFP4 (128 tokens, greedy, texto de T1.34, 3 vueltas en una sesion, calentamiento descartado)

| config | nodos | red | por vuelta (tok/s) | n | media | rango | vs MELINA sola | vs mejor sola |
|---|---|---|---|---|---|---|---|---|
| S-MEL | MELINA sola | ninguna | 1.32, 1.25, 1.24 | 3 | 1.27 | 1.24-1.32 | - | 0.65x |
| S-SRV | servidor solo (VM de centro de datos, IP publica) | ninguna | 2.00, 1.90, 2.00 | 3 | 1.97 | 1.90-2.00 | 1.55x | 1.00x |
| R2-SRV | PC + servidor | internet por relay (RTT PC-servidor 64 ms) | 2.55, 2.44, 2.39 | 3 | 2.46 | 2.39-2.55 | 1.93x | 1.25x |
| R3 | PC + MELINA + servidor | LAN + internet por relay (RTT 64 ms) | 2.66, 2.76, 2.81 | 3 | 2.74 | 2.66-2.81 | 2.16x | 1.40x |

| config | N maquinas | tok/s (media) | RAM sumada (GB) | modelo (GB) | RAM / modelo |
|---|---|---|---|---|---|
| S-MEL | 1 | 1.27 | 16.0 | 63.4 | 0.25 |
| S-SRV | 1 | 1.97 | 16.0 | 63.4 | 0.25 |
| R2-SRV | 2 | 2.46 | 31.9 | 63.4 | 0.50 |
| R3 | 3 | 2.74 | 47.9 | 63.4 | 0.76 |

### Prediccion de Opus y nulo (nulo = igual a la mejor maquina sola de esa noche = 1.97 tok/s)

| config | medido (media) | rango medido | prediccion | rango predicho | error pred. (%) | error nulo (%) | dentro del rango | pred. le gana al nulo |
|---|---|---|---|---|---|---|---|---|
| R3 | 2.74 | 2.66-2.81 | 2.7 | 2.0-3.5 | 1.6 | 28.3 | si | si |
| R2-SRV | 2.46 | 2.39-2.55 | 2.5 | - | 1.7 | 20.0 | - | si |
| S-SRV | 1.97 | 1.90-2.00 | 2.0 | 1.5-2.5 | 1.7 | 0.0 | si | no |

Para las solas el nulo es la mejor sola de la noche (si es ella misma, error 0 y no valida nada); el nulo es el que cuenta para las repartidas.

## Qwen3-30B-A3B Q6_K (256 tokens, greedy, texto de T1.34, 3 vueltas en una sesion, calentamiento descartado)

| config | nodos | red | por vuelta (tok/s) | n | media | rango | vs MELINA sola | vs mejor sola |
|---|---|---|---|---|---|---|---|---|
| S-MEL | MELINA sola | ninguna | 5.20, 5.20, 4.90 | 3 | 5.10 | 4.90-5.20 | - | 0.45x |
| S-SRV | servidor solo (VM de centro de datos, IP publica) | ninguna | 12.00, 11.10, 10.90 | 3 | 11.33 | 10.90-12.00 | 2.22x | 1.00x |
| R-MEL | PC + MELINA | Wi-Fi de casa (LAN) | 6.53, 6.60, 6.49 | 3 | 6.54 | 6.49-6.60 | 1.28x | 0.58x |
| R-SRV | PC + servidor | internet por relay (RTT PC-servidor 64 ms) | 6.38, 6.25, 6.19 | 3 | 6.27 | 6.19-6.38 | 1.23x | 0.55x |
| R3 | PC + MELINA + servidor | LAN + internet por relay (RTT 64 ms) | 4.71, 4.74, 4.77 | 3 | 4.74 | 4.71-4.77 | 0.93x | 0.42x |

| config | N maquinas | tok/s (media) | RAM sumada (GB) | modelo (GB) | RAM / modelo |
|---|---|---|---|---|---|
| S-MEL | 1 | 5.10 | 16.0 | 25.1 | 0.64 |
| S-SRV | 1 | 11.33 | 16.0 | 25.1 | 0.64 |
| R-MEL | 2 | 6.54 | 31.9 | 25.1 | 1.27 |
| R-SRV | 2 | 6.27 | 31.9 | 25.1 | 1.27 |
| R3 | 3 | 4.74 | 47.9 | 25.1 | 1.91 |

### Prediccion de Opus y nulo (nulo = igual a la mejor maquina sola de esa noche = 11.33 tok/s)

| config | medido (media) | rango medido | prediccion | rango predicho | error pred. (%) | error nulo (%) | dentro del rango | pred. le gana al nulo |
|---|---|---|---|---|---|---|---|---|
| R-SRV | 6.27 | 6.19-6.38 | 5.0 | - | 20.2 | 80.8 | - | si |
| S-SRV | 11.33 | 10.90-12.00 | 6.0 | 5.0-7.0 | 47.1 | 0.0 | no | no |

Para las solas el nulo es la mejor sola de la noche (si es ella misma, error 0 y no valida nada); el nulo es el que cuenta para las repartidas.
