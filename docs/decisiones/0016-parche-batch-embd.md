# ADR-0016: Segundo parche local de llama-cpp-2 (batch con embeddings)
Estado: Aceptada · Fecha: 2026-11-25
## Contexto
T1.1 (bloques de capas, ADR 0015 propuesta) necesita que un bloque reciba el estado oculto del bloque anterior. llama.cpp lo soporta (`llm_graph_input_embd`, `ubatch.embd`: saltea `token_embd`), pero `llama-cpp-2` 0.1.161 solo arma batches de tokens y no expone el puntero del contexto ni el campo `llama_batch`, así que desde afuera del crate no se puede llamar a `llama_decode` con `embd`.
## Decisión
Agregar al vendor `LlamaBatch::new_embd` y `LlamaBatch::add_embd` (código nuevo, mismo estilo que `add`). Sigue vigente ADR 0013; el detalle va en `vendor/llama-cpp-2/PARCHE-DEI.md`. No se toca el código C/C++ de llama.cpp (D17).
## Alternativas descartadas
- Reescribir carga/contexto/decode sobre `llama-cpp-sys-2`: mucho más `unsafe` para una sola función que falta.
## Consecuencias
- Otra pieza que rehacer si se actualiza `llama-cpp-2`. Se quita junto con el parche de ADR 0013 si upstream lo incorpora.
