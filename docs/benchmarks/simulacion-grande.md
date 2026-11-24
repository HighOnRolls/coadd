# Simulación grande (T0.8b)

Semilla 8 · 300 corridas · commit `fd0b6f3626031367a68111b314acdeb26f8c8c5b` · meta 2 tok/s. Solo hechos y supuestos marcados; la interpretación la hace Opus.

## Entradas (sha256)

| archivo | sha256 |
|---|---|
| `sim/escenarios/grande.toml` | `a8a5c588b4759f7a` |
| `sim/calibracion.json` | `eddc9c0b4a5b4572` |
| `sim/modelos/olmoe-gguf.json` | `6b4bcf864bcba755` |
| `sim/ruteo-OLMoE.json` | `f36cd8fadd24378f` |
| `docs/benchmarks/lote-DESKTOP-3HOB43F.json` | `f72371a441b2d5e5` |
| `docs/benchmarks/tiempos-capa-DESKTOP-3HOB43F.json` | `04d741b2259cf01e` |
| `docs/benchmarks/expertos-usados-DESKTOP-3HOB43F.json` | `c5507c64fd61f020` |
| `docs/benchmarks/expertos-usados-2-DESKTOP-3HOB43F.json` | `babaff9c45cc037f` |
| `docs/benchmarks/simulacion-dos-nodos.json` | `fc50632cf85a6076` |
| `sim/modelos/qwen3-30b-a3b.toml` | `d7f25c5eaec50f3a` |
| `sim/modelos/fuentes/qwen3-30b-a3b.config.json` | `2850ddb3bf7aecad` |
| `sim/modelos/glm-4.5-air.toml` | `ffa41785b3a65dfa` |
| `sim/modelos/fuentes/glm-4.5-air.config.json` | `e59f21d7be4b4b91` |
| `sim/modelos/qwen3-235b-a22b.toml` | `696b7fe786ace2dd` |
| `sim/modelos/fuentes/qwen3-235b-a22b.config.json` | `0ecd5d6fe6f2db67` |
| `sim/modelos/deepseek-v3.toml` | `e5a4f99eaae2b9c8` |
| `sim/modelos/fuentes/deepseek-v3.config.json` | `cbf0b95dc614de20` |

## Nodos

| nodo | BW (GB/s) | GFLOPS | RAM útil (GB) | origen |
|---|---|---|---|---|
| principal | 18.01 | 201.1 | 11.0 | medido |
| melina | 17.47 | 321.2 | 11.0 | medido |
| chico | 8.74 | 160.6 | 5.5 | supuesto |

## Validación local: expert_used_count 2, 4, 8, 16 (OLMoE, principal)

Las dos pruebas se informan; la segunda se registró antes de medir y no reemplaza a la primera.

### Prueba 1: BW ajustado con el tg128 de k = 8 de calibracion.json (llama-bench); a = 0

Crudo: `docs/benchmarks/expertos-usados-DESKTOP-3HOB43F.json`. Criterio fijo, sin retoques: tg predicho ±15 % en k = 2, 4 y 16 → **NO cumple**. k = 8 es el control (el punto de ajuste, contra T0.4), no entra en el criterio.

| k | tg128 medido (media) | tg128 predicho | error | ±15 % | mediana de las repeticiones | error con la mediana (descriptivo) | pp medido | pp predicho | error pp | tg con contexto ~510 (medido) |
|---|---|---|---|---|---|---|---|---|---|---|
| 2 | 45.12 | 48.09 | +6.6 % | sí | 45.80 | +5.0 % | 198.7 | 174.9 | -12.0 % | 36.29 |
| 4 | 30.95 | 36.28 | +17.2 % | no | 34.54 | +5.0 % | 137.3 | 129.5 | -5.6 % | 26.55 |
| 8 | 22.06 | 24.33 | +10.3 % | control | 22.39 | +8.6 % | 81.9 | 85.3 | +4.2 % | 20.11 |
| 16 | 14.35 | 14.67 | +2.2 % | sí | 15.07 | -2.7 % | 48.6 | 50.7 | +4.4 % | 13.42 |

Ajuste, no validación: `a` y BW libres por mínimos cuadrados con los 4 puntos medidos (a = 3.91 ms, BW = 18.45 GB/s):

| k | tg predicho | error |
|---|---|---|
| 2 | 41.32 | -8.4 % |
| 4 | 32.46 | +4.9 % |
| 8 | 22.72 | +3.0 % |
| 16 | 14.20 | -1.1 % |

Fracción del tiempo de generación, k = 8: predicha por bytes contra medida en T0.5 (sin retocar).

| parte | predicha | T0.5 |
|---|---|---|
| expertos | 65.9 % | 58.6 % |
| atención | 21.6 % | 30.4 % |
| router | 1.1 % | 2.0 % |
| salida | 11.4 % | 8.8 % |

### Prueba 2: BW ajustado con el tg128 de k = 8 de esta misma tanda (llama-completion, prompt de una palabra, 3 repeticiones); a = 0

