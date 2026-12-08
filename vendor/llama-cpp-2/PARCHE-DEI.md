# Parche local de DEI sobre llama-cpp-2 0.1.161

Fuente original: crate `llama-cpp-2` 0.1.161 de crates.io (repo https://github.com/utilityai/llama-cpp-rs, commit `e7af607ebd5ec2932709ef918c17cca2f9b0fce4`). Licencia: MIT OR Apache-2.0 (los textos `LICENSE-MIT` y `LICENSE-APACHE` se copiaron de ese commit, porque el paquete publicado no los incluye).

Qué cambia respecto del original:

- `.cargo-ok` no se copió (es un marcador de cargo).
- Un solo cambio de código, en `src/context/params/get_set.rs`: el método `LlamaContextParams::with_cb_eval`, que asigna `cb_eval` y `cb_eval_user_data` de `llama_context_params`. Está marcado con `// DEI:`.
- Segundo cambio (T1.31, ADR 0019), en `src/model/params.rs`: `LlamaModelParams::with_use_extra_bufts`, que asigna `use_extra_bufts` de `llama_model_params` (false = sin repack, los pesos quedan en mmap). Marcado con `// DEI:`.
- Este archivo.

Por qué: ver `docs/decisiones/0013-parche-llama-cpp-2.md`.

Nota de seguridad: `LlamaContextParams` declara `Send` y `Sync` con el argumento de que no se pueden fijar punteros. Con este parche sí se puede; por eso `with_cb_eval` es `unsafe` y exige que `user_data` sea válido y usable desde otros hilos mientras viva el contexto.

## Diff exacto

```diff
diff --git a/src/context/params/get_set.rs b/src/context/params/get_set.rs
--- a/src/context/params/get_set.rs
+++ b/src/context/params/get_set.rs
@@ -728,4 +728,23 @@ impl LlamaContextParams {
     pub fn kv_unified(&self) -> bool {
         self.context_params.kv_unified
     }
+
+    // DEI: parche local (ver PARCHE-DEI.md y ADR 0013). Upstream 0.1.161 no expone cb_eval.
+    /// Instala el callback de evaluacion de ggml (`cb_eval`) y su puntero de usuario.
+    ///
+    /// # Safety
+    ///
+    /// `user_data` tiene que seguir siendo valido (y accesible desde los hilos de ggml)
+    /// mientras viva el contexto creado con estos parametros, y `cb` no puede propagar
+    /// panicos hacia C.
+    #[must_use]
+    pub unsafe fn with_cb_eval(
+        mut self,
+        cb: llama_cpp_sys_2::ggml_backend_sched_eval_callback,
+        user_data: *mut std::ffi::c_void,
+    ) -> Self {
+        self.context_params.cb_eval = cb;
+        self.context_params.cb_eval_user_data = user_data;
+        self
+    }
 }
```

## Cómo rehacerlo al actualizar llama-cpp-2

1. Copiar la versión nueva a `vendor/llama-cpp-2/` (con `LICENSE-MIT` y `LICENSE-APACHE` del repo upstream si el paquete no los trae).
2. Aplicar el diff de arriba (si la versión nueva ya tiene `with_cb_eval`, borrar el parche).
3. Actualizar este archivo y `THIRD_PARTY.md`.

## Segundo cambio (T1.1, ADR 0016)

En `src/llama_batch.rs`: `LlamaBatch::new_embd` y `LlamaBatch::add_embd`, marcados con `// DEI:`. Crean y llenan un batch de filas de embedding (`llama_batch_init` con `embd > 0`) en vez de tokens; upstream 0.1.161 solo permite tokens y el campo `llama_batch` es `pub(crate)`. Es código nuevo que copia la forma de `add`; no cambia ninguna función existente.

## Tercer cambio (Q4.1)

En `src/timing.rs`: `LlamaTimings::new` completa los campos nuevos `n_reallocs_same` y `n_reallocs_diff` de `llama_perf_context_data` con 0 (aparecen en llama.cpp b11886 o posterior). Es lo unico que hubo que adaptar en los bindings al subir el vendor.

## Q4.4: ajustes a la API de llama.cpp b13043

llama.cpp b13043 quito las funciones deprecadas y el campo `defrag_thold`. En `src/model.rs` y `src/context/session.rs`: `llama_n_ctx_train`→`llama_model_n_ctx_train`, `llama_n_embd`→`llama_model_n_embd`, `llama_load_model_from_file`→`llama_model_load_from_file`, `llama_new_context_with_model`→`llama_init_from_model`, `llama_free_model`→`llama_model_free`, `llama_{save,load}_session_file`→`llama_state_{save,load}_file`, `llama_get_state_size`→`llama_state_get_size`, `llama_copy_state_data`→`llama_state_get_data` (con `get_state_size()` como tamano) y `llama_set_state_data`→`llama_state_set_data` (con `src.len()`). En `src/context/params/get_set.rs` se borraron `with_defrag_thold`/`defrag_thold` (el campo ya no existe; nadie los usaba). En `llama-cpp-sys-2/wrapper_common.cpp`, `common_fit_params` recibe un `std::vector<std::string>` de rutas.
