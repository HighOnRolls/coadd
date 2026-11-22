# Análisis de ruteo — DESKTOP-3HOB43F

- Modelo sha256 `e8c15d00c56c` · llama.cpp `d81235049384`.
- 16 capas, k = 8, 64 expertos por capa (E salió de los datos o de `--expertos`). Semilla 20261121, 20 repeticiones en las bases barajadas.
- Tokens: prompt 1952, generado 768.
- Prompts: codigo-rust (318+128), datos (367+128), dialogo (299+128), matematica (359+128), prosa-en (303+128), prosa-es (306+128).
- Las secuencias no cruzan de un prompt a otro ni de una fase a otra. Los números de cada sección están separados por fase: `prompt` es texto natural y `generado` es la salida greedy del modelo.

## 1. Solapamiento entre tokens seguidos

### Fase prompt

Solapamiento medio |S(t) ∩ S(t−1)| (de 0 a k). Azar uniforme k²/E = 1.00. Base: barajado: cada token con uno al azar de otro prompt, misma fase.

| capa | observado | barajado | observado − barajado |
|---|---|---|---|
| **total** | 3.531 | 1.274 | +2.257 |
| 0 | 2.654 | 1.245 | +1.408 |
| 1 | 2.497 | 1.161 | +1.336 |
| 2 | 3.146 | 1.245 | +1.902 |
| 3 | 3.208 | 1.187 | +2.021 |
| 4 | 3.871 | 1.188 | +2.682 |
| 5 | 3.904 | 1.284 | +2.620 |
| 6 | 4.253 | 1.510 | +2.743 |
| 7 | 4.070 | 1.338 | +2.732 |
| 8 | 4.012 | 1.281 | +2.731 |
| 9 | 3.681 | 1.249 | +2.432 |
| 10 | 3.288 | 1.258 | +2.030 |
| 11 | 3.893 | 1.342 | +2.551 |
| 12 | 3.573 | 1.241 | +2.333 |
| 13 | 3.523 | 1.201 | +2.321 |
| 14 | 3.443 | 1.319 | +2.124 |
| 15 | 3.478 | 1.338 | +2.140 |

### Fase generado

Solapamiento medio |S(t) ∩ S(t−1)| (de 0 a k). Azar uniforme k²/E = 1.00. Base: barajado: cada token con uno al azar de otro prompt, misma fase.

| capa | observado | barajado | observado − barajado |
|---|---|---|---|
| **total** | 3.496 | 1.173 | +2.322 |
| 0 | 2.530 | 1.078 | +1.452 |
| 1 | 2.510 | 1.044 | +1.466 |
| 2 | 3.238 | 1.172 | +2.066 |
| 3 | 3.256 | 1.177 | +2.079 |
| 4 | 4.085 | 1.096 | +2.989 |
| 5 | 4.077 | 1.260 | +2.817 |
| 6 | 4.244 | 1.356 | +2.888 |
| 7 | 4.056 | 1.298 | +2.759 |
| 8 | 3.969 | 1.265 | +2.703 |
| 9 | 3.756 | 1.225 | +2.531 |
| 10 | 3.240 | 1.127 | +2.114 |
| 11 | 3.507 | 1.214 | +2.292 |
| 12 | 3.407 | 1.118 | +2.289 |
| 13 | 3.499 | 1.042 | +2.457 |
| 14 | 3.304 | 1.216 | +2.089 |
| 15 | 3.255 | 1.085 | +2.170 |

## 2. Caché LRU por capa

### Fase prompt

Acierto medio de la caché LRU por capa (|S(t) ∩ caché| / k), observado / con los tokens barajados dentro del prompt. Caché vacía al empezar cada prompt.

