# Simulación grande (T0.8b)

Semilla 8 · 300 corridas · commit `41ac0dc68f328e5d6bd92bad629aa48ab92efabf` · meta 2 tok/s. Solo hechos y supuestos marcados; la interpretación la hace Opus.

## Entradas (sha256)

| archivo | sha256 |
|---|---|
| `sim/escenarios/grande.toml` | `a8a5c588b4759f7a` |
| `sim/calibracion.json` | `06e5abc5878a8513` |
| `sim/modelos/olmoe-gguf.json` | `6b4bcf864bcba755` |
| `sim/ruteo-OLMoE.json` | `f36cd8fadd24378f` |
| `docs/benchmarks/lote-DESKTOP-3HOB43F.json` | `f72371a441b2d5e5` |
| `docs/benchmarks/tiempos-capa-DESKTOP-3HOB43F.json` | `04d741b2259cf01e` |
| `docs/benchmarks/expertos-usados-DESKTOP-3HOB43F.json` | `247f6ac138cf4660` |
| `sim/modelos/qwen3-30b-a3b.toml` | `faaee514a7b6b080` |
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

Crudo: `docs/benchmarks/expertos-usados-DESKTOP-3HOB43F.json`. Modelo: a = 0 y BW ajustado solo con el tg128 de la calibración (`llama-bench`, k = 8). Criterio fijo, sin retoques: tg predicho ±15 % en k = 2, 4 y 16 → **NO cumple**. k = 8 es el control (el punto de ajuste, contra T0.4), no entra en el criterio.

| k | tg128 medido | tg128 predicho | error | ±15 % | pp medido | pp predicho | error pp | tg con contexto ~510 (medido) |
|---|---|---|---|---|---|---|---|---|
| 2 | 45.12 | 48.09 | +6.6 % | sí | 198.7 | 174.9 | -12.0 % | 36.29 |
| 4 | 30.95 | 36.28 | +17.2 % | no | 137.3 | 129.5 | -5.6 % | 26.55 |
| 8 | 22.06 | 24.33 | +10.3 % | control | 81.9 | 85.3 | +4.2 % | 20.11 |
| 16 | 14.35 | 14.67 | +2.2 % | sí | 48.6 | 50.7 | +4.4 % | 13.42 |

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

## Perfiles (de config.json de Hugging Face)

| modelo | capas | parámetros (B) | activos (B) | Q4 (GB) | nodos mínimos | mínimo por RAM (cota) | capa mayor (GB) | entra en 10 | KV por pedido (MB) |
|---|---|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 48 | 30.5 | 3.0 | 18.6 | 2 | 2 | 0.4 | sí | 42 |
| GLM-4.5-Air | 46 | 106.9 | 12.8 | 65.0 | 13 | 10 | 1.4 | no entra | 81 |
| Qwen3-235B-A22B | 94 | 235.1 | 21.6 | 143.1 | 30 | 25 | 1.5 | no entra | 82 |
| DeepSeek-V3 | 61 | 671.0 | 36.6 | 408.5 | no entra con la mezcla (una capa no cabe en un nodo chico) | 73 | 7.0 | no entra | 30 |

## Anillo de capas (N nodos; N mínimo y N + 2; tg p50, margen contra 2 tok/s)

N se toma como máximo entre los nodos mínimos y 3. Las filas con N > 10 son informativas (fuera del rango de la spec).

