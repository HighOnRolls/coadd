# T1.24 - validacion cruzada del estimador v1 (generado por scripts/validar-t124.py)

Error = (estimado - medido) / medido. Nulo = estimador de `main`. 'gana' = |error v1| < |error nulo|.

## Constantes calibradas

| fuente | k global (ms/token) | k precarga | k mmap | efic PC | a coordinador mmap (ms) | a nodo mmap (ms) | efic por serie |
|---|---|---|---|---|---|---|---|
| T1.20 | 0.0031 | 0.0165 | -0.0171 | 0.8383 | 119.0 | nan | 0.838 |
| T1.23 | 0.0025 | 0.0079 | -0.0028 | 0.8677 | 91.6 | 57.3 | 0.855, 0.880 |
| T1.20 + T1.23 | 0.0028 | 0.0122 | -0.0085 | 0.8567 | 105.3 | 57.3 | 0.836, 0.857, 0.881 |

## k global


### calibrado con T1.20, validado con T1.23 (k global)

| rango | magnitud | predicho v1 | medido | error v1 | nulo (main) | error nulo | gana |
|---|---|---|---|---|---|---|---|
| caso 1, primeros 128 | coordinador PC 0-17 | 48.6 ms | 45.5 ms | +6.7 % | 40.5 | -11.0 % | si |
| caso 1, primeros 128 | nodo MELINA 18-47 (mmap) | 84.5 ms | 105.9 ms | -20.2 % | 84.3 | -20.4 % | si |
| caso 1, primeros 128 | reparto Wi-Fi | 6.75 tok/s | 6.12 tok/s | +10.2 % | 7.14 | +16.7 % | si |
| caso 1, regimen (385-512) | coordinador PC 0-17 | 49.7 ms | 48.8 ms | +2.0 % | 40.5 | -16.9 % | si |
| caso 1, regimen (385-512) | nodo MELINA 18-47 (mmap) | 85.7 ms | 85.0 ms | +0.8 % | 84.3 | -0.8 % | NO |
| caso 1, regimen (385-512) | reparto Wi-Fi | 6.64 tok/s | 6.98 tok/s | -4.8 % | 7.14 | +2.4 % | NO |
| caso 2, 257 completos | coordinador MELINA 0-29 (mmap) | 95.6 ms | 96.3 ms | -0.7 % | 96.3 | -0.0 % | NO |
| caso 2, 257 completos | nodo PC 30-47 | 63.2 ms | 59.5 ms | +6.2 % | 52.6 | -11.6 % | si |
| caso 2, 257 completos | reparto Wi-Fi | 5.75 tok/s | 6.08 tok/s | -5.5 % | 6.10 | +0.2 % | NO |
| caso 2, ultimos 64 | coordinador MELINA 0-29 (mmap) | 73.9 ms | 78.1 ms | -5.5 % | 73.2 | -6.3 % | si |
| caso 2, ultimos 64 | nodo PC 30-47 | 63.5 ms | 60.5 ms | +4.9 % | 52.6 | -13.0 % | si |
| caso 2, ultimos 64 | reparto Wi-Fi | 6.56 tok/s | 6.75 tok/s | -2.8 % | 7.09 | +5.1 % | si |

Error absoluto medio: v1 5.9 %, nulo 8.7 %; v1 gana en 8 de 12 filas.

### calibrado con T1.23, validado con T1.20 (k global)

| rango | magnitud | predicho v1 | medido | error v1 | nulo (main) | error nulo | gana |
|---|---|---|---|---|---|---|---|
| primeros 128 | coordinador MELINA 0-29 (mmap) | 105.4 ms | 120.8 ms | -12.7 % | 117.3 | -2.9 % | NO |
| primeros 128 | nodo PC 30-47 | 60.8 ms | 58.9 ms | +3.4 % | 52.6 | -10.6 % | si |
| primeros 128 | reparto Wi-Fi | 5.51 tok/s | 5.36 tok/s | +3.0 % | 5.40 | +0.9 % | NO |
| media 512 | coordinador MELINA 0-29 (mmap) | 81.4 ms | 86.2 ms | -5.6 % | 84.0 | -2.6 % | NO |
| media 512 | nodo PC 30-47 | 61.3 ms | 62.9 ms | -2.6 % | 52.6 | -16.4 % | si |
| media 512 | reparto Wi-Fi | 6.34 tok/s | 6.40 tok/s | -0.9 % | 6.59 | +3.0 % | si |
| regimen (385-512) | coordinador MELINA 0-29 (mmap) | 72.7 ms | 74.3 ms | -2.2 % | 71.5 | -3.7 % | si |
| regimen (385-512) | nodo PC 30-47 | 61.8 ms | 65.4 ms | -5.5 % | 52.6 | -19.6 % | si |
| regimen (385-512) | reparto Wi-Fi | 6.68 tok/s | 6.76 tok/s | -1.1 % | 7.18 | +6.3 % | si |

Error absoluto medio: v1 4.1 %, nulo 7.3 %; v1 gana en 6 de 9 filas.

## k por-regimen


### calibrado con T1.20, validado con T1.23 (k por-regimen)