| capa | C=8 | C=16 | C=24 | C=32 |
|---|---|---|---|---|
| **total** | 0.440 / 0.317 | 0.616 / 0.521 | 0.741 / 0.675 | 0.832 / 0.789 |
| 0 | 0.331 / 0.252 | 0.487 / 0.423 | 0.619 / 0.568 | 0.723 / 0.692 |
| 1 | 0.311 / 0.227 | 0.459 / 0.394 | 0.584 / 0.538 | 0.699 / 0.662 |
| 2 | 0.392 / 0.273 | 0.568 / 0.459 | 0.690 / 0.612 | 0.785 / 0.734 |
| 3 | 0.400 / 0.274 | 0.581 / 0.470 | 0.713 / 0.636 | 0.813 / 0.765 |
| 4 | 0.482 / 0.315 | 0.647 / 0.509 | 0.757 / 0.662 | 0.844 / 0.780 |
| 5 | 0.486 / 0.322 | 0.670 / 0.533 | 0.788 / 0.697 | 0.876 / 0.818 |
| 6 | 0.530 / 0.383 | 0.716 / 0.606 | 0.832 / 0.757 | 0.898 / 0.852 |
| 7 | 0.507 / 0.351 | 0.677 / 0.555 | 0.795 / 0.706 | 0.883 / 0.817 |
| 8 | 0.500 / 0.345 | 0.650 / 0.552 | 0.769 / 0.698 | 0.853 / 0.804 |
| 9 | 0.459 / 0.332 | 0.615 / 0.536 | 0.741 / 0.687 | 0.830 / 0.797 |
| 10 | 0.410 / 0.302 | 0.573 / 0.500 | 0.702 / 0.655 | 0.803 / 0.770 |
| 11 | 0.485 / 0.365 | 0.648 / 0.573 | 0.773 / 0.720 | 0.856 / 0.824 |
| 12 | 0.445 / 0.318 | 0.613 / 0.526 | 0.746 / 0.682 | 0.839 / 0.798 |
| 13 | 0.439 / 0.328 | 0.635 / 0.549 | 0.768 / 0.709 | 0.857 / 0.821 |
| 14 | 0.429 / 0.329 | 0.625 / 0.548 | 0.767 / 0.708 | 0.859 / 0.823 |
| 15 | 0.433 / 0.351 | 0.685 / 0.597 | 0.811 / 0.761 | 0.892 / 0.867 |

### Fase generado

Acierto medio de la caché LRU por capa (|S(t) ∩ caché| / k), observado / con los tokens barajados dentro del prompt. Caché vacía al empezar cada prompt.

| capa | C=8 | C=16 | C=24 | C=32 |
|---|---|---|---|---|
| **total** | 0.438 / 0.309 | 0.611 / 0.514 | 0.724 / 0.676 | 0.824 / 0.799 |
| 0 | 0.317 / 0.224 | 0.455 / 0.393 | 0.580 / 0.542 | 0.695 / 0.677 |
| 1 | 0.315 / 0.225 | 0.465 / 0.391 | 0.573 / 0.534 | 0.676 / 0.659 |
| 2 | 0.406 / 0.271 | 0.566 / 0.453 | 0.669 / 0.609 | 0.771 / 0.740 |
| 3 | 0.408 / 0.280 | 0.594 / 0.478 | 0.713 / 0.648 | 0.810 / 0.781 |
| 4 | 0.510 / 0.332 | 0.666 / 0.538 | 0.773 / 0.698 | 0.855 / 0.817 |
| 5 | 0.510 / 0.341 | 0.687 / 0.553 | 0.793 / 0.719 | 0.889 / 0.838 |
| 6 | 0.530 / 0.382 | 0.708 / 0.597 | 0.822 / 0.759 | 0.908 / 0.871 |
| 7 | 0.507 / 0.335 | 0.694 / 0.554 | 0.811 / 0.722 | 0.893 / 0.842 |
| 8 | 0.496 / 0.344 | 0.649 / 0.554 | 0.749 / 0.713 | 0.856 / 0.831 |
| 9 | 0.471 / 0.341 | 0.629 / 0.544 | 0.735 / 0.700 | 0.842 / 0.817 |
| 10 | 0.407 / 0.286 | 0.574 / 0.485 | 0.683 / 0.645 | 0.783 / 0.769 |
| 11 | 0.441 / 0.323 | 0.616 / 0.536 | 0.730 / 0.700 | 0.825 / 0.819 |
| 12 | 0.429 / 0.307 | 0.604 / 0.521 | 0.721 / 0.689 | 0.826 / 0.813 |
| 13 | 0.438 / 0.330 | 0.624 / 0.555 | 0.733 / 0.715 | 0.842 / 0.832 |
| 14 | 0.414 / 0.315 | 0.619 / 0.535 | 0.743 / 0.704 | 0.850 / 0.824 |
| 15 | 0.407 / 0.316 | 0.625 / 0.544 | 0.750 / 0.719 | 0.860 / 0.846 |