| modelo | N | 3–10 | RTT | Mbps | tg p50 (tok/s) | tg p95 (tok/s) | margen p50 | margen p95 | prefill (s) | consulta (s) | nota |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B | 3 | sí | 6 | 20 | 6.444 | 6.429 | +4.444 | +4.429 | 11.5 | 31.4 |  |
| Qwen3-30B-A3B | 3 | sí | 6 | 50 | 6.699 | 6.682 | +4.699 | +4.682 | 9.7 | 28.8 |  |
| Qwen3-30B-A3B | 3 | sí | 6 | 100 | 6.788 | 6.771 | +4.788 | +4.771 | 9.1 | 28.0 |  |
| Qwen3-30B-A3B | 3 | sí | 20 | 20 | 5.614 | 5.575 | +3.614 | +3.575 | 11.5 | 34.3 |  |
| Qwen3-30B-A3B | 3 | sí | 20 | 50 | 5.806 | 5.765 | +3.806 | +3.765 | 9.7 | 31.8 |  |
| Qwen3-30B-A3B | 3 | sí | 20 | 100 | 5.873 | 5.831 | +3.873 | +3.831 | 9.2 | 30.9 |  |
| Qwen3-30B-A3B | 3 | sí | 40 | 20 | 4.741 | 4.687 | +2.741 | +2.687 | 11.5 | 38.5 |  |
| Qwen3-30B-A3B | 3 | sí | 40 | 50 | 4.877 | 4.820 | +2.877 | +2.820 | 9.8 | 36.0 |  |
| Qwen3-30B-A3B | 3 | sí | 40 | 100 | 4.925 | 4.866 | +2.925 | +2.866 | 9.2 | 35.2 |  |
| Qwen3-30B-A3B | 5 | sí | 6 | 20 | 5.309 | 5.295 | +3.309 | +3.295 | 14.2 | 38.3 |  |
| Qwen3-30B-A3B | 5 | sí | 6 | 50 | 5.601 | 5.586 | +3.601 | +3.586 | 11.3 | 34.1 |  |
| Qwen3-30B-A3B | 5 | sí | 6 | 100 | 5.706 | 5.690 | +3.706 | +3.690 | 10.3 | 32.7 |  |
| Qwen3-30B-A3B | 5 | sí | 20 | 20 | 4.414 | 4.383 | +2.414 | +2.383 | 14.2 | 43.2 |  |
| Qwen3-30B-A3B | 5 | sí | 20 | 50 | 4.615 | 4.580 | +2.615 | +2.580 | 11.3 | 39.0 |  |
| Qwen3-30B-A3B | 5 | sí | 20 | 100 | 4.685 | 4.650 | +2.685 | +2.650 | 10.3 | 37.6 |  |
| Qwen3-30B-A3B | 5 | sí | 40 | 20 | 3.558 | 3.517 | +1.558 | +1.517 | 14.3 | 50.3 |  |
| Qwen3-30B-A3B | 5 | sí | 40 | 50 | 3.687 | 3.643 | +1.687 | +1.643 | 11.3 | 46.1 |  |
| Qwen3-30B-A3B | 5 | sí | 40 | 100 | 3.732 | 3.687 | +1.732 | +1.687 | 10.4 | 44.7 |  |
| GLM-4.5-Air | 13 | no | 6 | 20 | 1.113 | 1.112 | -0.887 | -0.888 | 69.1 | 184.1 |  |
| GLM-4.5-Air | 13 | no | 6 | 50 | 1.180 | 1.179 | -0.820 | -0.821 | 53.7 | 162.2 |  |
| GLM-4.5-Air | 13 | no | 6 | 100 | 1.204 | 1.203 | -0.796 | -0.797 | 48.6 | 154.9 |  |
| GLM-4.5-Air | 13 | no | 20 | 20 | 1.002 | 0.999 | -0.998 | -1.001 | 69.2 | 196.9 |  |
| GLM-4.5-Air | 13 | no | 20 | 50 | 1.056 | 1.053 | -0.944 | -0.947 | 53.8 | 175.0 |  |
| GLM-4.5-Air | 13 | no | 20 | 100 | 1.075 | 1.072 | -0.925 | -0.928 | 48.7 | 167.7 |  |
| GLM-4.5-Air | 13 | no | 40 | 20 | 0.877 | 0.873 | -1.123 | -1.127 | 69.3 | 215.2 |  |
| GLM-4.5-Air | 13 | no | 40 | 50 | 0.918 | 0.914 | -1.082 | -1.086 | 54.0 | 193.3 |  |
| GLM-4.5-Air | 13 | no | 40 | 100 | 0.933 | 0.929 | -1.067 | -1.071 | 48.8 | 186.0 |  |
| GLM-4.5-Air | 15 | no | 6 | 20 | 1.067 | 1.066 | -0.933 | -0.934 | 73.7 | 193.6 |  |
| GLM-4.5-Air | 15 | no | 6 | 50 | 1.139 | 1.138 | -0.861 | -0.862 | 56.0 | 168.4 |  |
| GLM-4.5-Air | 15 | no | 6 | 100 | 1.165 | 1.164 | -0.835 | -0.836 | 50.1 | 160.0 |  |
| GLM-4.5-Air | 15 | no | 20 | 20 | 0.951 | 0.949 | -1.049 | -1.051 | 73.8 | 208.4 |  |
| GLM-4.5-Air | 15 | no | 20 | 50 | 1.007 | 1.005 | -0.993 | -0.995 | 56.1 | 183.2 |  |
| GLM-4.5-Air | 15 | no | 20 | 100 | 1.028 | 1.025 | -0.972 | -0.975 | 50.2 | 174.8 |  |
| GLM-4.5-Air | 15 | no | 40 | 20 | 0.823 | 0.819 | -1.177 | -1.181 | 74.0 | 229.6 |  |
| GLM-4.5-Air | 15 | no | 40 | 50 | 0.865 | 0.861 | -1.135 | -1.139 | 56.3 | 204.3 |  |
| GLM-4.5-Air | 15 | no | 40 | 100 | 0.879 | 0.876 | -1.121 | -1.124 | 50.4 | 195.9 |  |
| Qwen3-235B-A22B | 30 | no | 6 | 20 | 0.587 | 0.587 | -1.413 | -1.413 | 136.1 | 354.2 |  |
| Qwen3-235B-A22B | 30 | no | 6 | 50 | 0.631 | 0.630 | -1.369 | -1.370 | 100.7 | 303.7 |  |
| Qwen3-235B-A22B | 30 | no | 6 | 100 | 0.647 | 0.646 | -1.353 | -1.354 | 89.0 | 286.8 |  |
| Qwen3-235B-A22B | 30 | no | 20 | 20 | 0.517 | 0.516 | -1.483 | -1.484 | 136.3 | 383.7 |  |
| Qwen3-235B-A22B | 30 | no | 20 | 50 | 0.551 | 0.550 | -1.449 | -1.450 | 101.0 | 333.3 |  |
| Qwen3-235B-A22B | 30 | no | 20 | 100 | 0.563 | 0.562 | -1.437 | -1.438 | 89.2 | 316.4 |  |
| Qwen3-235B-A22B | 30 | no | 40 | 20 | 0.442 | 0.441 | -1.558 | -1.559 | 136.6 | 426.0 |  |
| Qwen3-235B-A22B | 30 | no | 40 | 50 | 0.467 | 0.465 | -1.533 | -1.535 | 101.3 | 375.5 |  |
| Qwen3-235B-A22B | 30 | no | 40 | 100 | 0.475 | 0.474 | -1.525 | -1.526 | 89.5 | 358.7 |  |
| Qwen3-235B-A22B | 32 | no | 6 | 20 | 0.584 | 0.583 | -1.416 | -1.417 | 138.1 | 357.4 |  |
| Qwen3-235B-A22B | 32 | no | 6 | 50 | 0.628 | 0.628 | -1.372 | -1.372 | 101.5 | 305.2 |  |
| Qwen3-235B-A22B | 32 | no | 6 | 100 | 0.645 | 0.644 | -1.355 | -1.356 | 89.3 | 287.8 |  |
| Qwen3-235B-A22B | 32 | no | 20 | 20 | 0.513 | 0.512 | -1.487 | -1.488 | 138.3 | 388.0 |  |
| Qwen3-235B-A22B | 32 | no | 20 | 50 | 0.547 | 0.546 | -1.453 | -1.454 | 101.8 | 335.8 |  |
| Qwen3-235B-A22B | 32 | no | 20 | 100 | 0.559 | 0.558 | -1.441 | -1.442 | 89.6 | 318.4 |  |
| Qwen3-235B-A22B | 32 | no | 40 | 20 | 0.437 | 0.435 | -1.563 | -1.565 | 138.6 | 431.6 |  |
| Qwen3-235B-A22B | 32 | no | 40 | 50 | 0.461 | 0.460 | -1.539 | -1.540 | 102.1 | 379.5 |  |
| Qwen3-235B-A22B | 32 | no | 40 | 100 | 0.470 | 0.469 | -1.530 | -1.531 | 89.9 | 362.1 |  |
| DeepSeek-V3 | 3 | sí | 6 | 20 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 6 | 50 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 6 | 100 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 20 | 20 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 20 | 50 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 20 | 100 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 40 | 20 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 40 | 50 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 3 | sí | 40 | 100 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 3 nodos suman 27.5 GB |
| DeepSeek-V3 | 5 | sí | 6 | 20 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 6 | 50 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 6 | 100 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 20 | 20 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 20 | 50 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 20 | 100 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 40 | 20 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 40 | 50 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |
| DeepSeek-V3 | 5 | sí | 40 | 100 | — | — | — | — | — | — | no entra: hacen falta 407.9 GB y los 5 nodos suman 38.5 GB |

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
| Qwen3-30B-A3B | 11 | 6 | 2 | 8.927 | 2 | 0.997 | 2.063 | capas |
| Qwen3-30B-A3B | 11 | 20 | 2 | 7.852 | 2 | 0.997 | 0.866 | capas |
| Qwen3-30B-A3B | 11 | 40 | 2 | 6.700 | 2 | 0.997 | 0.474 | capas |
| Qwen3-30B-A3B | 27 | 6 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 27 | 20 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 27 | 40 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 59 | 6 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 59 | 20 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 59 | 40 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 123 | 6 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 123 | 20 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
| Qwen3-30B-A3B | 123 | 40 | 1 | 9.725 | 1 | 0.000 | 9.725 | D5 |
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
| Qwen3-30B-A3B | 5 | 1 | intercalado | 4.613 | 216.7 | 218.3 | 42 | 477 | sí |
| Qwen3-30B-A3B | 5 | 1 | lote | 4.613 | 216.7 | 218.3 | 42 | 477 | sí |
| Qwen3-30B-A3B | 5 | 2 | intercalado | 9.226 | 216.7 | 218.3 | 42 | 477 | sí |
| Qwen3-30B-A3B | 5 | 2 | lote | 7.339 | 272.4 | 274.1 | 42 | 477 | sí |
| Qwen3-30B-A3B | 5 | 4 | intercalado | 18.452 | 216.7 | 218.3 | 42 | 477 | sí |
| Qwen3-30B-A3B | 5 | 4 | lote | 11.126 | 359.5 | 361.1 | 42 | 477 | sí |
| Qwen3-30B-A3B | 5 | 8 | intercalado | 21.995 | 363.7 | 363.7 | 42 | 477 | sí |
| Qwen3-30B-A3B | 5 | 8 | lote | 13.824 | 578.6 | 580.3 | 42 | 477 | sí |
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
