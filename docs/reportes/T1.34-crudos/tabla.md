| corrida | herramienta | modelo | estado | n | media tok/s | min | max |
|---|---|---|---|---|---|---|---|
| 01-lbq-def | lb | Qwen3-30B Q6_K | ok | 3 | 5.037 | 4.952 | 5.120 |
| 02-lbq-nr | lb | Qwen3-30B Q6_K | ok | 3 | 4.895 | 4.629 | 5.079 |
| 03-srvq-def | srv | Qwen3-30B Q6_K | ok | 3 | 5.083 | 4.992 | 5.177 |
| 04-srvq-nr | srv | Qwen3-30B Q6_K | ok | 3 | 5.172 | 4.922 | 5.450 |
| 05-srvq-nrfa | srv | Qwen3-30B Q6_K | ok | 3 | 4.389 | 4.357 | 4.439 |
| 06-deiq-def | dei | Qwen3-30B Q6_K | ok | 3 | 5.267 | 5.200 | 5.400 |
| 07-deiq-sr | dei | Qwen3-30B Q6_K | ok | 3 | 5.367 | 5.300 | 5.500 |
| 08-srvg-nrfa | srv | gpt-oss-120b MXFP4 | ok | 2 | 1.275 | 1.264 | 1.286 |
| 09-srvg-nr | srv | gpt-oss-120b MXFP4 | ok | 2 | 1.325 | 1.321 | 1.330 |
| 10-deig-sr | dei | gpt-oss-120b MXFP4 | ok | 2 | 1.300 | 1.300 | 1.300 |
| 11-lbg-nr | lb | gpt-oss-120b MXFP4 | ok | 2 | 1.876 | 1.857 | 1.894 |
| 12-lbg-def | lb | gpt-oss-120b MXFP4 | ok | 2 | 0.663 | 0.635 | 0.692 |
| 13-srvg-def | srv | gpt-oss-120b MXFP4 | ok | 2 | 0.563 | 0.513 | 0.614 |

| modelo | M1 viejo (llama-bench) | mejor llama.cpp texto real | mejor DEI texto real | M1 nuevo | puerta vieja | puerta nueva | error nulo 'M1 nuevo = M1 viejo' |
|---|---|---|---|---|---|---|---|
| Qwen3-30B Q6_K | 4.640 | 5.172 | 5.367 | 5.367 | 1.51x | 1.30x | 13.5 % |
| gpt-oss-120b MXFP4 | 1.749 | 1.325 | 1.300 | 1.325 | 0.77x | 1.02x | 32.0 % |

Brecha del motor (gpt-oss-120b MXFP4): llama.cpp con texto real le gana a DEI solo por 1.9 %.
