# T1.25 - validacion (generado por scripts/validar-t125.py)

Error = (estimacion - medido) / medido. Nulo = 6,98 tok/s en regimen y 6,12 en primeros 128 para los tres (T1.4c medido en T1.23 caso 1). Rango = minimo-maximo de las corridas.

| reparto | rango de tokens | predicho tok/s | medido tok/s (media) | rango corridas | corridas | error modelo | nulo | error nulo | gana al nulo |
|---|---|---|---|---|---|---|---|---|---|
| R1 DESKTOP- 0-15 / 16-47 | regimen | 6.69 | 7.04 | 7.02-7.06 | 3 | -5.1 % | 6.98 | -0.9 % | NO |
| R2 DESKTOP- 0-9 / 10-47 | regimen | 6.01 | 7.07 | 6.96-7.13 | 3 | -14.9 % | 6.98 | -1.3 % | NO |
| R3 MELINA 0-43 / 44-47 | regimen | 4.82 | 6.74 | 6.49-6.93 | 3 | -28.4 % | 6.98 | +3.5 % | NO |
| R1 DESKTOP- 0-15 / 16-47 | primeros128 | 5.94 | 5.98 | 5.94-6.04 | 3 | -0.8 % | 6.12 | +2.3 % | si |
| R2 DESKTOP- 0-9 / 10-47 | primeros128 | 6.09 | 5.25 | 5.21-5.29 | 3 | +15.9 % | 6.12 | +16.5 % | si |
| R3 MELINA 0-43 / 44-47 | primeros128 | 4.88 | 3.25 | 3.18-3.34 | 3 | +49.9 % | 6.12 | +88.2 % | si |

## Orden de los repartos (de mayor a menor tok/s)

| rango | orden predicho | orden medido | coinciden | menor distancia entre medidos vs. mayor rango de corridas |
|---|---|---|---|---|
| regimen | R1 > R2 > R3 | R2 > R1 > R3 | NO | 0.02 vs 0.44 tok/s (NO separa) |
| primeros128 | R2 > R1 > R3 | R1 > R2 > R3 | NO | 0.73 vs 0.16 tok/s (separa) |

## Por maquina (ms por token, media de las corridas)

| reparto | rango | coordinador predicho | coordinador medido | nodo predicho | nodo medido |
|---|---|---|---|---|---|
| R1 | regimen | 43.3 | 43.4 | 91.1 | 90.3 |
| R1 | primeros128 | 43.3 | 39.5 | 91.1 | 116.1 |
| R2 | regimen | 27.5 | 27.2 | 123.7 | 104.9 |
| R2 | primeros128 | 27.5 | 24.8 | 123.7 | 158.4 |
| R3 | regimen | 166.3 | 111.0 | 25.9 | 24.2 |
| R3 | primeros128 | 166.3 | 239.8 | 25.9 | 23.0 |

(El `ms_primero`/`ms_segundo` predicho es el de regimen; en primeros 128 el medido incluye el arranque.)

## Corridas individuales (tok/s por corrida)

- R1: regimen 7.06, 7.02, 7.05; primeros 128 5.97, 6.04, 5.94
- R2: regimen 6.96, 7.12, 7.13; primeros 128 5.21, 5.26, 5.29
- R3: regimen 6.82, 6.49, 6.93; primeros 128 3.18, 3.34, 3.24