Crudo: `docs/benchmarks/expertos-usados-2-DESKTOP-3HOB43F.json`. Criterio fijo, sin retoques: tg predicho ±15 % en k = 2, 4 y 16 → **NO cumple**. k = 8 es el control (el punto de ajuste, contra T0.4), no entra en el criterio.

| k | tg128 medido (media) | tg128 predicho | error | ±15 % | mediana de las repeticiones | error con la mediana (descriptivo) | pp medido | pp predicho | error pp | tg con contexto ~510 (medido) |
|---|---|---|---|---|---|---|---|---|---|---|
| 2 | 32.87 | 46.30 | +40.9 % | no | 39.40 | +17.5 % | 206.6 | 176.6 | -14.5 % | 32.93 |
| 4 | 33.45 | 34.93 | +4.4 % | sí | 34.61 | +0.9 % | 123.5 | 130.8 | +5.9 % | 26.24 |
| 8 | 23.42 | 23.42 | +0.0 % | control | 24.18 | -3.1 % | 86.1 | 86.1 | +0.0 % | 21.42 |
| 16 | 15.12 | 14.12 | -6.6 % | sí | 15.09 | -6.5 % | 49.2 | 51.2 | +4.0 % | 13.73 |

Ajuste, no validación: `a` y BW libres por mínimos cuadrados con los 4 puntos medidos (a = 10.73 ms, BW = 22.48 GB/s):

| k | tg predicho | error |
|---|---|---|
| 2 | 36.52 | +11.1 % |
| 4 | 30.48 | -8.9 % |
| 8 | 22.91 | -2.2 % |
| 16 | 15.31 | +1.3 % |

Fracción del tiempo de generación, k = 8: predicha por bytes contra medida en T0.5 (sin retocar).

| parte | predicha | T0.5 |
|---|---|---|
| expertos | 65.9 % | 58.6 % |
| atención | 21.6 % | 30.4 % |
| router | 1.1 % | 2.0 % |
| salida | 11.4 % | 8.8 % |

## Perfiles (de config.json de Hugging Face)

| modelo | capas | parámetros (B) | activos (B) | Q4 (GB) | nodos mínimos | mínimo por RAM (cota) | capa mayor (GB) | entra en 10 | KV por pedido (MB) |
|---|---|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 48 | 30.5 | 3.0 | 18.6 | 2 | 2 | 0.4 | sí | 42 |
| GLM-4.5-Air | 46 | 106.9 | 12.8 | 65.0 | 13 | 10 | 1.4 | no entra | 81 |
| Qwen3-235B-A22B | 94 | 235.1 | 21.6 | 143.1 | 30 | 25 | 1.5 | no entra | 82 |
| DeepSeek-V3 | 61 | 671.0 | 36.6 | 408.5 | no entra con la mezcla (una capa no cabe en un nodo chico) | 73 | 7.0 | no entra | 30 |

## Nodos mínimos y perfil de nodo

`nodos mínimos` usa el perfil **mixta**: mixta: principal y MELINA (11 GB utiles cada una, ajustadas) y el resto chicos de 8 GB (5,5 GB utiles, supuesto), en ese orden; 11gb: todos con la velocidad de la principal y 11 GB utiles.

| modelo | mínimos (mixta) | mínimos (11 GB iguales) | cota por RAM (mixta) | D5 con la mezcla (nodos, parte de expertos de la cabeza) | capa mayor (GB) |
|---|---|---|---|---|---|
| Qwen3-30B-A3B | 2 | 2 | 2 | 2 (48.0 %) | 0.4 |
| GLM-4.5-Air | 13 | 8 | 10 | 10 (11.2 %) | 1.4 |
| Qwen3-235B-A22B | 30 | 14 | 25 | 24 (4.6 %) | 1.5 |
| DeepSeek-V3 | no entra (una capa no cabe en un nodo chico) | 58 | 73 | 73 (0.3 %) | 7.0 |

## Anillo de capas, nodos «mixta» (N mínimo y N + 2; tg en tok/s; desglose de ms/token a 50 Mbps)

N se toma como máximo entre los nodos mínimos y 3. Las filas con N > 10 son informativas (fuera del rango de la spec). El JSON trae las 9 combinaciones de RTT y Mbps con p50 y p95.

