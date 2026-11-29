# Diseño: caché de prefijo por sesión (T1.14, sin implementar)

Estado: propuesta. No cambia `PROTOCOLO.md`; los mensajes nuevos se definirían en un ADR + una spec aparte.

## Problema (medido)
Hoy cada pedido a `servir` abre una sesión nueva con KV limpio y reprocesa todo el historial. Medición en `docs/reportes/T1.14-crudos/prefijo-5-turnos.txt` (Qwen3-0.6B Q8_0, dos procesos locales, `prompt_ms` de los `timings` de T1.9, 2 corridas con diferencia < 1 %):

| turno | prompt_tokens | prompt_ms |
|---|---|---|
| 1 | 87 | 488,4 |
| 2 | 118 | 638,7 |
| 3 | 155 | 848,2 |
| 4 | 185 | 997,5 |
| 5 | 207 | 1146,0 |

Ajuste lineal: 5,44 ms/token (intercepto 5,8 ms). El costo del turno crece con el historial; el contenido nuevo de cada turno es una fracción chica.

## Diseño
1. **Sesión con id estable.** `servir` deriva `sesion_id` del prefijo conversacional (hash de los tokens del prompt hasta el último mensaje del asistente) o lo toma de un campo opcional del pedido; el cliente no tiene que saberlo. Un id por conversación, distinto del id de sesión de red de hoy (que muere con cada pedido).
2. **Estado por nodo.** Cada nodo conserva el KV de *sus* capas por `sesion_id` al terminar un pedido (hoy lo libera). Guarda `(sesion_id, n_tokens_validos, hash_del_prefijo)`.
3. **Pedido solo con el sufijo.** El coordinador manda los tokens nuevos y `prefijo_valido = n`: «conservá las primeras n posiciones y procesá estas». El coordinador es la fuente de verdad del hash: compara el prompt nuevo con el último de la sesión y calcula el largo del prefijo común.
4. **Invalidación.** Si el prefijo común es menor que lo guardado (se editó un mensaje, cambió el sistema, cambió `enable_thinking`, regeneración), el nodo recorta el KV a `prefijo_valido` (en atención pura es un `seq_rm` desde esa posición) y sigue desde ahí. Si el nodo no tiene la sesión (reinició, la expulsó el límite) responde «sesión desconocida» y el coordinador reenvía el prompt completo: el caché es una optimización, nunca un requisito de corrección.
5. **Límite de memoria por nodo.** Presupuesto de KV para sesiones inactivas (fracción de la RAM libre medida al arrancar, para que se organice solo), LRU y expiración por inactividad. Bytes por token de KV = `2 · capas_del_nodo · n_kv_heads · d_head · bytes_por_elemento`; el nodo lo informa en `bloque_listo` para que el coordinador sepa cuántas sesiones caben.
6. **Un pedido a la vez** (limitación actual de `servir`): una sola sesión activa; las inactivas viven en el nodo hasta que las expulse el LRU.
7. **Modelos híbridos (Qwen3.6, capas recurrentes/lineales).** El estado recurrente resume todo el prefijo y **no se puede recortar** a una posición anterior. Entonces el nodo guarda un *checkpoint* del estado recurrente (más el KV de las capas de atención) al final de cada turno, indexado por `n_tokens`. Para reusar un prefijo, el coordinador pide restaurar el checkpoint más largo que sea ≤ prefijo común y reprocesa desde ahí. Costo: una copia del estado recurrente por turno retenido (tamaño fijo por capa, independiente del largo); el reuso solo es posible en fronteras de turno, no en cualquier posición. Se retienen los últimos k checkpoints por sesión (k chico).
8. **Fallos.** Nodo que reinicia = sesión desconocida = prompt completo (mismo camino que el primer turno). La reconexión de T1.9 no cambia.

## Ahorro estimado en un chat de 5 turnos
Cálculo con código sobre la tabla (modelo `ms = 5,8 + 5,44 · tokens_procesados`):

- Sin caché: 752 tokens procesados, **4119 ms** de prompt en total.
- Con caché: solo se procesa el sufijo (turno 1 completo: 87; luego 31, 37, 30, 22 tokens) = 207 tokens, **≈ 1155 ms** → ahorro ≈ **72 %** del tiempo de prompt (3,6× menos tokens de prefill).

Salvedades (hipótesis, no medidas): (a) el sufijo es `prompt_tokens[i] − prompt_tokens[i−1]`, que incluye la respuesta anterior del asistente; con caché esa respuesta ya estaría en el KV (si el texto re-tokenizado coincide), así que el ahorro real sería igual o algo mayor; (b) el modelo lineal sale de prompts de 87–207 tokens; en prompts largos la atención cuadrática hace crecer el ahorro; (c) no incluye el costo de red ni el de copiar checkpoints en modelos híbridos; (d) en un MoE grande repartido por internet el costo por token es otro: hay que re-medir antes de prometer una cifra.

## Fuera de alcance
Compartir prefijos entre sesiones distintas (p. ej. el mismo mensaje de sistema), caché en disco y sesiones concurrentes.
