# Simulación de modelos muy esparsos (T0.8d)

Semilla 8 · 2000 corridas · commit `d649e3a07b63cc2506d522528712949a02739146` · meta 2 tok/s por pedido. Solo hechos y supuestos marcados; la interpretación va en docs/reportes/T0.8d.md.

## Entradas (sha256)

| archivo | sha256 |
|---|---|
| `sim/escenarios/esparsos.toml` | `17a39d02d5314cd8` |
| `sim/calibracion.json` | `06e5abc5878a8513` |
| `sim/modelos/olmoe-gguf.json` | `6b4bcf864bcba755` |
| `sim/modelos/qwen3-30b-a3b-gguf.json` | `4e4b7cf592544b55` |
| `docs/benchmarks/qwen30b-local-DESKTOP-3HOB43F.json` | `9c4f8101cb93501e` |
| `sim/modelos/gpt-oss-120b.toml` | `0fa037cc74b52a9f` |
| `sim/modelos/fuentes/gpt-oss-120b.config.json` | `933aeb666a3fd851` |
| `sim/modelos/qwen3-next-80b-a3b-instruct.toml` | `11e050f8bed0c05d` |
| `sim/modelos/fuentes/qwen3-next-80b-a3b-instruct.config.json` | `2d483c7cabad7c87` |
| `sim/modelos/qwen3-235b-a22b.toml` | `696b7fe786ace2dd` |
| `sim/modelos/fuentes/qwen3-235b-a22b.config.json` | `0ecd5d6fe6f2db67` |
| `sim/modelos/glm-4.5-air.toml` | `ffa41785b3a65dfa` |
| `sim/modelos/fuentes/glm-4.5-air.config.json` | `e59f21d7be4b4b91` |

## Nodos

Piso = bytes activos / BW de la principal (18.01 GB/s), en todas las mezclas.

| nodo | BW (GB/s) | GFLOPS | RAM útil (GB) | origen |
|---|---|---|---|---|
| principal | 18.01 | 201.1 | 11.00 | medido |
| melina | 17.47 | 321.2 | 11.00 | medido |
| chico | 8.74 | 160.6 | 5.50 | supuesto |
| nodo11 | 18.01 | 201.1 | 11.00 | medido |
| gpu | 360.00 | 12000.0 | 11.00 | supuesto |

## Contraste: bytes activos de Qwen3-30B-A3B contra el GGUF medido

GGUF `Qwen3-30B-A3B-Q4_K_M.gguf` (sha256 `0d003f6662faee786ed5da3e31b29c978de5ae5d275c8794c606a7f3c01aa8f5`), leído de la cabecera.

| cifra | bytes activos (GB) | diferencia |
|---|---|---|
| perfil de T0.8b (bits de OLMoE en todo) | 1.8515 | -11.6 % contra T0.8c; -3.5 % contra la convención del perfil |
| GGUF según T0.8c (cuenta la tabla de embedding, 0.175 GB, y las normas) | 2.0946 | — |
| GGUF con la convención del perfil (sin embedding ni normas) | 1.9188 | — |
| perfil actual (bits por clase medidos en el GGUF) | 1.9188 | -0.00 % contra la convención del perfil |

Umbral 10 %: comparación literal (T0.8b contra T0.8c) **lo supera**; con la misma convención en los dos lados **no lo supera**.

## Perfiles

| modelo | capas | expertos (usados) | parámetros (B) | activos (B) | bytes totales (GB) | bytes activos (GB) | bits expertos / resto | origen de los bits |
|---|---|---|---|---|---|---|---|---|
| gpt-oss-120b | 36 | 128 (4) | 116.79 | 5.13 | 63.2 | 3.548 | 4.25 / 8.5 | supuesto |
| Qwen3-Next-80B-A3B-Instruct | 48 | 512 (10) | 79.67 | 3.56 | 48.5 | 2.169 | 4.86964232911854 / 4.86964232911854 | supuesto: el del GGUF de OLMoE en todos los tensores |

## Nodos mínimos

| modelo | mezcla | nodos mínimos | capas en el GPU |
|---|---|---|---|
| gpt-oss-120b | 11gb | 6 | — |
| gpt-oss-120b | gpu-ram | 6 | 6 |
| gpt-oss-120b | gpu-bw | 6 | 6 |
| Qwen3-Next-80B-A3B-Instruct | 11gb | 5 | — |
| Qwen3-Next-80B-A3B-Instruct | gpu-ram | 5 | 10 |
| Qwen3-Next-80B-A3B-Instruct | gpu-bw | 5 | 10 |