| modelo | N | 3–10 | RTT | tg p50 @20 | tg p50 @50 | tg p50 @100 | tg p95 @50 | margen p50 @50 | margen p95 @50 | cómputo ms | RTT ms | bytes ms | otros ms | piso ms | cómputo / piso | prefill s | consulta s | nota |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 3 | sí | 6 | 6.225 | 6.462 | 6.545 | 6.447 | +4.462 | +4.447 | 141.0 | 9.8 | 3.9 | 0.0 | 106.6 | 1.32 | 9.7 | 29.5 |  |
| Qwen3-30B-A3B | 3 | sí | 20 | 5.447 | 5.628 | 5.691 | 5.589 | +3.628 | +3.589 | 141.0 | 32.8 | 3.9 | 0.0 | 106.6 | 1.32 | 9.7 | 32.5 |  |
| Qwen3-30B-A3B | 3 | sí | 40 | 4.621 | 4.751 | 4.796 | 4.696 | +2.751 | +2.696 | 141.0 | 65.6 | 3.9 | 0.0 | 106.6 | 1.32 | 9.8 | 36.7 |  |
| Qwen3-30B-A3B | 5 | sí | 6 | 5.144 | 5.417 | 5.515 | 5.403 | +3.417 | +3.403 | 161.7 | 16.4 | 6.6 | 0.0 | 106.6 | 1.52 | 11.3 | 34.9 |  |
| Qwen3-30B-A3B | 5 | sí | 20 | 4.299 | 4.489 | 4.556 | 4.457 | +2.489 | +2.457 | 161.7 | 54.6 | 6.6 | 0.0 | 106.6 | 1.52 | 11.3 | 39.8 |  |
| Qwen3-30B-A3B | 5 | sí | 40 | 3.483 | 3.606 | 3.650 | 3.565 | +1.606 | +1.565 | 161.7 | 109.2 | 6.6 | 0.0 | 106.6 | 1.52 | 11.3 | 46.9 |  |
| GLM-4.5-Air | 13 | no | 6 | 1.113 | 1.180 | 1.204 | 1.179 | -0.820 | -0.821 | 770.8 | 42.6 | 34.1 | 0.0 | 432.8 | 1.78 | 53.7 | 162.2 |  |
| GLM-4.5-Air | 13 | no | 20 | 1.002 | 1.056 | 1.075 | 1.053 | -0.944 | -0.947 | 770.8 | 142.0 | 34.1 | 0.0 | 432.8 | 1.78 | 53.8 | 175.0 |  |
| GLM-4.5-Air | 13 | no | 40 | 0.877 | 0.918 | 0.933 | 0.914 | -1.082 | -1.086 | 770.8 | 284.1 | 34.1 | 0.0 | 432.8 | 1.78 | 54.0 | 193.3 |  |
| GLM-4.5-Air | 15 | no | 6 | 1.067 | 1.139 | 1.165 | 1.138 | -0.861 | -0.862 | 789.5 | 49.2 | 39.3 | 0.0 | 432.8 | 1.82 | 56.0 | 168.4 |  |
| GLM-4.5-Air | 15 | no | 20 | 0.951 | 1.007 | 1.028 | 1.005 | -0.993 | -0.995 | 789.5 | 163.9 | 39.3 | 0.0 | 432.8 | 1.82 | 56.1 | 183.2 |  |
| GLM-4.5-Air | 15 | no | 40 | 0.823 | 0.865 | 0.879 | 0.861 | -1.135 | -1.139 | 789.5 | 327.8 | 39.3 | 0.0 | 432.8 | 1.82 | 56.3 | 204.3 |  |
| Qwen3-235B-A22B | 30 | no | 6 | 0.587 | 0.631 | 0.647 | 0.630 | -1.369 | -1.370 | 1408.3 | 98.4 | 78.6 | 0.0 | 729.1 | 1.93 | 100.7 | 303.7 |  |
| Qwen3-235B-A22B | 30 | no | 20 | 0.517 | 0.551 | 0.563 | 0.550 | -1.449 | -1.450 | 1408.3 | 327.9 | 78.6 | 0.0 | 729.1 | 1.93 | 101.0 | 333.3 |  |
| Qwen3-235B-A22B | 30 | no | 40 | 0.442 | 0.467 | 0.475 | 0.465 | -1.533 | -1.535 | 1408.3 | 655.7 | 78.6 | 0.0 | 729.1 | 1.93 | 101.3 | 375.5 |  |
| Qwen3-235B-A22B | 32 | no | 6 | 0.584 | 0.628 | 0.645 | 0.628 | -1.372 | -1.372 | 1408.3 | 101.6 | 81.3 | 0.0 | 729.1 | 1.93 | 101.5 | 305.2 |  |
| Qwen3-235B-A22B | 32 | no | 20 | 0.513 | 0.547 | 0.559 | 0.546 | -1.453 | -1.454 | 1408.3 | 338.8 | 81.3 | 0.0 | 729.1 | 1.93 | 101.8 | 335.8 |  |
| Qwen3-235B-A22B | 32 | no | 40 | 0.437 | 0.461 | 0.470 | 0.460 | -1.539 | -1.540 | 1408.3 | 677.6 | 81.3 | 0.0 | 729.1 | 1.93 | 102.1 | 379.5 |  |
| DeepSeek-V3 | 3 | sí | 6 | — | — | — | — | — | — | — | — | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 20 | — | — | — | — | — | — | — | — | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 40 | — | — | — | — | — | — | — | — | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 5 | sí | 6 | — | — | — | — | — | — | — | — | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 20 | — | — | — | — | — | — | — | — | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 40 | — | — | — | — | — | — | — | — | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |

