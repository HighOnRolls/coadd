## Medido contra techo (techo = ancho de banda de N hilos de `dei equipo medir` / bytes por token)
| equipo | modelo | GB/s | GB/token | techo tok/s | DEI medido | DEI / techo | llama-bench | llama-bench / techo |
|---|---|---|---|---|---|---|---|---|
| MELINA | Q4_K_M | 21.0 | 1.920 | 10.93 | 9.60 | 88 % | 6.78 | 62 % |
| MELINA | Q5_K_M | 21.0 | 2.218 | 9.46 | 9.56 | 101 % | 5.44 | 58 % |
| MELINA | Q6_K | 21.0 | 2.536 | 8.27 | 3.69 | 45 % | 4.36 | 53 % |
| MELINA | Qwen3.6 Q4_K_M | 21.0 | 2.693 | 7.79 | - | - | - | - |
| principal | Q4_K_M | 21.1 | 1.920 | 10.99 | - | - | - | - |
| principal | Q5_K_M | 21.1 | 2.218 | 9.51 | - | - | - | - |
| principal | Q6_K | 21.1 | 2.536 | 8.32 | - | - | - | - |
| principal | Qwen3.6 Q4_K_M | 21.1 | 2.693 | 7.83 | - | - | - | - |

Principal: no hay tok/s medidos del modelo entero en los crudos existentes (T1.5b solo midio MELINA y OLMoE); queda solo el techo.

## Repack on/off en MELINA (llama-bench, `--repack 0|1`, pp64 + tg128, 6 hilos, -r 1, orden on/off, off/on, on/off)
| modelo | repack | tg128 por par (tok/s) | mediana | off / on |
|---|---|---|---|---|
| Qwen3-30B-A3B-Q4_K_M | 1 | 8.21 / 7.76 / 7.76 | 7.76 |  |
| Qwen3-30B-A3B-Q4_K_M | 0 | 9.11 / 8.77 / 8.98 | 8.98 | 1.157 |
| Qwen3-30B-A3B-Q6_K | 1 | 4.61 / 4.35 / 4.68 | 4.61 |  |
| Qwen3-30B-A3B-Q6_K | 0 | 4.50 / 4.62 / 4.65 | 4.62 | 1.004 |
