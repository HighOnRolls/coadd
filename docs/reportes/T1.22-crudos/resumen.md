# T1.22 resumen (generado por resumir-t122.py)

tok/s de generacion; 6 muestras por celda (2 vueltas x 3 repeticiones).

| modelo | herramienta | mediana | min | max | mediana v1 | mediana v2 | v1 vs v2 % |
|---|---|---|---|---|---|---|---|
| Qwen3-30B-A3B-Q6_K | A llama-bench d812350 | 4.292 | 4.063 | 4.488 | 4.311 | 4.273 | -0.9 |
| Qwen3-30B-A3B-Q6_K | B llama-bench master | 4.230 | 3.987 | 4.329 | 4.250 | 4.210 | -0.9 |
| Qwen3-30B-A3B-Q6_K | C dei.exe (fijada) | 3.690 | 3.247 | 3.904 | 3.671 | 3.720 | +1.3 |
| Qwen3.6-35B-A3B-Q4_K_M | A llama-bench d812350 | 5.213 | 3.886 | 5.514 | 5.199 | 5.227 | +0.5 |
| Qwen3.6-35B-A3B-Q4_K_M | B llama-bench master | 5.504 | 3.724 | 6.103 | 5.636 | 5.372 | -4.7 |
| Qwen3.6-35B-A3B-Q4_K_M | C dei.exe (fijada) | 5.362 | 3.154 | 6.260 | 4.655 | 6.094 | +30.9 |

## Diferencias (mediana de 6). Nulo: master == d812350 (0 %); su error es |B-A|/A.

| modelo | B vs A % | B vs C % | A v1 vs v2 % | error del nulo (B vs A) % | disparador +15 % (B vs C) | disparador +15 % (B vs A) |
|---|---|---|---|---|---|---|
| Qwen3-30B-A3B-Q6_K | -1.5 | +14.6 | -0.9 | 1.5 | NO | NO |
| Qwen3.6-35B-A3B-Q4_K_M | +5.6 | +2.6 | +0.5 | 5.6 | NO | NO |