## 3. Popularidad

### Fase prompt

| métrica | media entre capas | rango entre capas |
|---|---|---|
| selecciones de los 8 más usados | 31.2 % | 27.3 – 36.0 % |
| selecciones de los 16 más usados | 49.1 % | 43.2 – 57.0 % |
| entropía normalizada (1 = uniforme) | 0.951 | 0.921 – 0.972 |
| máximo / medio | 3.61 | 2.95 – 4.24 |
| expertos nunca usados | 0.0 | 0 – 0 |

### Fase generado

| métrica | media entre capas | rango entre capas |
|---|---|---|
| selecciones de los 8 más usados | 28.8 % | 23.9 – 34.4 % |
| selecciones de los 16 más usados | 46.4 % | 39.4 – 53.8 % |
| entropía normalizada (1 = uniforme) | 0.957 | 0.931 – 0.981 |
| máximo / medio | 3.24 | 2.21 – 4.38 |
| expertos nunca usados | 0.1 | 0 – 2 |

## 4. Coactivación

### Fase prompt

Media entre capas. Los lift se calculan sobre los pares que aparecieron juntos al menos una vez.

| métrica | valor |
|---|---|
| pares con lift > 2 | 13.5 % |
| pares con lift < 0,5 | 38.6 % |
| pares posibles que nunca aparecieron juntos | 9.9 % |

10 pares de mayor lift entre todas las capas (con al menos 10 coapariciones; el JSON trae los 10 de cada capa):

| capa | par | coapariciones | lift |
|---|---|---|---|
| 15 | (15, 62) | 68 | 20.77 |
| 15 | (21, 55) | 69 | 15.31 |
| 6 | (56, 60) | 17 | 14.32 |
| 15 | (20, 55) | 68 | 14.12 |
| 15 | (25, 27) | 13 | 14.10 |
| 15 | (25, 51) | 16 | 13.99 |
| 12 | (7, 21) | 129 | 13.07 |
| 15 | (20, 21) | 55 | 12.98 |
| 11 | (0, 61) | 133 | 12.97 |
| 10 | (47, 53) | 141 | 12.65 |

### Fase generado

Media entre capas. Los lift se calculan sobre los pares que aparecieron juntos al menos una vez.

| métrica | valor |
|---|---|
| pares con lift > 2 | 15.8 % |
| pares con lift < 0,5 | 33.9 % |
| pares posibles que nunca aparecieron juntos | 20.3 % |

10 pares de mayor lift entre todas las capas (con al menos 10 coapariciones; el JSON trae los 10 de cada capa):

| capa | par | coapariciones | lift |
|---|---|---|---|
| 13 | (35, 48) | 22 | 13.24 |
| 15 | (20, 55) | 45 | 13.09 |
| 13 | (39, 48) | 14 | 12.53 |
| 14 | (43, 62) | 18 | 12.39 |
| 7 | (19, 52) | 32 | 12.36 |
| 12 | (7, 21) | 53 | 12.33 |
| 8 | (55, 63) | 33 | 12.03 |
| 6 | (7, 37) | 18 | 11.82 |
| 10 | (47, 53) | 56 | 11.75 |
| 10 | (0, 47) | 52 | 11.68 |

## 5. Predicción de la capa siguiente

### Fase prompt

Acierto = |predichos ∩ S(L+1)| / k, dejando un prompt afuera. Base: los k expertos mas populares de la capa siguiente.

| capa L → L+1 | predictor | más populares | predictor − base |
|---|---|---|---|
| **total** | 0.444 | 0.257 | +0.187 |
| 0 → 1 | 0.278 | 0.224 | +0.054 |
| 1 → 2 | 0.316 | 0.258 | +0.058 |
| 2 → 3 | 0.350 | 0.210 | +0.140 |
| 3 → 4 | 0.386 | 0.231 | +0.155 |
| 4 → 5 | 0.443 | 0.233 | +0.211 |
| 5 → 6 | 0.454 | 0.274 | +0.180 |
| 6 → 7 | 0.452 | 0.299 | +0.153 |
| 7 → 8 | 0.453 | 0.277 | +0.176 |
| 8 → 9 | 0.501 | 0.251 | +0.250 |
| 9 → 10 | 0.546 | 0.260 | +0.285 |
| 10 → 11 | 0.538 | 0.306 | +0.232 |
| 11 → 12 | 0.527 | 0.264 | +0.263 |
| 12 → 13 | 0.478 | 0.247 | +0.231 |
| 13 → 14 | 0.497 | 0.258 | +0.239 |
| 14 → 15 | 0.442 | 0.264 | +0.178 |

