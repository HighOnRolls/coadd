| ronda | brazo | tok/s pedidos 2-5 (mediana) | MB leidos de disco por pedido (mediana 2-5) | working set GB |
|---|---|---|---|---|
| 1 | sin | 1.955 | 33107 | 13.1 |
| 2 | con | 2.243 | 32859 | 13.2 |
| 3 | con | 2.203 | 32965 | 13.3 |
| 4 | sin | 2.204 | 33011 | 13.2 |
| 5 | sin | 1.907 | 31758 | 13.2 |
| 6 | con | 1.907 | 32531 | 13.2 |
| 7 | sig | 1.155 | 173603 | 13.3 |

- Brazo sin: n=3, mediana de rondas 1.955 tok/s (rondas: 1.955, 2.204, 1.907)
- Brazo con: n=3, mediana de rondas 2.203 tok/s (rondas: 2.243, 2.203, 1.907)
- Brazo sig: n=1, mediana de rondas 1.155 tok/s (rondas: 1.155)
- Brazo sig (exploratorio, n=1): 1.155 tok/s
- Cociente con/sin = 1.127 (+12.7 %); nulo = 1,000; puerta >= 1,150 -> NO PASA