## Anillo de capas, nodos «11gb» (N mínimo y N + 2; tg en tok/s; desglose de ms/token a 50 Mbps)

N se toma como máximo entre los nodos mínimos y 3. Las filas con N > 10 son informativas (fuera del rango de la spec). El JSON trae las 9 combinaciones de RTT y Mbps con p50 y p95.

| modelo | N | 3–10 | RTT | tg p50 @20 | tg p50 @50 | tg p50 @100 | tg p95 @50 | margen p50 @50 | margen p95 @50 | cómputo ms | RTT ms | bytes ms | otros ms | piso ms | cómputo / piso | prefill s | consulta s | nota |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 3 | sí | 6 | 7.922 | 8.310 | 8.448 | 8.285 | +6.310 | +6.285 | 106.6 | 9.8 | 3.9 | 0.0 | 106.6 | 1.00 | 10.3 | 25.7 |  |
| Qwen3-30B-A3B | 3 | sí | 20 | 6.703 | 6.979 | 7.076 | 6.920 | +4.979 | +4.920 | 106.6 | 32.8 | 3.9 | 0.0 | 106.6 | 1.00 | 10.3 | 28.6 |  |
| Qwen3-30B-A3B | 3 | sí | 40 | 5.495 | 5.679 | 5.743 | 5.602 | +3.679 | +3.602 | 106.6 | 65.6 | 3.9 | 0.0 | 106.6 | 1.00 | 10.3 | 32.9 |  |
| Qwen3-30B-A3B | 5 | sí | 6 | 7.178 | 7.723 | 7.924 | 7.694 | +5.723 | +5.694 | 106.6 | 16.4 | 6.6 | 0.0 | 106.6 | 1.00 | 11.1 | 27.6 |  |
| Qwen3-30B-A3B | 5 | sí | 20 | 5.635 | 5.965 | 6.084 | 5.908 | +3.965 | +3.908 | 106.6 | 54.6 | 6.6 | 0.0 | 106.6 | 1.00 | 11.1 | 32.6 |  |
| Qwen3-30B-A3B | 5 | sí | 40 | 4.310 | 4.501 | 4.568 | 4.436 | +2.501 | +2.436 | 106.6 | 109.2 | 6.6 | 0.0 | 106.6 | 1.00 | 11.1 | 39.6 |  |
| GLM-4.5-Air | 8 | sí | 6 | 1.955 | 2.083 | 2.130 | 2.081 | +0.083 | +0.081 | 432.8 | 26.2 | 21.0 | 0.0 | 432.8 | 1.00 | 44.5 | 106.0 |  |
| GLM-4.5-Air | 8 | sí | 20 | 1.747 | 1.848 | 1.885 | 1.841 | -0.152 | -0.159 | 432.8 | 87.4 | 21.0 | 0.0 | 432.8 | 1.00 | 44.6 | 113.8 |  |
| GLM-4.5-Air | 8 | sí | 40 | 1.515 | 1.591 | 1.618 | 1.580 | -0.409 | -0.420 | 432.8 | 174.8 | 21.0 | 0.0 | 432.8 | 1.00 | 44.7 | 125.1 |  |
| GLM-4.5-Air | 10 | sí | 6 | 1.883 | 2.033 | 2.089 | 2.031 | +0.033 | +0.031 | 432.8 | 32.8 | 26.2 | 0.0 | 432.8 | 1.00 | 46.1 | 109.0 |  |
| GLM-4.5-Air | 10 | sí | 20 | 1.646 | 1.760 | 1.801 | 1.753 | -0.240 | -0.247 | 432.8 | 109.3 | 26.2 | 0.0 | 432.8 | 1.00 | 46.2 | 118.9 |  |
| GLM-4.5-Air | 10 | sí | 40 | 1.395 | 1.476 | 1.505 | 1.467 | -0.524 | -0.533 | 432.8 | 218.6 | 26.2 | 0.0 | 432.8 | 1.00 | 46.3 | 133.0 |  |
| Qwen3-235B-A22B | 14 | no | 6 | 1.154 | 1.232 | 1.260 | 1.231 | -0.768 | -0.769 | 729.1 | 45.9 | 36.7 | 0.0 | 729.1 | 1.00 | 75.4 | 179.3 |  |
| Qwen3-235B-A22B | 14 | no | 20 | 1.027 | 1.088 | 1.111 | 1.085 | -0.912 | -0.915 | 729.1 | 153.0 | 36.7 | 0.0 | 729.1 | 1.00 | 75.5 | 193.1 |  |
| Qwen3-235B-A22B | 14 | no | 40 | 0.887 | 0.933 | 0.949 | 0.929 | -1.067 | -1.071 | 729.1 | 305.9 | 36.7 | 0.0 | 729.1 | 1.00 | 75.6 | 212.8 |  |
| Qwen3-235B-A22B | 16 | no | 6 | 1.128 | 1.214 | 1.246 | 1.213 | -0.786 | -0.787 | 729.1 | 52.5 | 41.9 | 0.0 | 729.1 | 1.00 | 77.0 | 182.4 |  |
| Qwen3-235B-A22B | 16 | no | 20 | 0.991 | 1.057 | 1.081 | 1.054 | -0.943 | -0.946 | 729.1 | 174.8 | 41.9 | 0.0 | 729.1 | 1.00 | 77.1 | 198.2 |  |
| Qwen3-235B-A22B | 16 | no | 40 | 0.845 | 0.892 | 0.909 | 0.888 | -1.108 | -1.112 | 729.1 | 349.7 | 41.9 | 0.0 | 729.1 | 1.00 | 77.3 | 220.7 |  |
| DeepSeek-V3 | 58 | no | 6 | 0.478 | 0.590 | 0.640 | 0.590 | -1.410 | -1.410 | 1238.2 | 190.1 | 266.1 | 0.0 | 1238.2 | 1.00 | 189.3 | 406.2 |  |
| DeepSeek-V3 | 58 | no | 20 | 0.394 | 0.468 | 0.499 | 0.467 | -1.532 | -1.533 | 1238.2 | 633.7 | 266.1 | 0.0 | 1238.2 | 1.00 | 189.7 | 463.3 |  |
| DeepSeek-V3 | 58 | no | 40 | 0.315 | 0.361 | 0.379 | 0.360 | -1.639 | -1.640 | 1238.2 | 1267.4 | 266.1 | 0.0 | 1238.2 | 1.00 | 190.3 | 545.0 |  |
| DeepSeek-V3 | 60 | no | 6 | 0.474 | 0.587 | 0.638 | 0.587 | -1.413 | -1.413 | 1238.2 | 193.4 | 270.7 | 0.0 | 1238.2 | 1.00 | 190.7 | 408.5 |  |
| DeepSeek-V3 | 60 | no | 20 | 0.391 | 0.464 | 0.495 | 0.463 | -1.536 | -1.537 | 1238.2 | 644.6 | 270.7 | 0.0 | 1238.2 | 1.00 | 191.1 | 466.7 |  |
| DeepSeek-V3 | 60 | no | 40 | 0.312 | 0.357 | 0.375 | 0.356 | -1.643 | -1.644 | 1238.2 | 1289.2 | 270.7 | 0.0 | 1238.2 | 1.00 | 191.7 | 549.8 |  |