## Mezcla «11gb» (tok/s por pedido p50 a 20/50/100 Mbps; desglose en ms/token a 50 Mbps)

| modelo | N | N mín | RTT | tok/s @20 | tok/s @50 | tok/s @100 | p95 @50 | margen p50 @50 | cómputo | red (RTT + bytes) | otros | piso | cómputo / piso | capas GPU | prefill s | nota |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| gpt-oss-120b | 6 | 6 | 6 | 4.092 | 4.390 | 4.499 | 4.380 | +2.390 | 197.1 | 30.7 | 0.0 | 197.1 | 1.00 | — | 18.6 |  |
| gpt-oss-120b | 6 | 6 | 20 | 3.445 | 3.654 | 3.729 | 3.631 | +1.654 | 197.1 | 76.6 | 0.0 | 197.1 | 1.00 | — | 18.7 |  |
| gpt-oss-120b | 6 | 6 | 40 | 2.810 | 2.948 | 2.996 | 2.918 | +0.948 | 197.1 | 142.2 | 0.0 | 197.1 | 1.00 | — | 18.7 |  |
| gpt-oss-120b | 8 | 6 | 6 | 3.844 | 4.201 | 4.335 | 4.191 | +2.201 | 197.1 | 41.0 | 0.0 | 197.1 | 1.00 | — | 19.8 |  |
| gpt-oss-120b | 8 | 6 | 20 | 3.112 | 3.342 | 3.427 | 3.320 | +1.342 | 197.1 | 102.2 | 0.0 | 197.1 | 1.00 | — | 19.8 |  |
| gpt-oss-120b | 8 | 6 | 40 | 2.447 | 2.587 | 2.637 | 2.561 | +0.587 | 197.1 | 189.6 | 0.0 | 197.1 | 1.00 | — | 19.9 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 6 | 6.526 | 6.973 | 7.136 | 6.950 | +4.973 | 120.5 | 22.9 | 0.0 | 120.5 | 1.00 | — | 12.6 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 20 | 5.222 | 5.505 | 5.606 | 5.457 | +3.505 | 120.5 | 61.2 | 0.0 | 120.5 | 1.00 | — | 12.6 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 40 | 4.063 | 4.232 | 4.292 | 4.175 | +2.232 | 120.5 | 115.8 | 0.0 | 120.5 | 1.00 | — | 12.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 6 | 6.258 | 6.757 | 6.941 | 6.733 | +4.757 | 120.5 | 27.5 | 0.0 | 120.5 | 1.00 | — | 13.0 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 20 | 4.862 | 5.157 | 5.264 | 5.112 | +3.157 | 120.5 | 73.4 | 0.0 | 120.5 | 1.00 | — | 13.1 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 40 | 3.686 | 3.854 | 3.913 | 3.804 | +1.854 | 120.5 | 139.0 | 0.0 | 120.5 | 1.00 | — | 13.1 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 6 | 6.011 | 6.554 | 6.757 | 6.531 | +4.554 | 120.5 | 32.1 | 0.0 | 120.5 | 1.00 | — | 13.4 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 20 | 4.548 | 4.851 | 4.962 | 4.810 | +2.851 | 120.5 | 85.7 | 0.0 | 120.5 | 1.00 | — | 13.5 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 40 | 3.374 | 3.539 | 3.597 | 3.494 | +1.539 | 120.5 | 162.2 | 0.0 | 120.5 | 1.00 | — | 13.5 |  |

## Mezcla «gpu-ram» (tok/s por pedido p50 a 20/50/100 Mbps; desglose en ms/token a 50 Mbps)

