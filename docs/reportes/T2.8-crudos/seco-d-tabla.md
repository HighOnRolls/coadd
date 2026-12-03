# Ensayo fase 2 (generado por scripts/fase2/ensayo-fase2.py tabla)

> ENSAYO EN SECO (Qwen3-0.6B, todo en la PC): las cifras no validan nada, solo prueban el conductor.

## (a) Respuestas seguidas

| respuestas sin error | tok/s mediana | min | max | mayor silencio (ms) | igual a la 1.a |
|---|---|---|---|---|---|
| 1/1 | 19.84 | 19.84 | 19.84 | 80 | 1/1 |

Prediccion: 3.0 tok/s [2.0-4.5] y 20/20 sin error. Mediana dentro del rango: NO.

## (c) Servidor congelado 60 s

| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |
|---|---|---|---|---|---|
| 1 | 200 | 11.0 | 200 | 200, 0, 1 | 1 |

Pausa media medida: 11.0 s.

| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [12.0-30.0] |
|---|---|---|---|
| modelo de Opus | 18.0 | 7.0 | NO |
| nulo (arranque en frio de servir) | sin medir (correr la parte `nulo`) | | |

Conclusion: falta el nulo.

## (d) RAM maxima por maquina (RAM usada de toda la maquina, MB, 1 muestra/s)

| maquina | minima (base) | maxima | muestras |
|---|---|---|---|
| PC | 6095 | 7397 | 98 |
| servidor | 6095 | 7397 | 98 |
| MELINA | no se mide (nadie la maneja ese dia) | | |
