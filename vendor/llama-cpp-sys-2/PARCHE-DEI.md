# Parche local de DEI sobre llama-cpp-sys-2 0.1.161 (T3.11)

Fuente original: crate `llama-cpp-sys-2` 0.1.161 de crates.io (repo https://github.com/utilityai/llama-cpp-rs; incluye llama.cpp, licencia MIT en `llama.cpp/LICENSE`; el crate declara MIT OR Apache-2.0). Se copió el contenido completo del paquete publicado (39 MB, 1920 archivos, ya trae los fuentes de llama.cpp: no se baja nada en el build) salvo `.cargo-ok` (marcador de cargo).

## Qué cambia

Un solo cambio de código, en `llama.cpp/src/llama-mmap.cpp`, marcado con `// DEI:`: el constructor de `llama_mmap` pasa el parámetro `prefetch` por `dei_prefetch_permitido()`. Si la variable de entorno `LLAMA_PREFETCH` vale exactamente `0`, el prefetch del mapeo queda en 0 (no se llama a `PrefetchVirtualMemory` en Windows, ni se usa `MAP_POPULATE`/`madvise` en Linux). Sin la variable, o con otro valor, el comportamiento es el original. En Windows se lee con `GetEnvironmentVariableA` porque `std::env::set_var` de Rust no actualiza la copia de entorno del CRT.

Por qué: `init_mappings(true, ...)` pide un prefetch de todo el archivo (`prefetch_size = -1`) y en Windows eso produce un pico de memoria comprometida de casi el tamaño del bloque que hace crecer el archivo de paginación (T2.18, T3.5b). El Job Object del tope de RAM (T3.5) no lo evita. DEI fija la variable antes de cargar (`dei_ggml::prefetch`).

Además: `.gitignore` de la raíz tiene una excepción para `vendor/llama-cpp-sys-2/**/models/` (esos `models/` son fuentes de llama.cpp, no pesos).

## Diff exacto

```diff
--- a/llama.cpp/src/llama-mmap.cpp
+++ b/llama.cpp/src/llama-mmap.cpp
@@ llama_mmap::llama_mmap
-llama_mmap::llama_mmap(struct llama_file * file, size_t prefetch, bool numa,
-        const ranges & lazy_ranges) : pimpl(std::make_unique<impl>(file, prefetch, numa, lazy_ranges)) {}
+// DEI: parche local (ver PARCHE-DEI.md). LLAMA_PREFETCH=0 apaga el prefetch del mapeo ...
+static size_t dei_prefetch_permitido(size_t prefetch) { ... }
+
+llama_mmap::llama_mmap(struct llama_file * file, size_t prefetch, bool numa,
+        const ranges & lazy_ranges) : pimpl(std::make_unique<impl>(file, dei_prefetch_permitido(prefetch), numa, lazy_ranges)) {}
```

(El código completo de la función está en el archivo, junto al constructor.)

## Cómo rehacerlo al actualizar

1. Copiar la versión nueva del crate a `vendor/llama-cpp-sys-2/` (sin `.cargo-ok`).
2. Volver a aplicar el cambio de `llama-mmap.cpp` (si upstream ya permite apagar el prefetch, borrar el parche).
3. Actualizar este archivo y `THIRD_PARTY.md`; mantener `=0.1.161` en `crates/dei-ggml/Cargo.toml` o actualizar las dos a la vez con `llama-cpp-2`.
