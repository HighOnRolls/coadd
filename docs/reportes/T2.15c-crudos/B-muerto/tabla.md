# Ensayo fase 2 (generado por scripts/fase2/ensayo-fase2.py tabla)

> ENSAYO EN SECO (Qwen3-0.6B, todo en la PC): las cifras no validan nada, solo prueban el conductor.

## (a) Respuestas seguidas

| respuestas sin error | tok/s mediana | min | max | mayor silencio (ms) | igual a la 1.a |
|---|---|---|---|---|---|
| 1/1 | 19.75 | 19.75 | 19.75 | 70 | 1/1 |

Prediccion: 3.0 tok/s [2.0-4.5] y 20/20 sin error. Mediana dentro del rango: NO.

## (b) Proceso muerto del servidor

| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |
|---|---|---|---|---|---|
| 1 | 200 | 3.6 | 200 | 200, 0, 1 | 1 |
| 2 | 200 | 1.5 | 200 | 200, 0, 1 | 1 |
| 3 | 200 | 1.4 | 200 | 200, 0, 0 | 1 |

Pausa media medida: 2.2 s.

| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [3.0-20.0] |
|---|---|---|---|
| modelo de Opus | 8.0 | 5.8 | NO |
| nulo (arranque en frio de servir) | sin medir (correr la parte `nulo`) | | |

Conclusion: falta el nulo.

## (d) RAM maxima por maquina (RAM usada de toda la maquina, MB, 1 muestra/s)

| maquina | minima (base) | maxima | muestras |
|---|---|---|---|
| PC | 5393 | 6309 | 198 |
| servidor | 5393 | 6309 | 198 |
| MELINA | no se mide (nadie la maneja ese dia) | | |
