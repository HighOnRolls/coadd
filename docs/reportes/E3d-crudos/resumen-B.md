# E3d parte B: lecturas de disco de MELINA durante la generacion (gpt-oss-120b, PC 0-6 + MELINA 7-35, sin lote)

Ventana = ultimos 128/tps s de cada pedido; 1 muestra por segundo (contadores del sistema, `_Total` = el disco C: de MELINA). Tamano medio de lectura = suma(bytes/s) / suma(lecturas/s) (ponderado, no promedio de promedios).

| pedido | tok/s | muestras | KiB por lectura (ponderado) | KiB por lectura (media de `Avg. Disk Bytes/Read`) | lecturas/s | GB/s | MB de disco por token | cola de lectura media | cola actual media | RAM libre min (MB) | CPU PC media / max % | cargo/rustc en la PC |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 1.057 | 120 | 48.9 | 38.6 | 2397 | 0.12 | 113 | 0.49 | 0.58 | 204 | 15.9 / 56.9 | 1 |
| 2 | 2.268 | 56 | 49.1 | 47.8 | 5635 | 0.28 | 124 | 0.98 | 1.16 | 174 | 13.8 / 42.2 | 0 |
| 3 | 2.217 | 57 | 49.0 | 47.3 | 5219 | 0.26 | 117 | 0.92 | 0.89 | 219 | 11.8 / 38.3 | 1 |
| 4 | 2.144 | 59 | 49.0 | 46.7 | 4834 | 0.24 | 112 | 0.89 | 0.66 | 192 | 12.9 / 48.7 | 1 |
| 5 | 2.046 | 62 | 48.9 | 40.5 | 2771 | 0.14 | 67 | 0.55 | 0.76 | 210 | 13.5 / 55.9 | 1 |

Todos los pedidos validos juntos: 49.0 KiB por lectura ponderado.
