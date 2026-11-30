# T1.24b - validacion cruzada con eficiencia por equipo (generado por scripts/validar-t124b.py)

Error = (estimado - medido) / medido. Nulo = estimador de `main` (T1.24, constantes globales). 'gana' = |error v1b| < |error nulo|.

## Constantes calibradas

| fuente | k (ms/token) | efic PC | efic MELINA | efic MELINA por serie | a coord mmap (ms) | a nodo mmap (ms) |
|---|---|---|---|---|---|---|
| T1.20 | 0.00308 | 0.8383 | 0.9437 | 0.944 | 119.0 | nan |
| T1.23 | 0.00254 | 0.8677 | 0.9417 | 0.972, 0.911 | 91.6 | 57.3 |
| T1.20 + T1.23 | 0.00279 | 0.8567 | 0.9419 | 0.942, 0.973, 0.914 | 105.3 | 57.3 |

### calibrado con T1.20, validado con T1.23

| rango | magnitud | predicho v1b | medido | error v1b | nulo (main T1.24) | error nulo | gana |
|---|---|---|---|---|---|---|---|
| caso 1, primeros 128 | coordinador PC 0-17 | 48.6 ms | 45.5 ms | +6.7 % | 47.5 | +4.3 % | NO |
| caso 1, primeros 128 | nodo MELINA 18-47 (mmap) | 85.1 ms | 105.9 ms | -19.7 % | 105.6 | -0.3 % | NO |
| caso 1, primeros 128 | reparto Wi-Fi | 6.72 tok/s | 6.12 tok/s | +9.8 % | 5.95 | -2.9 % | NO |
| caso 1, regimen (385-512) | coordinador PC 0-17 | 49.7 ms | 48.8 ms | +2.0 % | 48.6 | -0.4 % | NO |
| caso 1, regimen (385-512) | nodo MELINA 18-47 (mmap) | 86.3 ms | 85.0 ms | +1.5 % | 85.6 | +0.7 % | NO |
| caso 1, regimen (385-512) | reparto Wi-Fi | 6.62 tok/s | 6.98 tok/s | -5.2 % | 6.70 | -4.0 % | NO |
| caso 2, 257 completos | coordinador MELINA 0-29 (mmap) | 96.1 ms | 96.3 ms | -0.2 % | 92.8 | -3.6 % | si |
| caso 2, 257 completos | nodo PC 30-47 | 63.2 ms | 59.5 ms | +6.2 % | 61.8 | +3.8 % | NO |
| caso 2, 257 completos | reparto Wi-Fi | 5.74 tok/s | 6.08 tok/s | -5.7 % | 5.89 | -3.2 % | NO |
| caso 2, ultimos 64 | coordinador MELINA 0-29 (mmap) | 74.3 ms | 78.1 ms | -4.9 % | 73.6 | -5.8 % | si |
| caso 2, ultimos 64 | nodo PC 30-47 | 63.5 ms | 60.5 ms | +4.9 % | 62.1 | +2.6 % | NO |
| caso 2, ultimos 64 | reparto Wi-Fi | 6.54 tok/s | 6.75 tok/s | -3.1 % | 6.63 | -1.7 % | NO |

Error absoluto medio: v1b 5.8 %, nulo 2.8 %; v1b gana en 2 de 12 filas.

### calibrado con T1.23, validado con T1.20

| rango | magnitud | predicho v1b | medido | error v1b | nulo (main T1.24) | error nulo | gana |
|---|---|---|---|---|---|---|---|
| primeros 128 | coordinador MELINA 0-29 (mmap) | 106.0 ms | 120.8 ms | -12.2 % | 110.4 | -8.5 % | NO |
| primeros 128 | nodo PC 30-47 | 60.8 ms | 58.9 ms | +3.4 % | 61.6 | +4.7 % | si |
| primeros 128 | reparto Wi-Fi | 5.50 tok/s | 5.36 tok/s | +2.6 % | 5.34 | -0.2 % | NO |
| media 512 | coordinador MELINA 0-29 (mmap) | 82.0 ms | 86.2 ms | -4.9 % | 82.8 | -4.0 % | NO |
| media 512 | nodo PC 30-47 | 61.3 ms | 62.9 ms | -2.6 % | 62.2 | -1.2 % | NO |
| media 512 | reparto Wi-Fi | 6.31 tok/s | 6.40 tok/s | -1.3 % | 6.25 | -2.3 % | si |
| regimen (385-512) | coordinador MELINA 0-29 (mmap) | 73.3 ms | 74.3 ms | -1.3 % | 72.8 | -2.0 % | si |
| regimen (385-512) | nodo PC 30-47 | 61.8 ms | 65.4 ms | -5.5 % | 62.7 | -4.2 % | NO |
| regimen (385-512) | reparto Wi-Fi | 6.66 tok/s | 6.76 tok/s | -1.5 % | 6.64 | -1.7 % | si |

Error absoluto medio: v1b 3.9 %, nulo 3.2 %; v1b gana en 4 de 9 filas.

## Resumen

| validacion | error abs. medio v1b | error abs. medio nulo | filas donde gana v1b |
|---|---|---|---|
| calibrado con T1.20, validado con T1.23 | 5.8 % | 2.8 % | 2 de 12 |
| calibrado con T1.23, validado con T1.20 | 3.9 % | 3.2 % | 4 de 9 |
| **las dos** | 5.0 % | 3.0 % | 6 de 21 |

## Constantes finales (T1.20 + T1.23, para los JSON de equipo)

- principal: eficiencia = 0.8567, factor_mmap no se informa (la PC nunca corrio con mmap)
- MELINA: eficiencia = 0.9419, factor_mmap = 1.0 (shortcut: MELINA nunca corrio un bloque que le quepa)
- k = 0.00279 ms/token (sin cambio en estimador.rs: 0.00279)
