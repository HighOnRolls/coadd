# Licencias de terceros

Ningún código con licencia GPL, AGPL o sin licencia entra al repo. Las licencias de los pesos de modelos son aparte del código.

Verificación hecha el 2026-11-21 leyendo el archivo LICENSE de la rama por defecto de cada repo (commit abreviado en la columna "Verificada en"). Los modos y lo que tomamos vienen de la spec T0.1 (Anexo D).

| Proyecto | URL | Licencia verificada | Verificada en (commit o fecha) | Modo | Qué tomamos |
|---|---|---|---|---|---|
| llama.cpp / ggml | https://github.com/ggml-org/llama.cpp · https://github.com/ggml-org/ggml | MIT (ambos) | llama.cpp `19bc41dbb4`; ggml `d9fe7bff3d` | Copia directa (dependencia) | Kernels de cálculo, cuantización, lectura de GGUF |
| Colibri | https://github.com/JustVugg/colibri | Apache-2.0 | `0a5504a1dc` | Reimplementación | Niveles caliente/tibio/frío de expertos, lectura desde NVMe, caché por uso aprendido |
| Edge0 | https://github.com/Edge0-AI/edge0 | Apache-2.0 (el repo tiene además una carpeta `licenses/`, no revisada) | `851ed78197` | Reimplementación de la idea (sus modelos no se usan) | Predicción de expertos y precarga desde SSD |
| Strata | https://github.com/niko1221/strata | MIT | `3142b66b96` | Referencia | Reparto entre memoria rápida, RAM y NVMe |
| AirLLM | https://github.com/lyogavin/airllm | Apache-2.0 | `c487fc6577` | Reimplementación | Carga capa por capa con precarga solapada al cálculo |
| Petals | https://github.com/bigscience-workshop/petals | MIT | `22afba627a` | Referencia | Sesiones repartidas, recuperación ante caídas, elección de ruta |
| exo | https://github.com/exo-explore/exo | Apache-2.0 | `a60b95698c` | Referencia | Descubrimiento en red local, reparto según ancho de banda |
| Hivemind | https://github.com/learning-at-home/hivemind | MIT | `4bd43b7789` | Referencia | DHT entre pares (reemplazada por libp2p) |
| rust-libp2p | https://github.com/libp2p/rust-libp2p | MIT | `a86856b48c` | Copia directa (dependencia) | Red, descubrimiento, NAT, relays, cifrado |
| Tauri 2 | https://github.com/tauri-apps/tauri | Apache-2.0 y MIT (doble: LICENSE-APACHE-2.0 y LICENSE-MIT) | `c51c182d8d` | Copia directa (dependencia) | App de escritorio y móvil |
| llama-cpp-2 | https://github.com/utilityai/llama-cpp-rs | Apache-2.0 y MIT (doble: LICENSE-APACHE y LICENSE-MIT) | `feebf11b8f` | Copia directa (dependencia), versión =0.1.161 | Puente Rust ↔ llama.cpp |
| llama_cpp | https://github.com/edgenai/llama_cpp-rs | Apache-2.0 y MIT (doble: LICENSE-APACHE y LICENSE-MIT; hay además un archivo LICENSE) | `55eb9691b1` | Descartado | Puente Rust ↔ llama.cpp |
| clap | https://github.com/clap-rs/clap | MIT OR Apache-2.0 (según `cargo info`, 4.6.9) | crates.io 4.6.9 | Copia directa (dependencia) | Línea de comandos de `dei-cli` |
| thiserror | https://github.com/dtolnay/thiserror | MIT OR Apache-2.0 (según `cargo info`, 2.0.21) | crates.io 2.0.21 | Copia directa (dependencia) | Errores tipados en las bibliotecas |
| tempfile | https://github.com/Stebalien/tempfile | MIT OR Apache-2.0 (según `cargo info`, 3.27.0) | crates.io 3.27.0 | Copia directa (dependencia de desarrollo) | Archivos temporales en tests |
| sha2 | https://github.com/RustCrypto/hashes | MIT OR Apache-2.0 (según `cargo info`, 0.10.9) | crates.io 0.10.9 | Copia directa (dependencia) | sha256 del modelo en `dei-carga` |
| memory-stats | https://github.com/Arc-blroth/memory-stats | MIT OR Apache-2.0 (según `cargo info`, 1.2.0) | crates.io 1.2.0 | Copia directa (dependencia) | Memoria física del proceso en `dei bench` |
| serde | https://github.com/serde-rs/serde | MIT OR Apache-2.0 (según `cargo info`, 1.0.229) | crates.io 1.0.229 | Copia directa (dependencia) | JSON de referencia y de benchmark |
| serde_json | https://github.com/serde-rs/json | MIT OR Apache-2.0 (según `cargo info`, 1.0.154) | crates.io 1.0.154 | Copia directa (dependencia) | JSON de referencia y de benchmark |
| num_cpus | https://github.com/seanmonstar/num_cpus | MIT OR Apache-2.0 (según `cargo info`, 1.17.0) | crates.io 1.17.0 | Copia directa (dependencia) | Núcleos físicos del equipo para `--hilos 0` en `dei-cli` |
| rand | https://github.com/rust-random/rand | MIT OR Apache-2.0 (según `cargo info`, 0.10.4) | crates.io 0.10.4 | Copia directa (dependencia) | `StdRng::seed_from_u64` para el Monte Carlo de `dei simular` (T0.8) |
| rand_distr | https://github.com/rust-random/rand_distr | MIT OR Apache-2.0 (según `cargo info`, 0.6.0) | crates.io 0.6.0 | Copia directa (dependencia) | Distribución lognormal del RTT en `dei simular` (T0.8) |
| toml | https://github.com/toml-rs/toml | MIT OR Apache-2.0 (según `cargo info`, 1.2.2) | crates.io 1.2.2 | Copia directa (dependencia) | Lectura de `sim/escenarios/*.toml` en `dei simular` (T0.8) |
| OLMoE (pesos) | https://huggingface.co/allenai/OLMoE-1B-7B-0924 (código: https://github.com/allenai/OLMoE, Apache-2.0, `357454f4f6`) | Pesos: Apache-2.0 (según la ficha del modelo en Hugging Face) | pesos `6d84c48581` | Modelo de prueba, no se redistribuye. Cuantización usada: QuantFactory/OLMoE-1B-7B-0924-GGUF, archivo OLMoE-1B-7B-0924.Q4_K_M.gguf | Benchmarks de fase 0 y 1 |
| Rune (BEAM) | https://github.com/Time-Rune/BEAM | Apache-2.0 | `6975ec8baa` | Referencia (se evalúa en la fase 1) | Máscara binaria de expertos para MoE |

