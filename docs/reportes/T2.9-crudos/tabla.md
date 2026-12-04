# Ensayo fase 2 (generado por scripts/fase2/ensayo-fase2.py tabla)

## (a) Respuestas seguidas

| respuestas sin error | tok/s mediana | min | max | mayor silencio (ms) | igual a la 1.a |
|---|---|---|---|---|---|
| 20/20 | 4.73 | 3.58 | 4.77 | 1119 | 20/20 |

Prediccion: 3.0 tok/s [2.0-4.5] y 20/20 sin error. Mediana dentro del rango: NO.

## (b) Proceso muerto del servidor

| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |
|---|---|---|---|---|---|
| 1 | 200 | 13.9 | 503 | 200, 0, 0 | 1 |
| 2 | 200 | 1.1 | 200 | 200, 0, 1 | 0 |
| 3 | 200 | 12.9 | 200 | 200, 0, 0 | 1 |

Pausa media medida: 9.3 s.

| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [3.0-20.0] |
|---|---|---|---|
| modelo de Opus | 8.0 | 1.3 | si |
| nulo (arranque en frio de servir) | 7.6 | 1.7 | - |

Conclusion: el modelo le gana al nulo.

## (c) Servidor congelado 60 s

| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |
|---|---|---|---|---|---|
| 1 | 200 | 22.3 | 200 | 200, 0, 2 | 1 |
| 2 | 200 | 22.0 | 200 | 200, 0, 1 | 1 |
| 3 | 200 | 22.2 | 200 | 200, 0, 1 | 1 |

Pausa media medida: 22.2 s.

| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [12.0-30.0] |
|---|---|---|---|
| modelo de Opus | 18.0 | 4.2 | si |
| nulo (arranque en frio de servir) | 7.6 | 14.6 | - |

Conclusion: el modelo le gana al nulo.

## (d) RAM maxima por maquina (RAM usada de toda la maquina, MB, 1 muestra/s)

| maquina | minima (base) | maxima | muestras |
|---|---|---|---|
| PC | 6974 | 14180 | 2293 |
| servidor | 537 | 750 | 2565 |
| MELINA | no se mide (nadie la maneja ese dia) | | |