| modelo | N | N mín | RTT | tok/s @20 | tok/s @50 | tok/s @100 | p95 @50 | margen p50 @50 | cómputo | red (RTT + bytes) | otros | piso | cómputo / piso | capas GPU | prefill s | nota |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| gpt-oss-120b | 6 | 6 | 6 | 4.575 | 4.950 | 5.090 | 4.938 | +2.950 | 171.3 | 30.7 | 0.0 | 197.1 | 0.87 | 6 | 16.4 |  |
| gpt-oss-120b | 6 | 6 | 20 | 3.781 | 4.034 | 4.126 | 4.006 | +2.034 | 171.3 | 76.6 | 0.0 | 197.1 | 0.87 | 6 | 16.5 |  |
| gpt-oss-120b | 6 | 6 | 40 | 3.030 | 3.190 | 3.247 | 3.156 | +1.190 | 171.3 | 142.2 | 0.0 | 197.1 | 0.87 | 6 | 16.5 |  |
| gpt-oss-120b | 8 | 6 | 6 | 4.190 | 4.618 | 4.781 | 4.606 | +2.618 | 175.6 | 41.0 | 0.0 | 197.1 | 0.89 | 5 | 17.9 |  |
| gpt-oss-120b | 8 | 6 | 20 | 3.335 | 3.601 | 3.699 | 3.576 | +1.601 | 175.6 | 102.2 | 0.0 | 197.1 | 0.89 | 5 | 18.0 |  |
| gpt-oss-120b | 8 | 6 | 40 | 2.583 | 2.739 | 2.795 | 2.710 | +0.739 | 175.6 | 189.6 | 0.0 | 197.1 | 0.89 | 5 | 18.0 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 6 | 7.612 | 8.227 | 8.455 | 8.195 | +6.227 | 98.6 | 22.9 | 0.0 | 120.5 | 0.82 | 10 | 10.6 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 20 | 5.896 | 6.258 | 6.389 | 6.196 | +4.258 | 98.6 | 61.2 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 40 | 4.459 | 4.664 | 4.736 | 4.595 | +2.664 | 98.6 | 115.8 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 6 | 7.023 | 7.657 | 7.895 | 7.627 | +5.657 | 103.1 | 27.5 | 0.0 | 120.5 | 0.86 | 8 | 11.4 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 20 | 5.311 | 5.666 | 5.795 | 5.611 | +3.666 | 103.1 | 73.4 | 0.0 | 120.5 | 0.86 | 8 | 11.5 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 40 | 3.939 | 4.131 | 4.199 | 4.073 | +2.131 | 103.1 | 139.0 | 0.0 | 120.5 | 0.86 | 8 | 11.5 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 6 | 6.624 | 7.289 | 7.541 | 7.260 | +5.289 | 105.1 | 32.1 | 0.0 | 120.5 | 0.87 | 7 | 12.0 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 20 | 4.890 | 5.243 | 5.372 | 5.194 | +3.243 | 105.1 | 85.7 | 0.0 | 120.5 | 0.87 | 7 | 12.0 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 40 | 3.559 | 3.742 | 3.808 | 3.693 | +1.742 | 105.1 | 162.2 | 0.0 | 120.5 | 0.87 | 7 | 12.1 |  |

## Mezcla «gpu-bw» (tok/s por pedido p50 a 20/50/100 Mbps; desglose en ms/token a 50 Mbps)

| modelo | N | N mín | RTT | tok/s @20 | tok/s @50 | tok/s @100 | p95 @50 | margen p50 @50 | cómputo | red (RTT + bytes) | otros | piso | cómputo / piso | capas GPU | prefill s | nota |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| gpt-oss-120b | 6 | 6 | 6 | 4.575 | 4.950 | 5.090 | 4.938 | +2.950 | 171.3 | 30.7 | 0.0 | 197.1 | 0.87 | 6 | 16.4 |  |
| gpt-oss-120b | 6 | 6 | 20 | 3.781 | 4.034 | 4.126 | 4.006 | +2.034 | 171.3 | 76.6 | 0.0 | 197.1 | 0.87 | 6 | 16.5 |  |
| gpt-oss-120b | 6 | 6 | 40 | 3.030 | 3.190 | 3.247 | 3.156 | +1.190 | 171.3 | 142.2 | 0.0 | 197.1 | 0.87 | 6 | 16.5 |  |
| gpt-oss-120b | 8 | 6 | 6 | 4.575 | 4.950 | 5.090 | 4.938 | +2.950 | 171.3 | 30.7 | 0.0 | 197.1 | 0.87 | 6 | 16.4 |  |
| gpt-oss-120b | 8 | 6 | 20 | 3.781 | 4.034 | 4.126 | 4.006 | +2.034 | 171.3 | 76.6 | 0.0 | 197.1 | 0.87 | 6 | 16.5 |  |
| gpt-oss-120b | 8 | 6 | 40 | 3.030 | 3.190 | 3.247 | 3.156 | +1.190 | 171.3 | 142.2 | 0.0 | 197.1 | 0.87 | 6 | 16.5 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 6 | 7.612 | 8.227 | 8.455 | 8.195 | +6.227 | 98.6 | 22.9 | 0.0 | 120.5 | 0.82 | 10 | 10.6 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 20 | 5.896 | 6.258 | 6.389 | 6.196 | +4.258 | 98.6 | 61.2 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 5 | 5 | 40 | 4.459 | 4.664 | 4.736 | 4.595 | +2.664 | 98.6 | 115.8 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 6 | 7.612 | 8.227 | 8.455 | 8.195 | +6.227 | 98.6 | 22.9 | 0.0 | 120.5 | 0.82 | 10 | 10.6 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 20 | 5.896 | 6.258 | 6.389 | 6.196 | +4.258 | 98.6 | 61.2 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 6 | 5 | 40 | 4.459 | 4.664 | 4.736 | 4.595 | +2.664 | 98.6 | 115.8 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 6 | 7.612 | 8.227 | 8.455 | 8.195 | +6.227 | 98.6 | 22.9 | 0.0 | 120.5 | 0.82 | 10 | 10.6 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 20 | 5.896 | 6.258 | 6.389 | 6.196 | +4.258 | 98.6 | 61.2 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |
| Qwen3-Next-80B-A3B-Instruct | 7 | 5 | 40 | 4.459 | 4.664 | 4.736 | 4.595 | +2.664 | 98.6 | 115.8 | 0.0 | 120.5 | 0.82 | 10 | 10.7 |  |

