# ADR-0012: Bindings de llama.cpp
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
Hace falta enlazar llama.cpp desde Rust en Linux y Windows. T0.1 dejó dos candidatos: `llama-cpp-2` y `llama_cpp`.
## Decisión
`llama-cpp-2` fijado exacto (`=0.1.161`, con `llama-cpp-sys-2` en la misma versión) durante la fase 0. llama.cpp cambia su API seguido: actualizar es una tarea a propósito.
## Alternativas descartadas
- Crate `llama_cpp`: descartado.
## Consecuencias
La API de `llama-cpp-2` es de modelo entero y no permite calcular un experto suelto; la fase 1 necesita grafos propios de ggml (decisión D17, abierta). `dei-ggml` es el único crate con `unsafe` porque la info del sistema (`llama_print_system_info`) solo existe en `llama-cpp-sys-2`.
