| variante | n | tok/s (muestras) | mediana | vs con repack % | error del nulo (sin = con) % |
|---|---|---|---|---|---|
| DEI con repack | 4 | 4.208, 4.138, 4.125, 4.066 | 4.131 | +0.0 | 0.0 |
| DEI --sin-repack | 4 | 4.164, 4.136, 4.059, 4.158 | 4.147 | +0.4 | 0.4 |
| llama-bench --repack 1 | 1 | 5.317 | 5.317 | +0.0 | 0.0 |
| llama-bench --repack 0 | 1 | 5.387 | 5.387 | +1.3 | 1.3 |

Brecha DEI/llama-bench con repack: -22.3 %
Brecha DEI/llama-bench sin repack: -23.0 %
