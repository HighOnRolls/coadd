# T0.8 - Simulador de dos nodos

Solo hechos y supuestos marcados; la interpretacion la hace quien lee. Generado por `dei simular` (no editar a mano).

- Semilla: 8 · corridas por escenario: 2000 · commit: `fd0b6f3626031367a68111b314acdeb26f8c8c5b` · sha256 de `sim/calibracion.json`: `eddc9c0b4a5b4572b2c17e3ac40b043472ebd341ffe5a694afc7df3ff35c6f4f`
- Ajustes (cada uno con un solo dato): viajes por token del RPC = 1,9243; p_despertar sin latido = 0,07104

## 1. Calibracion y validacion

Error = (predicho - medido) / medido. Medido y predicho en tokens/s (pp512 = tokens del prompt / tiempo de prefill sin pipeline). "Red implicita" = tiempo medido (o predicho) menos el computo puro del mismo reparto: ms por token en tg128, ms del prefill entero en pp512.

| Escenario | Config | Metrica | Tipo | Medido (origen) | Predicho | Error | Criterio | Red implicita ms (medida / predicha) |
| --- | --- | --- | --- | ---: | ---: | ---: | --- | ---: |
| cal-M3-sesion | M3_sesion | tg128 (tok/s) | ajuste | 16,24 (resumen) | 16,24 | +0,00 % | - | 19,8 / 19,8 |
| cal-M3-sesion | M3_sesion | pp512 (tok/s) | validacion | 77,75 (resumen) | 97,96 | +26,00 % | - | 1771,0 / 412,0 |
| val-M4-sesion | M4_sesion | tg128 (tok/s) | validacion | 16,64 (resumen) | 16,16 | -2,85 % | ±10 %: dentro | 18,0 / 19,8 |
| val-M4-sesion | M4_sesion | pp512 (tok/s) | validacion | 86,93 (resumen) | 108,98 | +25,36 % | ±10 %: FUERA | 1603,5 / 412,0 |
| val-M4-sesion | M4_sesion (nulo: tg de M3_sesion) | tg128 (tok/s) | modelo_nulo | 16,64 (resumen) | 16,24 | -2,39 % | ±10 %: dentro | 0,0 / 0,0 |
| cal-B-maximo | B_maximo | tg128 (tok/s) | control | 16,80 (crudo) | 16,24 | -3,37 % | - | 17,7 / 19,8 |
| cal-B-maximo | B_maximo | pp512 (tok/s) | control | 76,16 (crudo) | 97,96 | +28,63 % | - | 1908,5 / 412,0 |
| cal-B-original | B_original | tg128 (tok/s) | ajuste | 14,95 (resumen) | 14,95 | +0,00 % | - | 25,1 / 25,1 |
| cal-B-original | B_original | pp512 (tok/s) | validacion | 76,20 (resumen) | 82,86 | +8,74 % | - | 1904,3 / 1364,5 |
| val-C | C | tg128 (tok/s) | validacion (no independiente (otro mecanismo)) | 18,72 (crudo) | 14,82 | -20,86 % | ±15 %: FUERA | 11,1 / 25,1 |
| val-C | C | pp512 (tok/s) | validacion (no independiente (otro mecanismo)) | 133,96 (crudo) | 99,95 | -25,39 % | ±15 %: FUERA | 64,1 / 1364,5 |

## Escenario 1

### principal-sola - Todo en la principal (config A)

Medido en T0.7/T0.4: 41,11 ms/token.

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| principal-sola | 41,1 | 41,1 | 41,1 | 24,33 | sin red | 8,78 | 8,78 | +22,33 / +22,33 |

### melina-sola - Todo en MELINA (config D)

Medido en T0.7/T0.4: 42,36 ms/token.

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| melina-sola | 42,4 | 42,4 | 42,4 | 23,61 | sin red | 7,62 | 7,62 | +21,61 / +21,61 |


## Escenario 2

### rpc-wifi-original - RPC por capas, Wi-Fi original (reproduce B por construccion: es el ajuste)

Medido en T0.7/T0.4: 66,90 ms/token.

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rpc-wifi-original | 66,7 | 71,5 | 66,9 | 14,98 | 0,52 | 12,23 | 12,85 | +12,98 / +11,99 |

### rpc-wifi-original-con-rafagas - Ídem pero sin p_despertar y con las rafagas de Poisson de los datos (1 rafaga en 200 pings: la tasa es solo indicativa). Muestra que esa tasa no es compatible con B medido

