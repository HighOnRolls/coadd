# T1.23 - validacion (generado por scripts/validar-t123.py)

Error = (estimacion - medido) / medido. 'Gana al nulo' compara el error absoluto del modelo con el del mejor de los dos nulos.

| caso | rango | magnitud | predicho | medido | error modelo | nulo A sin arranque | error A | nulo B igual que T1.20 | error B | gana al mejor nulo |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | primeros 128 | coordinador PC 0-17 | 40.5 ms | 45.5 ms | -11.0 % | 40.5 | -11.0 % | 58.9 | +29.3 % | NO |
| 1 | primeros 128 | nodo MELINA 18-47 (mmap) | 84.3 ms | 105.9 ms | -20.4 % | 84.3 | -20.4 % | 120.8 | +14.0 % | NO |
| 1 | primeros 128 | reparto Wi-Fi | 7.14 tok/s | 6.12 tok/s | +16.7 % | 7.14 | +16.7 % | 5.14 | -16.1 % | NO |
| 1 | regimen (385-512) | coordinador PC 0-17 | 40.5 ms | 48.8 ms | -16.9 % | 40.5 | -16.9 % | 65.4 | +34.1 % | NO |
| 1 | regimen (385-512) | nodo MELINA 18-47 (mmap) | 84.3 ms | 85.0 ms | -0.8 % | 84.3 | -0.8 % | 74.3 | -12.6 % | NO |
| 1 | regimen (385-512) | reparto Wi-Fi | 7.14 tok/s | 6.98 tok/s | +2.4 % | 7.14 | +2.4 % | 6.46 | -7.5 % | NO |
| 2 | 257 completos | coordinador MELINA 0-29 (mmap) | 96.3 ms | 96.3 ms | -0.0 % | 71.5 | -25.7 % | 96.7 | +0.4 % | si |
| 2 | 257 completos | nodo PC 30-47 | 52.6 ms | 59.5 ms | -11.6 % | 52.6 | -11.6 % | 61.7 | +3.6 % | NO |
| 2 | 257 completos | reparto Wi-Fi | 6.10 tok/s | 6.08 tok/s | +0.2 % | 7.18 | +18.0 % | 5.76 | -5.3 % | si |
| 2 | ultimos 64 | coordinador MELINA 0-29 (mmap) | 73.2 ms | 78.1 ms | -6.3 % | 71.5 | -8.5 % | 78.4 | +0.4 % | NO |
| 2 | ultimos 64 | nodo PC 30-47 | 52.6 ms | 60.5 ms | -13.0 % | 52.6 | -13.0 % | 61.8 | +2.1 % | NO |
| 2 | ultimos 64 | reparto Wi-Fi | 7.09 tok/s | 6.75 tok/s | +5.1 % | 7.18 | +6.4 % | 6.44 | -4.6 % | NO |

## Corridas individuales (media de ms por token, tokens 1..N)

- caso 1, coordinador PC: 46.8, 47.0, 47.7; nodo MELINA: 91.0, 90.4, 90.8 ms; total tok/s: 6.74, 6.80, 6.75
- caso 2, coordinador MELINA: 96.4, 96.0, 96.4; nodo PC: 59.6, 59.5, 59.5 ms; total tok/s: 6.08, 6.10, 6.07

## Perfil por tramos de 128 tokens, caso 1 (ms por token)

| tramo | coordinador PC | nodo MELINA (mmap) |
|---|---|---|
| 1-128 | 45.5 | 105.9 |
| 129-256 | 45.8 | 85.4 |
| 257-384 | 48.6 | 86.7 |
| 385-512 | 48.8 | 85.0 |

## Arranque en el nodo con mmap (caso 1)

Exceso total sobre su regimen medido (85.0 ms, tokens 385-512), suma de los primeros 512 tokens: 3.10, 2.78, 2.97 s por corrida (media 2.95 s). Mismo calculo para el coordinador PC con precarga (control): -1.02, -0.93, -0.55 s.

## Caso 2: perfil por tramos (ms por token, coordinador MELINA)

| tramo | coordinador MELINA | nodo PC |
|---|---|---|
| 1-32 | 154.3 | 58.4 |
| 33-64 | 106.2 | 58.9 |
| 65-128 | 99.7 | 59.2 |
| 129-192 | 77.2 | 59.8 |
| 193-257 | 78.0 | 60.5 |

Exceso del coordinador MELINA sobre sus ultimos 64 tokens (78.1 ms): 4.65 s en 257 tokens.
