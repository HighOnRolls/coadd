# Errores en T0.8b

Cada punto: qué pasó · causa · cómo se detectó · regla. «Ninguna» = no existe una regla que lo cubra; entonces va una propuesta. «Proyecto» = `CLAUDE.md` del repo.

1. **`Get-Process | Sort CPU` no da porcentaje de CPU.**
   - Causa: la propiedad `CPU` de `Get-Process` son segundos de CPU acumulados desde que arrancó el proceso (el primer proceso de la lista tenía 2596 s). El paso 0 de la spec pide «top 10 por CPU» para detectar carga externa por encima de 20 %.
   - Detección: al leer la tabla, los valores no podían ser porcentajes.
   - Regla: Ninguna. Corrección: dos muestras de `CPU` separadas por 3 s, delta / 3 s / núcleos. `Get-Counter '\Process(*)\% Processor Time'` falla en este Windows en español («el objeto especificado no se encontró»: los contadores están localizados). Propuesta: la spec dice «porcentaje medido en una ventana de N segundos».

2. **`llama-bench` no tiene `--override-kv`.**
   - Causa: la opción solo existe en `llama-completion` (y el resto de las herramientas de `common`). La spec dice «con el binario que lo soporte o dei»; `dei` tampoco la tiene.
   - Detección: `llama-bench -h`.
   - Regla: la spec lo previó. Decisión: medir con `llama-completion` y confirmar el override en el log (`validate_override: Using metadata override ... 'olmoe.expert_used_count' = 2` y `print_info: n_expert_used = 2`); el JSON guarda esas líneas por k.

3. **`llama-completion` y `llama-bench` no miden lo mismo: la primera corrida de k = 8 dio 20,3 tok/s contra 24,3 de la calibración.**
   - Causa (verificada al repetir): `llama-completion` generaba con el prompt de ~510 tokens ya en el contexto (atención sobre ~510-640 posiciones) y `llama-bench` tg128 genera con el contexto vacío. Con k = 8 la diferencia es de ~17 % solo por el contexto.
   - Detección: el valor de k = 8 (el mismo ajuste de la calibración) ya difería de la calibración antes de predecir nada.
   - Regla: Ninguna. Decisión: la tanda definitiva mide dos cosas por repetición: tg128 con un prompt de una palabra (comparable con la calibración y es el que entra en el criterio) y tg con el contexto de ~510 tokens (informativo). La primera tanda (solo con contexto lleno) no se commitea.

4. **Faltantes en los `config.json` de Hugging Face.**
   - Causa: OLMoE no trae `head_dim` ni `n_shared_experts`; Qwen3 no trae `n_shared_experts` ni `first_k_dense_replace`. DeepSeek-V3 y GLM-4.5-Air no traen `num_experts` (usan `n_routed_experts`).
   - Detección: el cargador de perfiles marca cada campo ausente.
   - Regla: la spec («faltante = null + motivo»). Cada campo derivado o supuesto queda marcado en `campos` del JSON del informe con `origen` y `motivo`, sin inventar el valor.

5. **Errores de compilación y de clippy en el primer intento.**
   - Causa: ver la lista al final de la sesión (se completa abajo si aparece alguno).
   - Detección: `cargo build`, `cargo clippy -- -D warnings` y `cargo test` antes de cada commit.
   - Regla: Proyecto, «Antes de cada commit, los tres tienen que pasar».
