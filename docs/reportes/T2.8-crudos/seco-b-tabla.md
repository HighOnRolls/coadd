# Ensayo fase 2 (generado por scripts/fase2/ensayo-fase2.py tabla)

> ENSAYO EN SECO (Qwen3-0.6B, todo en la PC): las cifras no validan nada, solo prueban el conductor.

## (a) Respuestas seguidas

| respuestas sin error | tok/s mediana | min | max | mayor silencio (ms) | igual a la 1.a |
|---|---|---|---|---|---|
| 3/3 | 19.78 | 19.78 | 19.83 | 78 | 3/3 |

Prediccion: 3.0 tok/s [2.0-4.5] y 20/20 sin error. Mediana dentro del rango: NO.

## (b) Proceso muerto del servidor

| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |
|---|---|---|---|---|---|
| 1 | 200 | 1.5 | 200 | 200, 0, 1 | 1 |

Pausa media medida: 1.5 s.

| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [3.0-20.0] |
|---|---|---|---|
| modelo de Opus | 8.0 | 6.5 | NO |
| nulo (arranque en frio de servir) | 12.2 | 10.7 | - |

Conclusion: el modelo le gana al nulo.

## (c) Servidor congelado 60 s

| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |
|---|---|---|---|---|---|
| 1 | 200 | 0.1 | 200 | 200, 0, 0 | 0 |

Pausa media medida: 0.1 s.

| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [12.0-30.0] |
|---|---|---|---|
| modelo de Opus | 18.0 | 17.9 | NO |
| nulo (arranque en frio de servir) | 12.2 | 12.1 | - |

Conclusion: EL MODELO NO LE GANA AL NULO: pasar el rango no cuenta como validacion.

## (d) RAM maxima por maquina (RAM usada de toda la maquina, MB, 1 muestra/s)

| maquina | minima (base) | maxima | muestras |
|---|---|---|---|
| PC | 6173 | 7273 | 246 |
| servidor | 6173 | 7273 | 246 |
| MELINA | no se mide (nadie la maneja ese dia) | | |
