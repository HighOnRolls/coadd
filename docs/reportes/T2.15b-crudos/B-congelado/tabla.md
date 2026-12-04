# Ensayo fase 2 (generado por scripts/fase2/ensayo-fase2.py tabla)

> ENSAYO EN SECO (Qwen3-0.6B, todo en la PC): las cifras no validan nada, solo prueban el conductor.

## (a) Respuestas seguidas

| respuestas sin error | tok/s mediana | min | max | mayor silencio (ms) | igual a la 1.a |
|---|---|---|---|---|---|
| 1/1 | 19.45 | 19.45 | 19.45 | 81 | 1/1 |

Prediccion: 3.0 tok/s [2.0-4.5] y 20/20 sin error. Mediana dentro del rango: NO.

## (c) Servidor congelado 60 s

| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |
|---|---|---|---|---|---|
| 1 | 200 | 13.7 | 200 | 200, 0, 1 | 1 |
| 2 | 200 | 11.3 | 200 | 200, 0, 1 | 1 |
| 3 | 200 | 11.0 | 200 | 200, 0, 1 | 1 |

Pausa media medida: 12.0 s.

| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [12.0-30.0] |
|---|---|---|---|
| modelo de Opus | 18.0 | 6.0 | si |
| nulo (arranque en frio de servir) | sin medir (correr la parte `nulo`) | | |

Conclusion: falta el nulo.

## (d) RAM maxima por maquina (RAM usada de toda la maquina, MB, 1 muestra/s)

| maquina | minima (base) | maxima | muestras |
|---|---|---|---|
| PC | 5262 | 6324 | 243 |
| servidor | 5262 | 6324 | 243 |
| MELINA | no se mide (nadie la maneja ese dia) | | |
