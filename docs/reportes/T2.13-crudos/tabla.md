# T2.13 - Variacion entre sesiones (generado por scripts/validar-t213.py)

Valor por sesion = media de las 3 vueltas (tok/s, greedy, 128 tokens gpt-oss / 256 Q6, calentamiento descartado). T1.39, T2.9 y la media de Q6 R3 de T2.11 (hora de estabilidad) salen de sus reportes, no se recalculan aqui. Rango % = (max - min) / media. Estadistica de 'media de medias' y de la prediccion: solo T2.10, T2.11 y T2.13 (misma configuracion). DEI sola y llama-server de Q6 S-MEL dan 1 decimal (resolucion +-0,05).

## Tok/s por numero principal

| numero | T1.39 | T2.9 | T2.10 | T2.11 | T2.13 | n (T2.10/T2.11/T2.13) | media de medias | rango entre sesiones (% de la media) | <= 12 % | rango % con todas |
|---|---|---|---|---|---|---|---|---|---|---|
| gpt-oss MELINA sola | 1.20 | - | 1.27 | 1.21 | 1.17 | 3 | 1.22 | 8.2 | si | 8.2 |
| gpt-oss R3 (PC 0-6 + srv 7-20 + MEL 21-35; T1.39: R5 sin servidor) | 1.80 | - | 2.74 | 2.73 | 2.78 | 3 | 2.75 | 1.8 | si | 38.9 |
| Q6 MELINA sola | 4.90 | - | 5.10 | - | 4.67 | 2 | 4.88 | 8.9 | si | 8.9 |
| Q6 R-MEL (PC 0-17 + MEL 18-47) | 6.49 | - | 6.54 | - | 6.62 | 2 | 6.58 | 1.1 | si | 1.9 |
| Q6 R3 (PC 0-17 + MEL 18-35 + srv 36-47) | - | 4.73 | 4.74 | 4.72 | 4.80 | 3 | 4.75 | 1.6 | si | 1.6 |

## Ventaja (repartido / MELINA sola de la misma sesion)

| razon | T1.39 | T2.9 | T2.10 | T2.11 | T2.13 | n (T2.10/T2.11/T2.13) | media de medias | rango entre sesiones (% de la media) | <= 12 % | rango % con todas |
|---|---|---|---|---|---|---|---|---|---|---|
| gpt-oss R3 / MELINA sola | 1.50 | - | 2.16 | 2.25 | 2.37 | 3 | 2.26 | 9.5 | si | 42.3 |
| Q6 R-MEL / MELINA sola | 1.32 | - | 1.28 | - | 1.42 | 2 | 1.35 | 10.0 | si | 10.0 |
| Q6 R3 / MELINA sola | - | - | 0.93 | - | 1.03 | 2 | 0.98 | 10.0 | si | 10.0 |

## Prediccion de Opus y modelo nulo

Prediccion 1: variacion entre sesiones <= 12 % en cada numero. Nulo: 'sin variacion' (0 %); solo dice que se cumple o no, no valida nada mas que estabilidad.
- Numeros sobre 12 %: ninguno.

Prediccion 2: la ventaja varia menos que los tok/s absolutos del repartido. Nulo: 'varian igual' (cociente de rangos = 1).

| razon | rango % de la ventaja | rango % del repartido | rango % de la sola | la ventaja varia menos que ambos |
|---|---|---|---|---|
| gpt-oss R3 / MELINA sola | 9.5 | 1.8 | 8.2 | no |
| Q6 R-MEL / MELINA sola | 10.0 | 1.1 | 8.9 | no |
| Q6 R3 / MELINA sola | 10.0 | 1.6 | 8.9 | no |

Con n = 3 por sesion y 3 sesiones, un rango no distingue ruido de deriva del equipo; que la ventaja varie menos que ambos solo apoya la idea de que las dos cambian juntas si el sentido coincide (ver columnas por sesion).