## Notas
- Enlaces de Colibri, Edge0, Strata y Rune aportados por el dueño del proyecto (2026-11-21).
- Rune: el dueño del proyecto indicó que el repo correcto es Time-Rune/BEAM (técnica de máscara binaria de expertos para MoE, Apache-2.0). El enlace anterior, unstablebuild/rune, es un IDE bajo GPL-3.0 y se descartó.
- Para los repos con doble licencia se comprobó que existen ambos archivos de licencia; el texto del archivo MIT no se abrió uno por uno.
- T0.2: licencias de clap, thiserror y tempfile tomadas del campo `license` de crates.io (vía `cargo info`), no de los archivos LICENSE de cada repo.
- T0.2: `llama-cpp-sys-2` (=0.1.161) acompaña a llama-cpp-2 y tiene la misma licencia (MIT OR Apache-2.0).
- Strata: el plan maestro decía Apache-2.0; el LICENSE verificado en el repo es MIT (vale lo verificado).
- T0.4: licencias de sha2, memory-stats, serde y serde_json tomadas del campo `license` de crates.io (vía `cargo info`). Sus dependencias transitivas nuevas (p. ej. `windows-sys`, `digest`) no se revisaron una por una.
- T0.6: sin dependencias nuevas. El generador de números aleatorios del análisis (`Azar` en `crates/dei-cli/src/analisis/mod.rs`) implementa SplitMix64 (G. L. Steele, D. Lea y C. H. Flood, 2014; versión de S. Vigna, dominio público) en unas 15 líneas propias, en vez de sumar el crate `rand`: así los sorteos no cambian entre versiones de una dependencia. El barajado es Fisher-Yates. No se copió código.
- T0.5: licencia de num_cpus tomada del campo `license` de crates.io (vía `cargo info`); sus dependencias transitivas (`libc`, `hermit-abi` según la plataforma) no se revisaron una por una.
- T0.5: `docs/benchmarks/prompts-ruteo.json` incluye dos fragmentos de dominio público (obras publicadas antes de 1929): Jane Austen, *Pride and Prejudice* (1813) y Miguel de Cervantes, *Don Quijote de la Mancha* (1605), tomados de Project Gutenberg (n.º 1342 y n.º 2000, espejo gutenberg.pglaf.org porque gutenberg.org estaba en mantenimiento). Solo el texto de la obra, sin el encabezado ni la licencia del proyecto. El fragmento de código es nuestro (`bench.rs`) y los otros tres textos son originales.
- T0.5: llama-cpp-2 =0.1.161 está parcheado localmente en `vendor/llama-cpp-2/` (se agrega `with_cb_eval`; misma licencia, MIT OR Apache-2.0; textos copiados del commit `e7af607ebd` de llama-cpp-rs). Diff exacto en `vendor/llama-cpp-2/PARCHE-DEI.md`, motivo en el ADR 0013.
- T0.7: llama.cpp se usó como herramienta de medición, sin copiar código ni binarios al repo: `llama-bench`, `ggml-rpc-server` y `llama-completion` compilados fuera del repo (`D:\dev\llama-rpc\`) desde el commit `d81235049384` de ggml-org/llama.cpp (el mismo que trae llama-cpp-sys-2 0.1.161). Licencia comprobada en el `LICENSE` de ese commit: MIT (""Copyright (c) 2023-2026 The ggml authors""); las licencias de terceros que acompañan al árbol (`licenses/LICENSE-jsonhpp`) no se revisaron. Para correr esos binarios en la segunda PC se copiaron a la carpeta compartida las DLL redistribuibles de Visual Studio (`msvcp140`, `vcruntime140`, `vcruntime140_1` y `vcomp140`); no entran al repo. Los scripts de PowerShell de `scripts/` son propios.
- T0.8: licencias de rand, rand_distr y toml tomadas del campo `license` de crates.io (vía `cargo info`). Sus dependencias transitivas nuevas (p. ej. `getrandom`, `winnow`, `serde_spanned`) no se revisaron una por una. El simulador (`crates/dei-cli/src/simulador/`) es código propio; no se copió código ajeno. llama.cpp (`llama-bench`) se usó solo como herramienta de medición para `lote-DESKTOP-3HOB43F.json`.