| rango | magnitud | predicho v1 | medido | error v1 | nulo (main) | error nulo | gana |
|---|---|---|---|---|---|---|---|
| caso 1, primeros 128 | coordinador PC 0-17 | 44.9 ms | 45.5 ms | -1.3 % | 40.5 | -11.0 % | si |
| caso 1, primeros 128 | nodo MELINA 18-47 (mmap) | 83.2 ms | 105.9 ms | -21.4 % | 84.3 | -20.4 % | NO |
| caso 1, primeros 128 | reparto Wi-Fi | 6.98 tok/s | 6.12 tok/s | +14.0 % | 7.14 | +16.7 % | si |
| caso 1, regimen (385-512) | coordinador PC 0-17 | 51.3 ms | 48.8 ms | +5.1 % | 40.5 | -16.9 % | si |
| caso 1, regimen (385-512) | nodo MELINA 18-47 (mmap) | 76.7 ms | 85.0 ms | -9.8 % | 84.3 | -0.8 % | NO |
| caso 1, regimen (385-512) | reparto Wi-Fi | 6.99 tok/s | 6.98 tok/s | +0.2 % | 7.14 | +2.4 % | si |
| caso 2, 257 completos | coordinador MELINA 0-29 (mmap) | 93.0 ms | 96.3 ms | -3.4 % | 96.3 | -0.0 % | NO |
| caso 2, 257 completos | nodo PC 30-47 | 59.1 ms | 59.5 ms | -0.7 % | 52.6 | -11.6 % | si |
| caso 2, 257 completos | reparto Wi-Fi | 5.98 tok/s | 6.08 tok/s | -1.7 % | 6.10 | +0.2 % | NO |
| caso 2, ultimos 64 | coordinador MELINA 0-29 (mmap) | 69.3 ms | 78.1 ms | -11.3 % | 73.2 | -6.3 % | NO |
| caso 2, ultimos 64 | nodo PC 30-47 | 60.7 ms | 60.5 ms | +0.3 % | 52.6 | -13.0 % | si |
| caso 2, ultimos 64 | reparto Wi-Fi | 6.89 tok/s | 6.75 tok/s | +2.1 % | 7.09 | +5.1 % | si |

Error absoluto medio: v1 5.9 %, nulo 8.7 %; v1 gana en 7 de 12 filas.

### calibrado con T1.23, validado con T1.20 (k por-regimen)

| rango | magnitud | predicho v1 | medido | error v1 | nulo (main) | error nulo | gana |
|---|---|---|---|---|---|---|---|
| primeros 128 | coordinador MELINA 0-29 (mmap) | 105.0 ms | 120.8 ms | -13.0 % | 117.3 | -2.9 % | NO |
| primeros 128 | nodo PC 30-47 | 59.2 ms | 58.9 ms | +0.6 % | 52.6 | -10.6 % | si |
| primeros 128 | reparto Wi-Fi | 5.58 tok/s | 5.36 tok/s | +4.1 % | 5.40 | +0.9 % | NO |
| media 512 | coordinador MELINA 0-29 (mmap) | 80.0 ms | 86.2 ms | -7.2 % | 84.0 | -2.6 % | NO |
| media 512 | nodo PC 30-47 | 60.7 ms | 62.9 ms | -3.5 % | 52.6 | -16.4 % | si |
| media 512 | reparto Wi-Fi | 6.42 tok/s | 6.40 tok/s | +0.3 % | 6.59 | +3.0 % | si |
| regimen (385-512) | coordinador MELINA 0-29 (mmap) | 70.3 ms | 74.3 ms | -5.4 % | 71.5 | -3.7 % | NO |
| regimen (385-512) | nodo PC 30-47 | 62.3 ms | 65.4 ms | -4.9 % | 52.6 | -19.6 % | si |
| regimen (385-512) | reparto Wi-Fi | 6.77 tok/s | 6.76 tok/s | +0.3 % | 7.18 | +6.3 % | si |

Error absoluto medio: v1 4.4 %, nulo 7.3 %; v1 gana en 5 de 9 filas.

## Resumen

| validacion | error abs. medio v1 | error abs. medio nulo | filas donde gana v1 |
|---|---|---|---|
| calibrado con T1.20, validado con T1.23 (k global) | 5.9 % | 8.7 % | 8 de 12 |
| calibrado con T1.23, validado con T1.20 (k global) | 4.1 % | 7.3 % | 6 de 9 |
| calibrado con T1.20, validado con T1.23 (k por-regimen) | 5.9 % | 8.7 % | 7 de 12 |
| calibrado con T1.23, validado con T1.20 (k por-regimen) | 4.4 % | 7.3 % | 5 de 9 |

## Constantes finales (T1.20 + T1.23, para estimador.rs)

- k global = 0.00279 ms/token; k precarga = 0.01219; k mmap = -0.00849
- EFIC_CABE = 0.8567

## Medianas de regimen de la PC (t >= 200), fuente de EFIC_CABE

| serie | base de main (ms) | mediana medida (ms) | mediana de t | modelo base/EFIC + k*t (ms) |
|---|---|---|---|---|
| nodo PC 30-47 (512 tokens, T1.20) | 52.6465 | 64.03 | 356 | 62.45 |
| coordinador PC 0-17 (512 tokens, T1.23) | 40.5454 | 48.39 | 356 | 48.32 |
| nodo PC 30-47 (256 tokens, T1.23) | 52.6465 | 60.41 | 228 | 62.09 |
- arranque coordinador mmap: a = 105.29 ms (5.42 s); nodo mmap: a = 57.31 ms