## D5 con la mezcla (cabeza = principal; vale aunque una capa no entre en un nodo)

Los expertos se reparten en proporción a la RAM libre. Cómputo de expertos optimista (reparto ideal entre los n nodos).

| modelo | n | parte de expertos en la cabeza | P(remoto) | RTT | Mbps | tok/s | nota |
|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 6 | 20 | 1.476 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 6 | 50 | 2.044 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 6 | 100 | 2.345 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 20 | 20 | 0.742 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 20 | 50 | 0.862 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 20 | 100 | 0.912 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 40 | 20 | 0.434 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 40 | 50 | 0.472 |  |
| Qwen3-30B-A3B | 2 | 48.0 % | 0.998 | 40 | 100 | 0.487 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 6 | 20 | 0.891 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 6 | 50 | 1.315 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 6 | 100 | 1.563 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 20 | 20 | 0.566 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 20 | 50 | 0.712 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 20 | 100 | 0.779 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 40 | 20 | 0.372 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 40 | 50 | 0.430 |  |
| GLM-4.5-Air | 10 | 11.2 % | 1.000 | 40 | 100 | 0.454 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 6 | 20 | 0.484 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 6 | 50 | 0.754 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 6 | 100 | 0.926 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 20 | 20 | 0.296 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 20 | 50 | 0.378 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 20 | 100 | 0.417 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 40 | 20 | 0.190 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 40 | 50 | 0.221 |  |
| Qwen3-235B-A22B | 24 | 4.6 % | 1.000 | 40 | 100 | 0.234 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 6 | 20 | 0.431 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 6 | 50 | 0.675 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 6 | 100 | 0.832 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 20 | 20 | 0.315 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 20 | 50 | 0.428 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 20 | 100 | 0.486 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 40 | 20 | 0.227 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 40 | 50 | 0.281 |  |
| DeepSeek-V3 | 73 | 0.3 % | 1.000 | 40 | 100 | 0.305 |  |

## Predicción antes de medir: Qwen3-30B-A3B entre la principal y MELINA

Q4 = 18.6 GB; capas: principal 24, MELINA 24 (más la salida). RAM necesaria por máquina (pesos + KV): principal 9.3 GB, MELINA 9.5 GB; RAM útil supuesta 11.0 y 11.0 GB (de 16 GB). RTT (mediana, Wi-Fi en máximo, T0.7): 5 ms; 50 Mbps (supuesto); cómputo de una pasada: 108.4 ms.

| protocolo | viajes por token | tg (ms) | tg (tok/s) | pp512 (ms) | pp512 (tok/s) |
|---|---|---|---|---|---|
| RPC de llama.cpp (viajes por token calibrados en B) | 1.9243 | 120.6 | 8.29 | 13648 | 37.5 |
| protocolo propio (1 viaje por pasada) | 1.0000 | 116.0 | 8.62 | 13643 | 37.5 |