### Fase generado

Acierto = |predichos ∩ S(L+1)| / k, dejando un prompt afuera. Base: los k expertos mas populares de la capa siguiente.

| capa L → L+1 | predictor | más populares | predictor − base |
|---|---|---|---|
| **total** | 0.445 | 0.219 | +0.226 |
| 0 → 1 | 0.251 | 0.173 | +0.078 |
| 1 → 2 | 0.330 | 0.206 | +0.124 |
| 2 → 3 | 0.356 | 0.227 | +0.129 |
| 3 → 4 | 0.353 | 0.150 | +0.203 |
| 4 → 5 | 0.440 | 0.271 | +0.170 |
| 5 → 6 | 0.467 | 0.281 | +0.186 |
| 6 → 7 | 0.460 | 0.231 | +0.229 |
| 7 → 8 | 0.473 | 0.257 | +0.215 |
| 8 → 9 | 0.489 | 0.222 | +0.267 |
| 9 → 10 | 0.512 | 0.214 | +0.299 |
| 10 → 11 | 0.541 | 0.270 | +0.271 |
| 11 → 12 | 0.531 | 0.207 | +0.324 |
| 12 → 13 | 0.500 | 0.171 | +0.329 |
| 13 → 14 | 0.515 | 0.238 | +0.277 |
| 14 → 15 | 0.460 | 0.173 | +0.287 |

## 6. Concentración de pesos

### Fase prompt

Suma de los k pesos tal como vienen (OLMoE no renormaliza el top-k) y parte del total, renormalizado solo para el análisis, de los primeros 1, 2 y 4 expertos.

| capa | suma de los k pesos | primer experto | primeros 2 | primeros 4 |
|---|---|---|---|---|
| **total** | 0.420 | 23.9 % | 41.3 % | 67.2 % |
| 0 | 0.367 | 26.5 % | 44.3 % | 68.9 % |
| 1 | 0.309 | 24.7 % | 42.3 % | 67.1 % |
| 2 | 0.339 | 26.3 % | 43.7 % | 68.5 % |
| 3 | 0.350 | 23.9 % | 41.0 % | 66.7 % |
| 4 | 0.319 | 23.5 % | 40.6 % | 65.9 % |
| 5 | 0.319 | 22.3 % | 39.1 % | 64.7 % |
| 6 | 0.337 | 21.4 % | 38.3 % | 64.8 % |
| 7 | 0.357 | 21.4 % | 38.3 % | 64.9 % |
| 8 | 0.391 | 22.0 % | 39.4 % | 65.6 % |
| 9 | 0.423 | 21.7 % | 38.3 % | 64.8 % |
| 10 | 0.471 | 22.9 % | 40.3 % | 67.1 % |
| 11 | 0.502 | 23.2 % | 40.8 % | 67.5 % |
| 12 | 0.536 | 24.9 % | 42.5 % | 68.9 % |
| 13 | 0.554 | 25.9 % | 44.2 % | 70.5 % |
| 14 | 0.548 | 24.5 % | 42.3 % | 68.5 % |
| 15 | 0.605 | 26.5 % | 44.9 % | 70.3 % |

Fragilidad: parte del total (renormalizado) del 7.º y 8.º experto, sobre todos los pares token-capa.

| expertos | media | p50 | p95 | máximo | < 2 % | < 5 % | < 10 % |
|---|---|---|---|---|---|---|---|
| 7.º | 7.5 % | 7.6 % | 10.1 % | 13.1 % | 0.3 % | 7.3 % | 94.2 % |
| 8.º | 6.7 % | 6.8 % | 9.3 % | 11.7 % | 0.7 % | 14.6 % | 98.4 % |
| 7.º + 8.º | 14.3 % | 14.5 % | 19.2 % | 23.7 % | 0.1 % | 0.8 % | 9.8 % |

### Fase generado