Medido en T0.7/T0.4: 66,90 ms/token.

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rpc-wifi-original-con-rafagas | 82,1 | 101,0 | 82,2 | 12,18 | 0,52 | 14,40 | 16,83 | +10,18 / +7,90 |


## Escenario 3

### rpc-latido - RPC por capas con latido (sin despertares)

Medido en T0.7/T0.4: 66,90 ms/token.

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rpc-latido | 57,4 | 58,1 | 57,4 | 17,41 | 0,52 | 10,97 | 11,05 | +15,41 / +15,22 |


## Escenario 4

### propio-latido - Protocolo propio (1 viaje por pasada) con latido, prefill sin pipeline

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| propio-latido | 51,2 | 51,6 | 51,2 | 19,55 | 1,00 | 10,16 | 10,22 | +17,55 / +17,38 |


## Escenario 5

### propio-latido-pipeline - Ídem + prefill en pipeline (trozos de 64 tokens)

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| propio-latido-pipeline | 51,2 | 51,6 | 51,2 | 19,55 | 1,00 | 8,53 | 8,58 | +17,55 / +17,38 |


## Escenario 6

### propio-adivinar - Ídem + adivinar tokens (tokens por pasada x D)

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| tokens/pasada 1, D 2 | 108,3 | 108,7 | 108,3 | 9,23 | 1,00 | 15,84 | 15,90 | +7,23 / +7,20 |
| tokens/pasada 1, D 4 | 121,5 | 121,9 | 121,5 | 8,23 | 1,00 | 17,53 | 17,59 | +6,23 / +6,20 |
| tokens/pasada 1.3, D 2 | 83,8 | 84,1 | 83,8 | 11,94 | 1,30 | 12,70 | 12,75 | +9,94 / +9,89 |
| tokens/pasada 1.3, D 4 | 94,0 | 94,3 | 94,0 | 10,64 | 1,30 | 14,01 | 14,06 | +8,64 / +8,60 |
| tokens/pasada 1.7, D 2 | 64,3 | 64,6 | 64,3 | 15,55 | 1,70 | 10,21 | 10,25 | +13,55 / +13,48 |
| tokens/pasada 1.7, D 4 | 72,1 | 72,5 | 72,1 | 13,86 | 1,70 | 11,21 | 11,25 | +11,86 / +11,80 |
| tokens/pasada 2.2, D 2 | 49,9 | 50,2 | 49,9 | 20,03 | 2,20 | 8,37 | 8,40 | +18,03 / +17,92 |
| tokens/pasada 2.2, D 4 | 56,0 | 56,3 | 56,0 | 17,86 | 2,20 | 9,15 | 9,18 | +15,86 / +15,77 |


## Escenario 7

### cortes - Todos los cortes de capas 1..15 (primeras k capas en la principal, el resto y la salida en MELINA), protocolo propio con latido

