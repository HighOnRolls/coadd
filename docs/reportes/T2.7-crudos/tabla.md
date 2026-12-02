# T2.7 - tabla (calculada por scripts/validar-t27.py)

Base: 5 de 5 pedidos 200 con texto igual a la referencia (128 tokens; total 7276 [7217-7351] ms; primer token 497 [472-526] ms).
Nulo (arranque en frio de `servir` hasta el primer token, 3 veces): 7288 [7261-7326] ms; hasta /health 200: 6812 [6798-6834] ms.

Pausa = hueco maximo entre dos tokens consecutivos que vio el cliente del streaming. `ms_primer_token` es la columna del CSV (recarga + reproceso, no incluye la deteccion). Errores = |medido - predicho| en ms; el nulo predice la pausa = arranque en frio.

| tipo | 3 de 3 terminan (falla / ausencia / siguiente 200) | texto de la falla igual a la ref. | tokens iguales en la falla | ausencia igual | pausa cliente ms (media [rango]) | ms_deteccion | ms_primer_token CSV | deteccion + primer_token | predicho | error predicho | error nulo | gana al nulo | rango predicho cubre | ms_vuelta (CSV) | siguiente usa 3 nodos |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| muerto | 3/3 | 0/3 | 123 [121-127] de 128 (prefijo comun 91 [91-91]) | 3/3 | 2021 [1416-3212] | 342 [188-462] | 2058 [1448-3279] | 2400 [1823-3467] | 1500 (800-4000) | 521 | 5266 | si | 3/3 | 996 [956-1054] | 0/3 |
| congelado | 3/3 | 0/3 | 95 [95-95] de 128 (prefijo comun 93 [93-93]) | 3/3 | 11095 [10959-11202] | 10029 [10004-10062] | 1322 [1212-1516] | 11350 [11216-11578] | 11500 (10500-14000) | 405 | 3807 | si | 3/3 | 457 [440-468] | 3/3 |

Predicciones sobre la vuelta (< 2000 ms) y la deteccion del proceso muerto (< 1000 ms): ver columnas ms_vuelta y ms_deteccion.
- Extra `muerto-x10` rep 1: siguiente 200=True, igual=True, vueltas=1, pasos A=136, pasos B=136; pausa de la falla 1437 ms.
- Extra `muerto-x10` rep 2: siguiente 200=True, igual=True, vueltas=1, pasos A=136, pasos B=136; pausa de la falla 1467 ms.
- Extra muerto rep 3 (recuperacion): 200=True, igual=True, vueltas=1, pasos de B=136.

Detalle por falla (t_disparo, hora fila caida, hora fila vuelta, ventana del pedido siguiente):
- ('muerto', 1, 1796237432337, '1796237437024', '1796237454821', (1796237447672, 1796237453822, 200, 128))
- ('muerto', 2, 1796237458101, '1796237460904', '1796237478819', (1796237471590, 1796237477746, 200, 128))
- ('muerto', 3, 1796237482070, '1796237484862', '1796237575828', (1796237495543, 1796237501693, 200, 128))
- ('congelado', 1, 1796237617969, '1796237629583', '1796237679148', (1796237678675, 1796237686856, 200, 128))
- ('congelado', 2, 1796237689347, '1796237701015', '1796237750333', (1796237749881, 1796237758089, 200, 128))
- ('congelado', 3, 1796237760629, '1796237772224', '1796237821623', (1796237821148, 1796237829318, 200, 128))