Sin latido ni despertares (Wi-Fi en maximo); 50 Mbps supuesto; prefill sin pipeline; la salida va con MELINA; el RPC no esta validado (T0.8, revision de Opus): estas cifras orientan, no prueban.

## D5 con OLMoE: P(remoto) y fragilidad

P(remoto) desde las trazas (expertos por id, fase generada) y por hipergeométrica. tok/s con la cabeza en la principal, 50 Mbps, RTT 6 ms / 20 ms / 40 ms.

| m | u | P(remoto) trazas | P(remoto) hipergeom. | P(viaje) trazas | viajes evitados | peso perdido si saltea | peso perdido medio | tok/s (P trazas) |
|---|---|---|---|---|---|---|---|---|
| 2 | 0 % | 0.998 | 0.998 | 0.998 | 0.0 % | 0.00 % | 0.000 % | 6.05 / 2.57 / 1.41 |
| 2 | 2 % | 0.998 | 0.998 | 0.998 | 0.0 % | 0.00 % | 0.000 % | 6.05 / 2.57 / 1.41 |
| 2 | 5 % | 0.998 | 0.998 | 0.997 | 0.0 % | 3.84 % | 0.002 % | 6.05 / 2.57 / 1.41 |
| 2 | 10 % | 0.998 | 0.998 | 0.987 | 1.0 % | 7.74 % | 0.080 % | 6.10 / 2.60 / 1.43 |
| 4 | 0 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.30 / 2.61 / 1.42 |
| 4 | 2 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.30 / 2.61 / 1.42 |
| 4 | 5 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.30 / 2.61 / 1.42 |
| 4 | 10 % | 1.000 | 1.000 | 1.000 | 0.0 % | 6.94 % | 0.000 % | 6.30 / 2.61 / 1.42 |
| 8 | 0 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.44 / 2.64 / 1.43 |
| 8 | 2 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.44 / 2.64 / 1.43 |
| 8 | 5 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.44 / 2.64 / 1.43 |
| 8 | 10 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.44 / 2.64 / 1.43 |
| 16 | 0 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.51 / 2.65 / 1.43 |
| 16 | 2 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.51 / 2.65 / 1.43 |
| 16 | 5 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.51 / 2.65 / 1.43 |
| 16 | 10 % | 1.000 | 1.000 | 1.000 | 0.0 % | 0.00 % | 0.000 % | 6.51 / 2.65 / 1.43 |

Calidad de la salida con expertos salteados: **no medida**.

## D5 contra capas (nodos iguales a la principal, 50 Mbps, P(remoto) hipergeométrica)

