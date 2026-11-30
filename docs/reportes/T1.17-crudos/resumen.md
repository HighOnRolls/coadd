# T1.17 — resumen de crudos sueltos

Generado por `scripts/resumir-t117.py`. No se editan a mano.

## T1.10 — internet real (t110, por el hotspot)

| grupo | corrida | tok/s | fuente | borrador | aceptados | aceptacion |
|---|---|---:|---|---:|---:|---:|
| internet-d | rep-1.out.txt | 4.04 | json | — | — | — |
| internet-d | rep-2.out.txt | 4.02 | json | — | — | — |
| internet-d | rep-3.out.txt | 4.16 | json | — | — | — |

Medianas por grupo:

| grupo | corridas | mediana tok/s | aceptacion agregada |
|---|---:|---:|---:|
| internet-d | 3 | 4.04 | — |

## T1.10 — cable directo (t110)

| grupo | corrida | tok/s | fuente | borrador | aceptados | aceptacion |
|---|---|---:|---|---:|---:|---:|
| cable-d | rep-1.out.txt | 5.63 | json | — | — | — |
| cable-d | rep-2.out.txt | 5.56 | json | — | — | — |
| cable-d | rep-3.out.txt | 5.60 | json | — | — | — |

Medianas por grupo:

| grupo | corridas | mediana tok/s | aceptacion agregada |
|---|---:|---:|---:|
| cable-d | 3 | 5.60 | — |

## T2.0 especulacion, sondeo (t20s)

Variantes: base, borr3, borr6, ngram. Aceptacion desde timings del servidor.

| grupo | corrida | tok/s | fuente | borrador | aceptados | aceptacion |
|---|---|---:|---|---:|---:|---:|
| base | base-p0.json | 8.30 | json | — | — | — |
| base | base-p1.json | 6.03 | json | — | — | — |
| base | base-p2.json | 7.26 | json | — | — | — |
| borr3 | borr3-p0.json | 6.18 | json | 263 | 111 | 42.2% |
| borr3 | borr3-p1.json | 4.32 | json | 204 | 130 | 63.7% |
| borr3 | borr3-p2.json | 5.30 | json | 234 | 120 | 51.3% |
| borr6 | borr6-p0.json | 4.42 | json | 458 | 121 | 26.4% |
| borr6 | borr6-p1.json | 4.10 | json | 303 | 147 | 48.5% |
| borr6 | borr6-p2.json | 4.64 | json | 365 | 138 | 37.8% |
| ngram | ngram-p0.json | 8.99 | json | — | — | — |
| ngram | ngram-p1.json | 6.26 | json | — | — | — |
| ngram | ngram-p2.json | 6.69 | json | — | — | — |

Medianas por grupo:

| grupo | corridas | mediana tok/s | aceptacion agregada |
|---|---:|---:|---:|
| base | 3 | 7.26 | — |
| borr3 | 3 | 5.30 | 51.5% |
| borr6 | 3 | 4.42 | 36.1% |
| ngram | 3 | 6.69 | — |

## T2.0 especulacion, medicion (t20m)

| grupo | corrida | tok/s | fuente | borrador | aceptados | aceptacion |
|---|---|---:|---|---:|---:|---:|
| base | base-p0.json | 4.60 | json | — | — | — |
| base | base-p1.json | 3.23 | json | — | — | — |
| base | base-p2.json | 3.49 | json | — | — | — |
| dflash | dflash-p0.json | 4.04 | json | 294 | 100 | 34.0% |
| dflash | dflash-p1.json | 3.59 | json | 167 | 143 | 85.6% |
| dflash | dflash-p2.json | 3.18 | json | 256 | 113 | 44.1% |
| mtp | mtp-p0.json | 4.94 | json | 258 | 112 | 43.4% |
| mtp | mtp-p1.json | 3.57 | json | 170 | 142 | 83.5% |
| mtp | mtp-p2.json | 3.86 | json | 217 | 126 | 58.1% |

Medianas por grupo:

| grupo | corridas | mediana tok/s | aceptacion agregada |
|---|---:|---:|---:|
| base | 3 | 3.49 | — |
| dflash | 3 | 3.59 | 49.7% |
| mtp | 3 | 3.86 | 58.9% |

## InferSSD s1

| grupo | corrida | tok/s | fuente | borrador | aceptados | aceptacion |
|---|---|---:|---|---:|---:|---:|
| B1 | B1-r1.json | 4.93 | json | — | — | — |
| B1 | B1-r2.json | 6.21 | json | — | — | — |
| B2 | B2-r1.json | 4.93 | json | — | — | — |
| B2 | B2-r2.json | 6.24 | json | — | — | — |
| llama-bench | n_gen=0 n_prompt=64 | 9.37 | llama-bench avg_ts | — | — | — |
| llama-bench | n_gen=128 n_prompt=0 | 5.10 | llama-bench avg_ts | — | — | — |

Medianas por grupo:

| grupo | corridas | mediana tok/s | aceptacion agregada |
|---|---:|---:|---:|
| B1 | 2 | 5.57 | — |
| B2 | 2 | 5.59 | — |
| llama-bench | 2 | 7.24 | — |

## InferSSD s1b

| grupo | corrida | tok/s | fuente | borrador | aceptados | aceptacion |
|---|---|---:|---|---:|---:|---:|
| B1 | B1-r1.json | 5.04 | json | — | — | — |
| B1 | B1-r2.json | 6.67 | json | — | — | — |
| B2 | B2-r1.json | 5.08 | json | — | — | — |
| B2 | B2-r2.json | 6.29 | json | — | — | — |
| C1 | C1-r1.json | 5.58 | json | — | — | — |
| C1 | C1-r2.json | 5.94 | json | — | — | — |
| C2 | C2-r1.json | 5.44 | json | — | — | — |
| C2 | C2-r2.json | 5.75 | json | — | — | — |
| D1 | D1-r1.json | 5.07 | json | — | — | — |
| D1 | D1-r2.json | 5.13 | json | — | — | — |
| D2 | D2-r1.json | 5.23 | json | — | — | — |
| D2 | D2-r2.json | 5.31 | json | — | — | — |

Medianas por grupo:

| grupo | corridas | mediana tok/s | aceptacion agregada |
|---|---:|---:|---:|
| B1 | 2 | 5.85 | — |
| B2 | 2 | 5.69 | — |
| C1 | 2 | 5.76 | — |
| C2 | 2 | 5.60 | — |
| D1 | 2 | 5.10 | — |
| D2 | 2 | 5.27 | — |