## Predicción registrada (antes de simular)

gpt-oss-120b con 6 nodos, RTT 6 ms y 50 Mbps. Si con nodos de 11 GB da menos de 2 tok/s, el problema está en el simulador.

| caso | predicho | simulado (p50) | ¿cumple? |
|---|---|---|---|
| nodos de 11 GB | ≥ 3 | 4.390 | sí |
| 1 nodo GPU, colocación por BW | ≥ 4 | 4.950 | sí |

Por debajo del umbral del simulador: no.

## Hueco del simulador contra el piso (T0.8b; mismo escenario, RTT y Mbps del TOML)

hueco = ms/token total − piso; red y otros explican `(red + otros) / hueco`; el exceso de cómputo es `cómputo − piso`.

| modelo | mezcla | N | tok/s p50 | tok/s del piso | piso ms | cómputo ms | red ms | otros ms | hueco ms | exceso de cómputo ms | explicado por red + otros | cómputo / piso | BW efectiva (GB/s) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Qwen3-235B-A22B | mixta | 30 | 0.631 | 1.371 | 729.1 | 1408.3 | 177.0 | 0.0 | 856.1 | 679.2 | 21 % | 1.93 | 9.32 |
| Qwen3-235B-A22B | 11gb | 14 | 1.232 | 1.371 | 729.1 | 729.1 | 82.6 | 0.0 | 82.6 | 0.0 | 100 % | 1.00 | 18.01 |
| GLM-4.5-Air | mixta | 13 | 1.180 | 2.310 | 432.8 | 770.8 | 76.7 | 0.0 | 414.7 | 338.0 | 18 % | 1.78 | 10.11 |
| GLM-4.5-Air | 11gb | 8 | 2.083 | 2.310 | 432.8 | 432.8 | 47.2 | 0.0 | 47.2 | 0.0 | 100 % | 1.00 | 18.01 |

## Supuestos

- Nodo GPU (RTX 3060): 11 GB utiles, 360 GB/s, 12 TFLOPS de prefill. SUPUESTO, no medido.
- gpt-oss-120b: expertos a 4,25 bits (MXFP4 nativo) y resto a 8,5 bits (Q8_0). SUPUESTO.
- Qwen3-Next: bits del GGUF de OLMoE en todo (SUPUESTO). Es el piso ideal: llama.cpp en CPU rinde hoy ~5x menos (issue ggml-org/llama.cpp#19480) y la atencion lineal pide operaciones nuevas.
- Los nodos de 11 GB tienen la velocidad de la principal (ajustada con T0.7/T0.4); el chico de 8 GB es 0,5x MELINA (SUPUESTO de T0.8b).
- La salida va en el ultimo nodo del anillo (tambien con colocacion por BW): un nodo lento puede cargar con la matriz de salida.
- Anillo de capas: N saltos de RTT/2 por token (SUPUESTO de T0.8b). Sin pipeline entre tokens de un mismo pedido.
- Sin calidad medida, sin saltear expertos, un solo pedido.