| modelo | RAM útil (GB) | RTT | nodos (capas) | tok/s capas | m (D5) | P(remoto) | tok/s D5 | conviene |
|---|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 11 | 6 | 2 | 8.639 | 2 | 0.997 | 2.046 | capas |
| Qwen3-30B-A3B | 11 | 20 | 2 | 7.628 | 2 | 0.997 | 0.863 | capas |
| Qwen3-30B-A3B | 11 | 40 | 2 | 6.536 | 2 | 0.997 | 0.473 | capas |
| Qwen3-30B-A3B | 27 | 6 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 27 | 20 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 27 | 40 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 59 | 6 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 59 | 20 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 59 | 40 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 123 | 6 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 123 | 20 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| Qwen3-30B-A3B | 123 | 40 | 1 | 9.384 | 1 | 0.000 | 9.384 | capas |
| GLM-4.5-Air | 11 | 6 | 8 | 2.083 | 9 | 1.000 | 1.311 | capas |
| GLM-4.5-Air | 11 | 20 | 8 | 1.848 | 9 | 1.000 | 0.711 | capas |
| GLM-4.5-Air | 11 | 40 | 8 | 1.591 | 9 | 1.000 | 0.430 | capas |
| GLM-4.5-Air | 27 | 6 | 3 | 2.220 | 3 | 1.000 | 1.235 | capas |
| GLM-4.5-Air | 27 | 20 | 3 | 2.112 | 3 | 1.000 | 0.688 | capas |
| GLM-4.5-Air | 27 | 40 | 3 | 1.975 | 3 | 1.000 | 0.421 | capas |
| GLM-4.5-Air | 59 | 6 | 2 | 2.249 | 2 | 0.997 | 1.186 | capas |
| GLM-4.5-Air | 59 | 20 | 2 | 2.174 | 2 | 0.997 | 0.673 | capas |
| GLM-4.5-Air | 59 | 40 | 2 | 2.075 | 2 | 0.997 | 0.416 | capas |
| GLM-4.5-Air | 123 | 6 | 1 | 2.310 | 1 | 0.000 | 2.310 | capas |
| GLM-4.5-Air | 123 | 20 | 1 | 2.310 | 1 | 0.000 | 2.310 | capas |
| GLM-4.5-Air | 123 | 40 | 1 | 2.310 | 1 | 0.000 | 2.310 | capas |
| Qwen3-235B-A22B | 11 | 6 | 14 | 1.232 | 22 | 1.000 | 0.753 | capas |
| Qwen3-235B-A22B | 11 | 20 | 14 | 1.088 | 22 | 1.000 | 0.378 | capas |
| Qwen3-235B-A22B | 11 | 40 | 14 | 0.933 | 22 | 1.000 | 0.221 | capas |
| Qwen3-235B-A22B | 27 | 6 | 6 | 1.308 | 7 | 1.000 | 0.727 | capas |
| Qwen3-235B-A22B | 27 | 20 | 6 | 1.234 | 7 | 1.000 | 0.372 | capas |
| Qwen3-235B-A22B | 27 | 40 | 6 | 1.142 | 7 | 1.000 | 0.219 | capas |
| Qwen3-235B-A22B | 59 | 6 | 3 | 1.339 | 3 | 1.000 | 0.682 | capas |
| Qwen3-235B-A22B | 59 | 20 | 3 | 1.299 | 3 | 1.000 | 0.359 | capas |
| Qwen3-235B-A22B | 59 | 40 | 3 | 1.246 | 3 | 1.000 | 0.215 | capas |
| Qwen3-235B-A22B | 123 | 6 | 2 | 1.350 | 2 | 0.997 | 0.648 | capas |
| Qwen3-235B-A22B | 123 | 20 | 2 | 1.322 | 2 | 0.997 | 0.350 | capas |
| Qwen3-235B-A22B | 123 | 40 | 2 | 1.285 | 2 | 0.997 | 0.211 | capas |
| DeepSeek-V3 | 11 | 6 | 58 | 0.590 | 358 | 1.000 | 0.678 | D5 |
| DeepSeek-V3 | 11 | 20 | 58 | 0.468 | 358 | 1.000 | 0.429 | capas |
| DeepSeek-V3 | 11 | 40 | 58 | 0.361 | 358 | 1.000 | 0.282 | capas |
| DeepSeek-V3 | 27 | 6 | 20 | 0.717 | 24 | 1.000 | 0.666 | capas |
| DeepSeek-V3 | 27 | 20 | 20 | 0.646 | 24 | 1.000 | 0.424 | capas |
| DeepSeek-V3 | 27 | 40 | 20 | 0.566 | 24 | 1.000 | 0.280 | capas |
| DeepSeek-V3 | 59 | 6 | 10 | 0.759 | 9 | 1.000 | 0.645 | capas |
| DeepSeek-V3 | 59 | 20 | 10 | 0.718 | 9 | 1.000 | 0.416 | capas |
| DeepSeek-V3 | 59 | 40 | 10 | 0.666 | 9 | 1.000 | 0.276 | capas |
| DeepSeek-V3 | 123 | 6 | 4 | 0.788 | 4 | 1.000 | 0.608 | capas |
| DeepSeek-V3 | 123 | 20 | 4 | 0.769 | 4 | 1.000 | 0.400 | capas |
| DeepSeek-V3 | 123 | 40 | 4 | 0.744 | 4 | 1.000 | 0.269 | capas |

## Varios pedidos en el anillo (N mínimo + 2, RTT y Mbps de `pedidos`)

