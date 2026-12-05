| criterio | prediccion (con tope 10 GB) | medido con tope | nulo = sin tope | veredicto |
|---|---|---|---|---|
| working set max | <= 10752 MB | 10240 MB | 10442 MB | cumple, pero el nulo tambien (el bloque 18-35 pesa 9,7 GB: el tope casi no muerde) |
| disponible min | >= 4096 MB | 2218 MB | 2021 MB | NO cumple; igual que el nulo |
| comprometido max | <= 12288 MB | 9522 MB | 11237 MB | cumple, pero el nulo tambien |
| tok/s (media de medianas) | caida 10-40 % (4-6 tok/s) | 6.51 (caida 6.1 %) | 6.93 | NO cumple: caida < 10 %, dentro del ruido entre rondas (2con 6.91, 5con 6.11) |
