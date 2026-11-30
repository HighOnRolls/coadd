# Prediccion T1.30 (escrita antes de la primera corrida)

Techo por ancho de banda del NVMe de MELINA: bytes de expertos que no estan en RAM por token / lectura del NVMe. Acierto de cache = RAM de cache / bytes de expertos (reparto parejo = piso; el ruteo real es sesgado, E2: 25 % de expertos aciertan ~62 %).

| caso | acierto de cache (piso) | GB leidos por token | tok/s con 209 MB/s | tok/s con 1814 MB/s |
|---|---|---|---|---|
| M1 (MELINA sola, 36 capas) | 0.17 | 1.58 | 0.13 | 1.15 |
| repartido (MELINA 30 capas) | 0.21 | 1.26 | 0.17 | 1.44 |

Cociente de techos repartido/M1 = 1.26: la PC solo quita 6 de 36 capas al disco de MELINA, asi que el reparto no puede dar 1,5x sobre M1 por este mecanismo (si Opus acierta en >=1,5x, tiene que venir de otra causa: los tirones de mmap, no del ancho de banda).

## Prediccion registrada
- Repartido: central 0,9 tok/s, rango 0,4-1,4 (acierto real mejor que el piso por el sesgo del ruteo, lectura efectiva entre los dos extremos del NVMe).
- M1 (MELINA sola): central 0,7 tok/s, rango 0,3-1,2.
- Cociente repartido/M1: central 1,25, rango 1,1-1,4 (no se cumple el >=1,5x de Opus; se declara asi antes de medir).
- PC sola (modelo en HDD, 148 MB/s): <= 0,09 tok/s (1,6 GB de fallos por token / 148 MB/s); central 0,05, y con 82 IOPS en 4 KiB puede ser peor.
- Modelo nulo: repartido = M1 (cociente 1,0).

No se uso `dei estimar`: no modela mmap con modelo mayor que la RAM (usa el regimen en RAM).
