# ADR-0021: Rumbo y foco después de la puerta 1
Estado: Propuesta (Opus, 2026-12-01) · decisiones tomadas con el usuario el 29 y 30/11 · revisión pendiente
## Contexto
La puerta 1 pasó con 1,34× (ADR-0020). Al mismo tiempo apareció un competidor directo, **mesh-llm** (Apache-2.0, motor Skippy), con mucha más ingeniería, pero pensado para GPU. Medido en estas dos PCs (T1.29): **no reparte Qwen3-30B en ninguna de 4 combinaciones**. Con solo CPU anuncia 0 GB de capacidad (`missing_vram`); con las GPUs (RX 460 de 4 GB y la iGPU de MELINA) lo rechaza por falta de capacidad. Su planificador exige que los pesos entren en 0,75 × la RAM. DEI en las mismas máquinas: Q6 7,00 y Q4 8,59 tok/s.
## Decisión
1. **Rumbo (29/11):** "corré modelos que tu máquina no puede correr bien sola, con lo que vos y tu gente ya tienen".
2. **Foco (30/11), en este orden:**
   1. modelos **más grandes que la RAM sumada**, en PCs comunes con CPU;
   2. **prefetch y caché de expertos** — el 1/12 el usuario lo pasó a **proyecto aparte** (ADR-0022); dentro de DEI solo queda la relación RAM / forma de repartir;
   3. **números honestos** como marca (ADR-0020).
3. **Posicionamiento:** "abierto en código, cerrado en hardware" no es nuestra frase sobre nosotros, es la crítica a mesh-llm; se publica solo con datos medidos (T1.29 + el control de DEI) y revisión del usuario.
4. **Modelo base candidato:** Qwen3.6-35B-A3B (con MTP), sin cerrar; gpt-oss-120b queda como modelo de demostración del caso "el doble de la RAM sumada".
5. **Prestar RAM con tope:** un nodo nunca entrega toda su memoria; el tope lo fija el dueño.
## Alternativas descartadas
- Competir con mesh-llm en GPU o en cantidad de funciones: pierde; su ventaja es estructural.
- Ser compatibles con su red: su protocolo cambia cada pocas semanas y no es público estable (análisis del 30/11); solo se considera una pasarela OpenAI para comparar.
## Consecuencias
- DEI se concentra en lo que ya tiene y ya llama la atención: modelos más grandes que la RAM sumada, repartidos y medidos con honestidad. Lo especulativo (localidad, prefetch, caché de expertos) se impulsa como proyectos aparte.
- Riesgo: si llama.cpp o mesh-llm agregan paginación de expertos en CPU, la ventaja se achica; empujar hacia modelos ≥ 2× la RAM y medir antes de publicar.
