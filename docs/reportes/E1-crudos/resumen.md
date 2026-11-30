Capas medidas: [0, 3, 6, 9, 12, 15]. Permutacion verificada (max error relativo): 3.0e-07

## Energia singular acumulada del delta en rango r (media sobre capas y expertos)

| tipo | condicion | r=8 | 16 | 32 | 64 | 128 | r90 |
|---|---|---|---|---|---|---|---|
| gate | nulo | 7.4 % | 11.5 % | 17.7 % | 27.0 % | 41.1 % | 615 |
| gate | sin_alinear | 6.9 % | 11.0 % | 17.1 % | 26.5 % | 40.5 % | 618 |
| gate | alineado | 6.7 % | 10.7 % | 16.8 % | 26.1 % | 40.2 % | 619 |
| gate | alineado_refinado | 6.7 % | 10.7 % | 16.8 % | 26.1 % | 40.2 % | 619 |
| up | nulo | 4.3 % | 7.3 % | 12.4 % | 21.0 % | 35.1 % | 642 |
| up | sin_alinear | 4.2 % | 7.2 % | 12.3 % | 20.9 % | 35.0 % | 643 |
| up | alineado | 4.1 % | 7.0 % | 12.1 % | 20.7 % | 34.8 % | 644 |
| up | alineado_refinado | 4.1 % | 7.0 % | 12.1 % | 20.7 % | 34.8 % | 644 |
| down | nulo | 5.0 % | 8.3 % | 13.7 % | 22.5 % | 36.5 % | 635 |
| down | sin_alinear | 4.9 % | 8.2 % | 13.6 % | 22.4 % | 36.4 % | 636 |
| down | alineado | 4.9 % | 8.2 % | 13.5 % | 22.3 % | 36.3 % | 636 |
| down | alineado_refinado | 4.9 % | 8.2 % | 13.5 % | 22.3 % | 36.3 % | 636 |

## Ganancia del alineado (r=64, puntos porcentuales sobre sin alinear / sobre nulo)

| tipo | alineado - sin_alinear | alineado - nulo |
|---|---|---|
| gate | -0.4 | -0.9 |
| up | -0.2 | -0.3 |
| down | -0.1 | -0.2 |

## Compresion equivalente (por capa, 64 expertos, r = r90 alineado medio de cada tipo)

Original = 64 matrices completas; comprimido = 1 base + 64 deltas de rango r (factores U,V). f16 = 2 B/peso; Q4 aprox. = 0,5625 B/peso aplicado tambien a los factores (optimista: no se midio el efecto de cuantizar los factores).

| tipo | r90 | orig f16 (MB) | comprimido f16 (MB) | razon f16 | orig Q4 (MB) | comprimido Q4 (MB) | razon Q4 |
|---|---|---|---|---|---|---|---|
| gate | 619 | 268 | 248 | 0.92x | 75 | 70 | 0.92x |
| up | 644 | 268 | 257 | 0.96x | 75 | 72 | 0.96x |
| down | 636 | 268 | 254 | 0.95x | 75 | 72 | 0.95x |
| total | - | 805 | 759 | 0.94x | 226 | 214 | 0.94x |

(razon > 1 = ocupa mas que el original.)

## Calidad: error relativo de la salida del experto (512 activaciones N(0,1), 8 expertos por capa, alineado contra experto 0)

Capas con calidad: [0, 9, 15]. Escala N(0,1): supuesto, no hay activaciones reales en esta tarea.

| condicion | r=32 | 64 | 128 | 256 |
|---|---|---|---|---|
| nulo | 0.991 | 0.982 | 0.957 | 0.878 |
| sin_alinear | 0.991 | 0.981 | 0.956 | 0.875 |
| alineado | 0.990 | 0.980 | 0.954 | 0.873 |