| Corte | ms/token p50 | p95 | tok/s (p50) | Prefill pipeline p50 (ms) | Prefill sin pipeline p50 (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 capas en principal | 51,7 | 52,1 | 19,35 | 2264,1 | 3071,7 |
| 2 capas en principal | 51,6 | 52,0 | 19,38 | 2178,7 | 3149,1 |
| 3 capas en principal | 51,5 | 52,0 | 19,41 | 2093,3 | 3226,5 |
| 4 capas en principal | 51,5 | 51,9 | 19,43 | 2007,9 | 3303,9 |
| 5 capas en principal | 51,4 | 51,8 | 19,46 | 1922,6 | 3381,3 |
| 6 capas en principal | 51,3 | 51,7 | 19,49 | 1837,2 | 3458,7 |
| 7 capas en principal | 51,2 | 51,7 | 19,52 | 1849,8 | 3536,0 |
| 8 capas en principal | 51,2 | 51,6 | 19,55 | 1979,7 | 3613,4 |
| 9 capas en principal | 51,1 | 51,5 | 19,58 | 2135,5 | 3690,8 |
| 10 capas en principal | 51,0 | 51,4 | 19,60 | 2323,4 | 3768,2 |
| 11 capas en principal | 50,9 | 51,4 | 19,63 | 2511,3 | 3845,6 |
| 12 capas en principal | 50,9 | 51,3 | 19,66 | 2699,3 | 3923,0 |
| 13 capas en principal | 50,8 | 51,2 | 19,69 | 2887,2 | 4000,4 |
| 14 capas en principal | 50,7 | 51,1 | 19,72 | 3075,1 | 4077,7 |
| 15 capas en principal | 50,6 | 51,1 | 19,75 | 3263,0 | 4155,1 |
- Corte con menos ms/token (p50): 15 capas en principal
- Corte con menos tiempo de prefill en pipeline (p50): 6 capas en principal
- Corte con menos tiempo de prefill sin pipeline (p50): 1 capas en principal


## Escenario 8

### sensibilidad-red - Sensibilidad del escenario 6 (D = 4, 1,7 tokens por pasada): RTT despierto x {0,5; 1; 2; 4} y ancho de banda 20/50/100 Mbps

| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| tokens/pasada 1.7, D 4, RTT x0.5, 20 Mbps | 81,8 | 82,0 | 81,8 | 12,22 | 1,70 | 12,70 | 12,72 | +10,22 / +10,20 |
| tokens/pasada 1.7, D 4, RTT x0.5, 50 Mbps | 70,1 | 70,3 | 70,1 | 14,26 | 1,70 | 10,95 | 10,97 | +12,26 / +12,23 |
| tokens/pasada 1.7, D 4, RTT x0.5, 100 Mbps | 66,2 | 66,4 | 66,2 | 15,10 | 1,70 | 10,39 | 10,41 | +13,10 / +13,06 |
| tokens/pasada 1.7, D 4, RTT x1, 20 Mbps | 83,8 | 84,1 | 83,8 | 11,93 | 1,70 | 12,96 | 13,00 | +9,93 / +9,89 |
| tokens/pasada 1.7, D 4, RTT x1, 50 Mbps | 72,1 | 72,5 | 72,1 | 13,86 | 1,70 | 11,21 | 11,25 | +11,86 / +11,80 |
| tokens/pasada 1.7, D 4, RTT x1, 100 Mbps | 68,3 | 68,6 | 68,3 | 14,65 | 1,70 | 10,65 | 10,69 | +12,65 / +12,58 |
| tokens/pasada 1.7, D 4, RTT x2, 20 Mbps | 87,8 | 88,5 | 87,8 | 11,38 | 1,70 | 13,48 | 13,56 | +9,38 / +9,30 |
| tokens/pasada 1.7, D 4, RTT x2, 50 Mbps | 76,2 | 76,8 | 76,2 | 13,13 | 1,70 | 11,74 | 11,82 | +11,13 / +11,02 |
| tokens/pasada 1.7, D 4, RTT x2, 100 Mbps | 72,3 | 72,9 | 72,3 | 13,84 | 1,70 | 11,17 | 11,25 | +11,84 / +11,72 |
| tokens/pasada 1.7, D 4, RTT x4, 20 Mbps | 95,9 | 97,1 | 95,9 | 10,43 | 1,70 | 14,52 | 14,68 | +8,43 / +8,29 |
| tokens/pasada 1.7, D 4, RTT x4, 50 Mbps | 84,2 | 85,5 | 84,2 | 11,87 | 1,70 | 12,78 | 12,94 | +9,87 / +9,70 |
| tokens/pasada 1.7, D 4, RTT x4, 100 Mbps | 80,3 | 81,6 | 80,3 | 12,45 | 1,70 | 12,21 | 12,37 | +10,45 / +10,26 |

## Supuestos

- Ancho de banda por defecto 50 Mbps: no se midio (el enlace nominal del Wi-Fi era 433,3 Mbps); se barre 20/50/100.
- Bytes por salto = n_embd x 4 (f32) x tokens de la pasada; la vuelta al origen se cuenta como un salto mas. El RPC de llama.cpp tambien devuelve los logits al cliente: no esta modelado.
- t_lote de MELINA: no se midio; se aplica la proporcion t_lote(b) / t_lote(1) de la principal a ms_token_tg de MELINA (SUPUESTO). t_lote(1) de la principal (llama-bench -p 1) difiere de su tg128; con b = 1 el simulador usa siempre ms_token_tg.
- t_lote se midio con el contexto vacio; con 300 tokens de contexto la atencion cuesta algo mas.
- tokens_por_pasada = 1,70 es el valor simulado de T0.6, no medido en una generacion real.
- El latido no tiene costo propio en el simulador (ni tiempo ni bytes).
- RTT: se usan los pings principal -> MELINA de T0.7 como RTT por viaje; despierto = ping en caliente, dormido = ping en frio de la misma condicion de Wi-Fi.
- La salida cuenta como 1/17 del modelo; en T0.5 la salida pesaba 8,8 % del tiempo de la generacion (tiempos-capa-DESKTOP-3HOB43F.json).
- Prefill en pipeline: los RTT del anillo se pagan una sola vez; el enlace es una etapa propia.
