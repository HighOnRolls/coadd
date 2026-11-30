# ADR-0019: Parche de vendor para apagar el repack (`--sin-repack`)
Estado: Aceptada · Fecha: 2026-11-30
## Contexto
T1.30: `dei` no carga gpt-oss-120b (ni ningún bloque con expertos MXFP4 más grande que la RAM): `failed to allocate CPU_REPACK buffer of size 60914073600`. Con el repack, llama.cpp copia los pesos a memoria anónima y deja de usar mmap, así que un modelo mayor que la RAM no entra aunque el mmap lo permitiría. `llama_model_params.use_extra_bufts` (el `--repack 0` de llama-bench) lo apaga, pero `llama-cpp-2` 0.1.161 no lo expone en `LlamaModelParams`.
## Decisión
Agregar al vendor `LlamaModelParams::with_use_extra_bufts` (3 líneas, marcado `// DEI:`, detalle en `vendor/llama-cpp-2/PARCHE-DEI.md`; sigue vigente ADR 0013). En `dei-ggml`, `Motor::sin_repack(bool)` fija el valor para las cargas siguientes (un `AtomicBool` en el `Motor`, porque el backend no admite dos `Motor` por proceso). En `dei-cli`, el flag `--sin-repack` de `nodo`, `red generar`, `red servir`, `bloque medir` y `generar`; por defecto el repack sigue encendido. Cada comando imprime por stderr `configuracion: repack=...`.
## Alternativas descartadas
- Apagar el repack siempre: pierde la disposición que acelera los modelos que sí caben en RAM (sin medir).
- Decidirlo solo según el tamaño del modelo contra la RAM: es el camino a "se organiza solo", pero hoy no hay medición que diga dónde está el corte; queda como siguiente paso.
## Consecuencias
- Otro cambio del vendor que rehacer si se actualiza `llama-cpp-2`; se quita si upstream expone `use_extra_bufts`.
- Con `--sin-repack` los pesos se leen del mmap tal como están en el GGUF: no cambian los tokens (golden de OLMoE idéntico), puede cambiar la velocidad.