| modelo | N | pedidos | modo | tok/s total | ms/token p50 | ms/token p95 | KV por pedido (MB) | caben | entra |
|---|---|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 5 | 1 | intercalado | 4.488 | 222.8 | 224.4 | 42 | 478 | sí |
| Qwen3-30B-A3B | 5 | 1 | lote | 4.488 | 222.8 | 224.4 | 42 | 478 | sí |
| Qwen3-30B-A3B | 5 | 2 | intercalado | 8.976 | 222.8 | 224.4 | 42 | 478 | sí |
| Qwen3-30B-A3B | 5 | 2 | lote | 7.131 | 280.4 | 282.0 | 42 | 478 | sí |
| Qwen3-30B-A3B | 5 | 4 | intercalado | 17.951 | 222.8 | 224.4 | 42 | 478 | sí |
| Qwen3-30B-A3B | 5 | 4 | lote | 10.801 | 370.3 | 371.9 | 42 | 478 | sí |
| Qwen3-30B-A3B | 5 | 8 | intercalado | 20.712 | 386.3 | 386.3 | 42 | 478 | sí |
| Qwen3-30B-A3B | 5 | 8 | lote | 13.400 | 597.0 | 598.6 | 42 | 478 | sí |
| GLM-4.5-Air | 15 | 1 | intercalado | 1.007 | 992.8 | 995.2 | 81 | 357 | sí |
| GLM-4.5-Air | 15 | 1 | lote | 1.007 | 992.8 | 995.2 | 81 | 357 | sí |
| GLM-4.5-Air | 15 | 2 | intercalado | 2.015 | 992.8 | 995.2 | 81 | 357 | sí |
| GLM-4.5-Air | 15 | 2 | lote | 1.561 | 1281.6 | 1284.0 | 81 | 357 | sí |
| GLM-4.5-Air | 15 | 4 | intercalado | 4.029 | 992.8 | 995.2 | 81 | 357 | sí |
| GLM-4.5-Air | 15 | 4 | lote | 2.305 | 1735.2 | 1737.6 | 81 | 357 | sí |
| GLM-4.5-Air | 15 | 8 | intercalado | 8.058 | 992.8 | 995.2 | 81 | 357 | sí |
| GLM-4.5-Air | 15 | 8 | lote | 2.786 | 2871.4 | 2873.9 | 81 | 357 | sí |
| Qwen3-235B-A22B | 32 | 1 | intercalado | 0.547 | 1828.4 | 1832.2 | 82 | 537 | sí |
| Qwen3-235B-A22B | 32 | 1 | lote | 0.547 | 1828.4 | 1832.2 | 82 | 537 | sí |
| Qwen3-235B-A22B | 32 | 2 | intercalado | 1.094 | 1828.4 | 1832.2 | 82 | 537 | sí |
| Qwen3-235B-A22B | 32 | 2 | lote | 0.849 | 2354.6 | 2358.4 | 82 | 537 | sí |
| Qwen3-235B-A22B | 32 | 4 | intercalado | 2.188 | 1828.4 | 1832.2 | 82 | 537 | sí |
| Qwen3-235B-A22B | 32 | 4 | lote | 1.256 | 3186.0 | 3189.8 | 82 | 537 | sí |
| Qwen3-235B-A22B | 32 | 8 | intercalado | 4.375 | 1828.4 | 1832.2 | 82 | 537 | sí |
| Qwen3-235B-A22B | 32 | 8 | lote | 1.522 | 5257.2 | 5261.0 | 82 | 537 | sí |
| DeepSeek-V3 | 5 | 1 | intercalado | 0.000 | 0.0 | 0.0 | 30 | 0 | no |
| DeepSeek-V3 | 5 | 1 | lote | 0.000 | 0.0 | 0.0 | 30 | 0 | no |
| DeepSeek-V3 | 5 | 2 | intercalado | 0.000 | 0.0 | 0.0 | 30 | 0 | no |
| DeepSeek-V3 | 5 | 2 | lote | 0.000 | 0.0 | 0.0 | 30 | 0 | no |
| DeepSeek-V3 | 5 | 4 | intercalado | 0.000 | 0.0 | 0.0 | 30 | 0 | no |
| DeepSeek-V3 | 5 | 4 | lote | 0.000 | 0.0 | 0.0 | 30 | 0 | no |
| DeepSeek-V3 | 5 | 8 | intercalado | 0.000 | 0.0 | 0.0 | 30 | 0 | no |
| DeepSeek-V3 | 5 | 8 | lote | 0.000 | 0.0 | 0.0 | 30 | 0 | no |

## Supuestos

- HECHO (T0.7/T0.4): tg128 y pp512 de la principal y de MELINA con OLMoE; cada nodo se ajusta con ese unico dato (BW y FLOPS efectivos).
- SUPUESTO: nodo chico de 8 GB con el BW y los FLOPS de MELINA x `chico_vs_melina`; no se midio.
- SUPUESTO: RAM util = total x fraccion (16 GB -> 11); MELINA con 16 GB no esta en ningun archivo de medicion.
- SUPUESTO: Q4_K_M = parametros x bits/peso del GGUF de OLMoE (mismo bits/peso en todos los tensores).
- SUPUESTO: a = 0 (sin latencia fija por token); el BW efectivo absorbe todo.
- SUPUESTO: N saltos de RTT/2 por token en el anillo; los saltos suman hidden x 4 bytes / ancho de banda (f32).
- SUPUESTO: dispersion del RTT = p95/mediana del ping en caliente con el Wi-Fi en maximo (T0.7), aplicada igual a 6, 20 y 40 ms (20 y 40 ms de ciudad no se midieron).
- SUPUESTO: reparto de capas proporcional a la RAM util; el anillo de la mezcla principal + MELINA + chicos.
- SUPUESTO: prefill del anillo sin pipeline; el prompt entero pasa por cada nodo y cada salto.
- APROXIMACION: atencion MLA de DeepSeek-V3 con los parametros de sus matrices; KV de MLA = cache comprimida (kv_lora + rope) x 2 bytes.
- SUPUESTO: P(remoto) de los modelos que no son OLMoE por hipergeometrica; con la cabeza guardando E/m expertos.
- SUPUESTO: el computo de expertos de D5 es optimista (reparto ideal de carga entre los m nodos).
- SUPUESTO: varios pedidos: el cociente t_lote(k)/t_lote(1) medido en la principal con OLMoE se aplica a todos los modelos; el intercalado usa el periodo max(latencia, k x etapa mas lenta).
- NO MEDIDO: la calidad de la salida al saltear expertos remotos de poco peso.
- Los pedidos de la tabla suponen el mismo RTT y ancho de banda en todos los saltos.
