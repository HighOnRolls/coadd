# E3a: resumen de la traza de ruteo (gpt-oss-120b, MELINA)

Prompts: codigo-rust (prompt 264 tok, generados 128), datos (prompt 355 tok, generados 128), dialogo (prompt 285 tok, generados 128), matematica (prompt 401 tok, generados 128), prosa-en (prompt 281 tok, generados 128), prosa-es (prompt 243 tok, generados 128). Capas trazadas: 36; expertos por capa: 128; k = 4.

Una unidad (capa, experto) = gate+up+down = 13219200 B (13.22 MB); franja = 4406400 B.

## Por capa (tokens generados; media entre prompts)

| capa | distintos | cubren 50 % | cubren 80 % | cubren 95 % | repeticion token a token |
|---|---|---|---|---|---|
| 0 | 97.3 | 16.7 | 44.2 | 74.2 | 13.0 % |
| 1 | 88.0 | 15.5 | 39.2 | 66.5 | 16.5 % |
| 2 | 73.5 | 10.7 | 28.3 | 51.8 | 24.4 % |
| 3 | 76.0 | 11.0 | 29.5 | 54.8 | 21.7 % |
| 4 | 71.5 | 10.0 | 28.0 | 50.0 | 28.4 % |
| 5 | 76.8 | 11.5 | 31.7 | 55.5 | 23.7 % |
| 6 | 78.0 | 13.0 | 33.5 | 57.7 | 23.9 % |
| 7 | 78.8 | 14.3 | 35.7 | 58.7 | 23.6 % |
| 8 | 72.8 | 11.8 | 30.8 | 52.2 | 28.1 % |
| 9 | 65.3 | 10.8 | 26.3 | 46.3 | 29.6 % |
| 10 | 60.3 | 8.5 | 22.0 | 41.2 | 36.6 % |
| 11 | 47.5 | 6.2 | 15.7 | 31.0 | 43.1 % |
| 12 | 51.7 | 6.7 | 18.2 | 34.2 | 42.9 % |
| 13 | 52.0 | 7.2 | 18.5 | 35.0 | 40.2 % |
| 14 | 64.0 | 11.0 | 26.8 | 45.5 | 29.4 % |
| 15 | 66.0 | 12.2 | 30.0 | 49.0 | 27.1 % |
| 16 | 64.0 | 9.0 | 25.2 | 44.7 | 36.6 % |
| 17 | 62.0 | 9.5 | 25.7 | 44.2 | 33.3 % |
| 18 | 72.7 | 11.3 | 30.0 | 52.3 | 25.4 % |
| 19 | 73.2 | 11.3 | 29.7 | 53.3 | 25.7 % |
| 20 | 72.5 | 11.2 | 29.7 | 51.8 | 24.2 % |
| 21 | 61.8 | 9.5 | 25.0 | 43.5 | 34.5 % |
| 22 | 66.0 | 9.5 | 26.7 | 47.2 | 31.2 % |
| 23 | 62.2 | 8.5 | 23.0 | 41.8 | 38.7 % |
| 24 | 60.7 | 6.8 | 20.8 | 41.3 | 37.4 % |
| 25 | 65.2 | 8.8 | 23.3 | 44.7 | 36.5 % |
| 26 | 60.0 | 8.2 | 21.5 | 40.5 | 37.9 % |
| 27 | 61.3 | 8.5 | 22.3 | 42.3 | 34.9 % |
| 28 | 63.2 | 7.0 | 21.2 | 43.3 | 40.0 % |
| 29 | 67.2 | 9.2 | 24.5 | 46.5 | 37.4 % |
| 30 | 63.7 | 8.3 | 22.3 | 43.0 | 33.4 % |
| 31 | 74.3 | 10.7 | 29.3 | 53.8 | 28.1 % |
| 32 | 64.7 | 7.5 | 22.2 | 44.2 | 33.4 % |
| 33 | 58.5 | 7.3 | 20.0 | 38.5 | 34.3 % |
| 34 | 58.7 | 8.8 | 21.5 | 39.2 | 27.5 % |
| 35 | 52.2 | 8.0 | 20.8 | 37.0 | 29.7 % |
| **media** | 66.8 | 9.9 | 26.2 | 47.1 | 30.9 % |

Bytes por token si nada estuviera en RAM: modelo entero 36 capas x 4 x 13.22 MB = 1.904 GB; bloque 21-35 = 0.793 GB.

## Simulacion: bloque 21-35, 10 GB de RAM (tronco ~0.50 GB, quedan 718 de 1920 unidades = 37.4 %)

Cache fria al empezar cada prompt; se cuentan aciertos solo en tokens generados.

| politica | aciertos | MB a leer por token (bloque) |
|---|---|---|
| nulo: conjunto fijo al azar | 37.7 % | 494 |
| (i) LRU de unidades | 90.7 % | 74 |
| (ii) fijar los mas frecuentes (elegidos con los otros prompts) | 58.5 % | 329 |
| (ii) fijar los mas frecuentes (cota: del mismo prompt) | 96.4 % | 29 |
| (iii) expertos del token anterior | 34.2 % | 522 |
| sin cache | 0 % | 793 |

