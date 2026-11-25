# ADR-0015: Unidad de reparto — pipeline por bloques de capas (cierra D5)
Estado: Aceptada (usuario, 2026-11-25) · Redacción: Opus
## Contexto
El plan maestro (sección 8, D5) proponía un reparto **mixto**: capas densas y atención en el nodo que inicia, expertos repartidos entre nodos. La fase 0 midió otra cosa:
- Repartir **por capas** funciona: T0.7 (OLMoE, 4 configuraciones por RPC) y la sesión única del 2026-11-24 (Qwen3-30B-A3B Q4_K_M: M9 por cable 7,29 tok/s contra 5,24 de la mejor máquina sola, M1).
- Repartir **expertos** obliga a por lo menos un viaje de ida y vuelta por capa MoE y por token. Con Qwen3-30B-A3B (48 capas) y el RTT de Wi-Fi de la sesión (5 ms, mediana de `ping-200`), eso son ≥ 240 ms por token solo de red, contra 1 RTT por token en un pipeline de 2 nodos. Es la candidata C6 del desarme de velocidad: sobrevive solo como modo LAN por cable.
- Las activaciones entre capas son chicas: `hidden_size` × 4 B = 8 KiB por token con Qwen3-30B-A3B (2048, `sim/modelos/fuentes/qwen3-30b-a3b.config.json`). Lo caro de mover son los pesos, no las activaciones.
## Decisión
1. La unidad de reparto es un **bloque de capas contiguas** por nodo (pipeline). El tamaño de cada bloque es proporcional a la capacidad del nodo (RAM útil y velocidad medida).
2. El **nodo que inicia** (origen) tiene el embedding de tokens y el primer bloque. El **último nodo** tiene la norma final, la cabeza de salida y **el muestreo**: devuelve el id del token (4 B), nunca los logits (600 KB con Qwen3-30B-A3B).
3. Repartir expertos **dentro de una capa** queda como modo opcional, solo cuando una capa sola no entra en ningún nodo o en LAN por cable. No entra en la fase 1.
## Alternativas descartadas
- Mixto (propuesta original de D5): ≥ 1 RTT por capa MoE; en Wi-Fi o internet es peor que el pipeline por un factor del orden del número de capas.
- Por experto puro: mismo problema y además el nodo origen tiene que juntar resultados de todos los nodos en cada capa.
## Consecuencias
- Un pedido solo no se acelera por paralelismo: cada nodo espera al anterior. La ganancia viene de (a) que el modelo entra en RAM repartida en vez de leerse del disco y (b) varios pedidos a la vez llenan el pipeline (T0.8b).
- **Reemplaza en parte a ADR 0004** (GGUF partido por experto + manifiesto): no es lo que se necesita en la fase 1: hace falta cargar **un rango de capas** de un GGUF. Se propone un ADR que lo reemplace en parte: manifiesto con hash por tensor (o por bloque) y carga por rango. Hasta entonces, la fase 1 verifica el sha256 del GGUF entero.
- El módulo 07 (Expert Router) en la fase 1 es un **planificador de bloques**: asigna rangos de capas a nodos.
- **Riesgo principal:** llama.cpp no expone "ejecutá las capas i..j con este estado oculto de entrada". Resuelto por T1.1 (GGUF por bloque, entrada por `embd`, captura con `cb_eval`; parche ADR 0016) y T1.1b (bloques sin cabeza: sobrecosto de partir en bloques dentro del ruido, numérica idéntica al modelo entero).
