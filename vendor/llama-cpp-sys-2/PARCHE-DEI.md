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

## Q4.1: el arbol `llama.cpp/` se reemplazo por el tag b11886 de ggml-org/llama.cpp

El crate 0.1.161 traia un llama.cpp de comienzos de octubre de 2026 (su `llama-arch.cpp` coincide con el de los commits 0bb496dbd/4fbc76dec, 5-6/10/2026), anterior al PR #31028 ("qwen: merge tensors on convert"), que agrego los tensores fusionados de qwen4exp. Desde `llama.cpp/` se copio el arbol del tag b11886 (primer tag con #31028), limitado a los archivos que ya estaban versionados mas los del `include` del crate. El parche de `llama-mmap.cpp` se reaplico sin cambios (mismo constructor). `Cargo.toml`, `build.rs` y `src/` del crate quedan en 0.1.161 sin tocar.

## Q4.4: el arbol `llama.cpp/` pasa al tag b13043

Motivo: b11886 no carga Qwen4 (`unknown pre-tokenizer type: 'qwen4'`, Q4.2); b13043 (commit `6606b17dd3`, 7/12/2026) si (Q4.3). Se copiaron los directorios de primer nivel que ya existian (`ci cmake common docs examples ggml gguf-py grammars include models pocs src tests tools vendor`) mas `CMakeLists.txt`, `LICENSE`, `README.md` y `convert_hf_to_gguf.py`; no se copian `ui/`, `.github/` ni `scripts/`. El parche de `llama-mmap.cpp` (`dei_prefetch_permitido`) se reaplico igual: el constructor de `llama_mmap` no cambio. Eleccion de version: ver `docs/reportes/Q4.4.md`.

Tambien en Q4.4: `wrapper_common.cpp` (propio del crate) pasa `std::vector<std::string>{path_model}` a `common_fit_params`, que en b13043 recibe un vector de rutas; la firma C `llama_rs_fit_params` no cambia.
