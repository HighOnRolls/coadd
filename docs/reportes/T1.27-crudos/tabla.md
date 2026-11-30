
### Tanda 1 (1 vuelta; control n=2)

| variante | tok/s (muestras) | mediana | vs control % |
|---|---|---|---|
| TIEMPOS_1 | 4.115 | 4.115 | -4.8 |
| MMAP_auto | 4.149 | 4.149 | -4.0 |
| LOTE_2048 | 4.334 | 4.334 | +0.2 |
| FA_off | 4.546 | 4.546 | +5.1 |
| control | 4.306, 4.342 | 4.324 | +0.0 |
| FA_on | 4.380 | 4.380 | +1.3 |
| NOPERF_1 | 4.245 | 4.245 | -1.8 |
| NOOPOFF_1 | 4.361 | 4.361 | +0.8 |

### Tanda 5: confirmacion FA off

| variante | tok/s (muestras) | mediana | vs control % |
|---|---|---|---|
| control | 4.199, 4.226, 4.034, 4.107 | 4.153 | +0.0 |
| FA_off | 4.640, 4.468, 4.374, 4.401 | 4.435 | +6.8 |

### llama-bench: modos de carga y ngl (Q6, sin la 1a muestra)

| corrida | mediana tok/s |
|---|---|
| exp2/01-auto-A | 4.982 |
| exp2/02-mmap-A | 4.836 |
| exp2/03-dio-A | 3.583 |
| exp2/04-repack0-A | 5.123 |
| exp2/05-lazyoff-A | 4.943 |
| exp2/06-auto2-A | 4.741 |
| exp4/01-ngl0-A | 5.296 |
| exp4/02-def-A | 5.263 |
| exp4/03-ngl0b-A | 5.069 |
| exp4/04-defb-A | 5.363 |
