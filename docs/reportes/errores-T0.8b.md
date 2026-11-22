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

5. **El JSON de la medición pesaba 115,85 MB y GitHub rechazó el push.**
   - Causa: `ConvertTo-Json` serializó los metadatos de PowerShell (`PSDrive`, `PSProvider`, …) de las líneas de log obtenidas con `Get-Content` (2,5 MB por línea). No se miró el tamaño del archivo antes de commitear.
   - Detección: `remote: error: File docs/benchmarks/expertos-usados-DESKTOP-3HOB43F.json is 115.85 MB; this exceeds GitHub's file size limit` (mensaje completo en el reporte).
   - Regla: Ninguna. Propuesta: el hook local de pre-push rechaza archivos de más de 50 MB, y los scripts de medición castean a `[string]` / usan `Select-Object -ExpandProperty` lo que va a un JSON. Se rehicieron los commits locales (nunca llegaron al remoto), sin `--no-verify` ni force-push.

6. **`git add --renormalize .` stagea todos los archivos modificados, no solo los de fin de línea.**
   - Causa: el commit «aparte» de `.gitattributes` arrastró nueve archivos de código y docs ya modificados.
   - Detección: `git show --stat` del commit antes de empujar.
   - Regla: Ninguna. Corrección: `git reset` y `git add --renormalize -- <solo los archivos sin modificar>`; el commit quedó con `.gitattributes` solo (la renormalización no cambió nada).

7. **Mi primera «predicción» de la validación del paso 1 usaba el BW de otra herramienta y el criterio sobre los cuatro puntos.**
   - Causa: la spec fijaba el criterio en los cuatro k, pero `tg = a + bytes/BW` tiene dos incógnitas y la calibración da un solo punto; además la calibración sale de `llama-bench` y la medición de `llama-completion`.
   - Detección: la corrección del dueño antes del veredicto; k = 8 ya difería de la calibración.
   - Regla: la nota de Proyecto «Todo criterio numérico de la spec se mide; no se estima» no alcanza. Propuesta: el criterio dice qué punto ajusta y cuáles validan, y con cuántas repeticiones y qué estadístico (media o mediana).

8. **Las repeticiones de las dos pruebas del paso 1 tienen valores atípicos.**
   - Causa: no verificada (k = 2 de la prueba 2: 18,8 tok/s contra 39,4 y 40,4; k = 4 de la prueba 1 también tiene una repetición baja). Con 3 y 5 repeticiones y la media, un valor atípico mueve el error 20 puntos.
   - Detección: se imprimieron los valores por repetición al ver k = 2 de la prueba 2.
   - Regla: Ninguna. Propuesta: mediana y mínimo 10 repeticiones, fijados antes de medir.

9. **`R` es un alias de `Invoke-History` en PowerShell: mi función auxiliar de reemplazo de texto no corrió y el script siguiente escribió el archivo sin cambios.**
   - Causa: nombrar una función `R` (ya lo advierte la nota de la herramienta: un alias gana sobre una función con el mismo nombre).
   - Detección: error de PowerShell y el compilador (símbolos que faltaban).
   - Regla: la nota de la herramienta; propuesta, funciones auxiliares con nombre Verbo-Sustantivo.

10. **Errores de compilación y de clippy.**
    - Causa: `manual_range_patterns`, `manual_is_multiple_of`, `unnecessary_to_owned` y `cloned_ref_to_slice_refs` en el primer intento; y los reemplazos de texto que no calzaron porque `cargo fmt` reformateó el archivo.
    - Detección: `cargo clippy --workspace --all-targets -- -D warnings` y `cargo build`.
    - Regla: Proyecto, «Antes de cada commit, los tres tienen que pasar».
