## Puerta de gpt-oss-120b en una sola sesion (128 tokens, prompt real de T1.34, orden rotado)

| config | n | por vuelta (tok/s) | media | min | max |
|---|---|---|---|---|---|
| R repartido (PC 0-5 + MELINA 6-35) | 3 | 1.737, 1.576, 1.646 | 1.653 | 1.576 | 1.737 |
| S1 MELINA sola, llama-server sin repack | 3 | 1.198, 1.180, 1.159 | 1.179 | 1.159 | 1.198 |
| S2 MELINA sola, DEI `--sin-repack` | 3 | 1.200, 1.200, 1.100 | 1.167 | 1.100 | 1.200 |

**Puerta = media R / mejor media de S (S1) = 1.653 / 1.179 = 1.402x**; rango 1.315x (min R / max S) a 1.499x (max R / min S).

| modelo | puerta | error % |
|---|---|---|
| medido | 1.402x | - |
| prediccion de Opus (1,38x; rango 1,28-1,48) | 1.38x | 1.6 |
| nulo (repartido = MELINA sola) | 1,00x | 28.7 |

Prediccion de R: 1.85 (medido 1.653, error 11.9 %); mejor S: 1.34 (medido 1.179, error 13.7 %).

Criterio del titular (lo decide Opus): media >= 1,30x: si; rango inferior >= 1,20x: si. Prediccion dentro de su rango 1,28-1,48: si. La prediccion le gana al nulo: si.

Fuente de tok/s de S2: 1 decimal de DEI.

### Primeras 20 palabras

| corrida | tok/s | texto |
|---|---|---|
| R-v1 | 1.737 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| S1-v1 | 1.198 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| S2-v1 | 1.200 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| R-v2 | 1.576 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| S1-v2 | 1.180 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| S2-v2 | 1.200 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| R-v3 | 1.646 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| S1-v3 | 1.159 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
| S2-v3 | 1.100 | In the heart of the ancient, mist-wrapped mountains of Eldoria, where the peaks pierced the clouds like the spires of |
