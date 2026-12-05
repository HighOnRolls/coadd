## memoria_bloques 18-47 (3 vueltas alternadas, archivo frio); media de 3; MB salvo indicacion
| metrica | con prefetch (si) | sin prefetch (no) | prediccion Opus | modelo nulo (= con prefetch) | error prediccion | error nulo |
|---|---|---|---|---|---|---|
| comprometido max | 17077 | 5244 | <= 6183 (base 4647 + 1536) | 17077 | 0 (cumple) | -11833 |
| comprometido max - base | 12430 | 597 | <= 1536 | 12430 | - | -11833 |
| disponible min | 719 | 10283 | (sin dato) | 719 | - | +9564 |
| crecimiento del limite de comprometido (archivo de paginacion) | 1029 | 0 | 0 | 1029 | 0 | -1029 |
| uso de paginacion max (%) | 28.5 | 28.4 | sin crecer | 28.5 | - | - |
| C: libre min (GB) | 79.64 | 81.15 | sin bajar | 79.64 | - | +1.51 |
| tiempo de carga (s) | 4.91 | 0.40 | 1-3 (sin prefetch) | 4.91 | fuera: -0.60 s bajo el rango | -4.51 |

## Nodo real (plan 2 nodos, 18-47 en MELINA, 5 pedidos de 256 tokens)
| ronda | config | prefetch resuelto | tok/s pedido 1 | mediana 2-5 | calentamiento (s) | WS max (MB) | comprometido max (MB) | disp. min (MB) | limite comprometido max (MB) | C: libre min (GB) |
|---|---|---|---|---|---|---|---|---|---|---|
| 1sin | sin tope, auto | no | 0.632 | 3.17 | 131.1 | 10431 | 5426 | 2516 | 16748 | 81.15 |
| 2con | tope 6 GB, auto | no | 1.641 | 5.40 | 47.6 | 6144 | 5295 | 6825 | 16748 | 81.15 |
| 3sinsi | sin tope, --prefetch si (control) | si | 1.43 | 6.29 | 23.5 | 10430 | 8828 | 2590 | 16748 | 81.14 |
| 4sin | sin tope, auto | no | 6.432 | 6.61 | 4.0 | 10431 | 5308 | 2589 | 16748 | 81.14 |
| 5con | tope 6 GB, auto | no | 5.601 | 5.60 | 4.6 | 6144 | 5297 | 6804 | 16748 | 81.14 |

mediana 2-5: sin tope [3.166, 6.606999999999999] ; con tope [5.4030000000000005, 5.5969999999999995]
caida con tope vs 4sin (tibia, sin pedido fallido): 16.8 %  (prediccion Opus: 15-50 %; nulo 'sin cambios' = 0 %)
caida con tope vs media de sin tope (1sin y 4sin): -12.6 %  (prediccion Opus: 15-50 %; nulo 'sin cambios' = 0 %)
WS max con tope: 6144 MB (prediccion <= 6451 MB = 6,3 GB)
