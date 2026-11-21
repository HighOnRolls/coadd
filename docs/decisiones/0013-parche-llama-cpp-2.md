# ADR-0013: Parche local de llama-cpp-2
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
T0.5 necesita el callback de evaluación de llama.cpp (`cb_eval`) para medir el tiempo por capa y registrar qué expertos elige el router. `llama-cpp-2` =0.1.161 (la última publicada) no lo expone: `LlamaContextParams` y `LlamaModel` no dan acceso a sus campos crudos, y no existe `with_cb_eval`. `llama-cpp-sys-2` sí tiene `ggml_backend_sched_eval_callback`, `cb_eval` y `cb_eval_user_data`.
## Decisión
Copiar `llama-cpp-2` 0.1.161 a `vendor/llama-cpp-2/` y reemplazar el crate con `[patch.crates-io]`. El único cambio es `LlamaContextParams::with_cb_eval` (`unsafe`), marcado con `// DEI:` y documentado con su diff exacto en `vendor/llama-cpp-2/PARCHE-DEI.md`. `vendor/` queda fuera del workspace (`exclude`) para que fmt, clippy y el hook no revisen código ajeno. Todo el `unsafe` que usa el callback vive en `dei-ggml`.
## Alternativas descartadas
- Reescribir carga, contexto y decode con `llama-cpp-sys-2` directo: mucho más código y más `unsafe` para una sola función que falta. Se revisará con la decisión D17 (grafos propios de ggml), que sigue abierta; este parche no la prejuzga.
- Esperar una versión de `llama-cpp-2` con `cb_eval`: no hay fecha y T0.6 depende de las trazas.
## Consecuencias
- Mantenemos una copia local de un crate ajeno (misma licencia, MIT OR Apache-2.0). Actualizar `llama-cpp-2` pasa a ser rehacer el parche.
- `LlamaContextParams` sigue declarándose `Send + Sync`; con el parche eso ya no es automático, por eso `with_cb_eval` es `unsafe` y exige que `user_data` viva más que el contexto.
## Cómo quitar el parche
Borrar la sección `[patch.crates-io]` y `exclude` del `Cargo.toml` raíz, borrar `vendor/llama-cpp-2/`, y reemplazar en `dei-ggml` el uso de `with_cb_eval` (o actualizar a una versión de `llama-cpp-2` que ya lo tenga).
