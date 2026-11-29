## Parte 2: API contra `generar --especiales` (Q6_K, 64 tokens, temperature 0, mismo prompt con plantilla)
- sin stream #1 == sin stream #2: True; stream (3 corridas) == sin stream: True
- generar (2 corridas) == API, ignorando el salto de linea final que imprime generar: True (longitud 291 caracteres)
- n_prompt de generar: 21; prompt_tokens de la API: 21

| | corridas (tok/s) | mediana | vs generar |
|---|---|---|---|
| `generar` (tps_generacion) | 7.80 / 7.80 | 7.80 | nulo (= generar) |
| API con stream (63 decodes entre primer y ultimo trozo) | 7.93 / 7.87 / 7.93 | 7.93 | +1.6 % |

Tiempo total curl sin stream (64 tokens, incluye prefill): 12.49 / 8.94 s (la 1.a es la primera tras arrancar).

## Parte 4: Q4_K_M por el cable, 2 nodos (corte T1.4 0..=25 / 26..=47, esta sesion) contra 4 nodos (0..=11 + 12..=23 local, 24..=35, 36..=47 en MELINA)
- 2 nodos: tok/s 9.17 / 9.56 / 9.55 (mediana 9.55, min 9.17, max 9.56); ms/token mediana 101.4
- 4 nodos: tok/s 8.97 / 9.02 / 9.01 (mediana 9.01, min 8.97, max 9.02); ms/token mediana 107.5

| | tok/s (mediana) | ms/token | vs 2 nodos |
|---|---|---|---|
| T1.4 (2 nodos, dato publicado) | 9.44 | 105.9 | |
| 2 nodos, esta sesion | 9.55 | 101.4 | nulo (= 2 nodos) |
| 4 nodos | 9.01 | 107.5 | -5.6 % tok/s; +6.1 ms/token por 2 saltos extra = 3.0 ms/salto |

Tokens (32, prompt fijo) 2 nodos == 4 nodos: True (32 tokens)
Prediccion 8,0-9,2 tok/s para 4 nodos: medido 9.01 -> dentro del rango; contra el nulo (= 2 nodos 9.55): error del nulo +6.0 %, error de la prediccion (punto medio 8,6) -4.5 %.