Suma de los k pesos tal como vienen (OLMoE no renormaliza el top-k) y parte del total, renormalizado solo para el análisis, de los primeros 1, 2 y 4 expertos.

| capa | suma de los k pesos | primer experto | primeros 2 | primeros 4 |
|---|---|---|---|---|
| **total** | 0.402 | 23.2 % | 40.4 % | 66.3 % |
| 0 | 0.348 | 25.4 % | 43.4 % | 68.2 % |
| 1 | 0.296 | 23.9 % | 41.2 % | 66.2 % |
| 2 | 0.322 | 25.6 % | 42.6 % | 67.6 % |
| 3 | 0.339 | 23.4 % | 40.8 % | 66.7 % |
| 4 | 0.311 | 22.6 % | 39.7 % | 65.6 % |
| 5 | 0.317 | 22.2 % | 38.8 % | 64.6 % |
| 6 | 0.325 | 21.5 % | 38.1 % | 64.4 % |
| 7 | 0.344 | 21.6 % | 38.2 % | 64.2 % |
| 8 | 0.375 | 21.2 % | 37.5 % | 63.8 % |
| 9 | 0.405 | 21.0 % | 37.5 % | 63.8 % |
| 10 | 0.456 | 22.7 % | 40.0 % | 66.4 % |
| 11 | 0.468 | 22.8 % | 39.7 % | 66.0 % |
| 12 | 0.510 | 25.0 % | 42.6 % | 68.5 % |
| 13 | 0.523 | 24.2 % | 42.5 % | 68.9 % |
| 14 | 0.522 | 22.6 % | 39.9 % | 66.7 % |
| 15 | 0.566 | 25.5 % | 43.2 % | 68.8 % |

Fragilidad: parte del total (renormalizado) del 7.º y 8.º experto, sobre todos los pares token-capa.

| expertos | media | p50 | p95 | máximo | < 2 % | < 5 % | < 10 % |
|---|---|---|---|---|---|---|---|
| 7.º | 7.8 % | 7.9 % | 10.3 % | 12.7 % | 0.1 % | 5.4 % | 92.3 % |
| 8.º | 7.0 % | 7.1 % | 9.4 % | 11.4 % | 0.4 % | 11.3 % | 98.3 % |
| 7.º + 8.º | 14.8 % | 15.0 % | 19.4 % | 22.9 % | 0.0 % | 0.3 % | 7.2 % |

## 7. Bucles en la generación

Fracción de los tokens generados que forman parte de un 8-grama de tokens repetido dentro de la misma salida.

| prompt | tokens generados | en bucle |
|---|---|---|
| codigo-rust | 128 | 30.5 % |
| datos | 128 | 60.9 % |
| dialogo | 128 | 49.2 % |
| matematica | 128 | 0.0 % |
| prosa-en | 128 | 0.0 % |
| prosa-es | 128 | 50.8 % |
| **total** | | 31.9 % |

## 8. Por prompt

Solapamiento observado y barajado (media entre capas) y acierto LRU con C=16 (observado y con tokens barajados).

| prompt | fase | tokens | solapamiento | barajado | LRU C=16 | barajado |
|---|---|---|---|---|---|---|
| codigo-rust | prompt | 318 | 4.053 | 1.603 | 0.709 | 0.624 |
| codigo-rust | generado | 128 | 3.870 | 1.412 | 0.664 | 0.618 |
| datos | prompt | 367 | 3.720 | 1.528 | 0.670 | 0.590 |
| datos | generado | 128 | 3.879 | 1.254 | 0.730 | 0.584 |
| dialogo | prompt | 299 | 2.762 | 0.926 | 0.490 | 0.372 |
| dialogo | generado | 128 | 3.089 | 1.097 | 0.522 | 0.406 |
| matematica | prompt | 359 | 3.870 | 1.449 | 0.662 | 0.575 |
| matematica | generado | 128 | 3.612 | 1.274 | 0.622 | 0.538 |
| prosa-en | prompt | 303 | 3.391 | 0.868 | 0.575 | 0.411 |
| prosa-en | generado | 128 | 3.509 | 0.960 | 0.609 | 0.465 |
| prosa-es | prompt | 306 | 3.253 | 1.164 | 0.562 | 0.521 |
| prosa-es | generado | 128 | 3.015 | 1.042 | 0.519 | 0.475 |
