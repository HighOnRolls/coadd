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
| llama-cpp-2 | https://github.com/utilityai/llama-cpp-rs | Apache-2.0 y MIT (doble: LICENSE-APACHE y LICENSE-MIT) | `feebf11b8f` | Candidato a dependencia (se decide en T0.2) | Puente Rust ↔ llama.cpp |
| llama_cpp | https://github.com/edgenai/llama_cpp-rs | Apache-2.0 y MIT (doble: LICENSE-APACHE y LICENSE-MIT; hay además un archivo LICENSE) | `55eb9691b1` | Candidato descartable (se decide en T0.2) | Puente Rust ↔ llama.cpp |
| OLMoE (pesos) | https://huggingface.co/allenai/OLMoE-1B-7B-0924 (código: https://github.com/allenai/OLMoE, Apache-2.0, `357454f4f6`) | Pesos: Apache-2.0 (según la ficha del modelo en Hugging Face) | pesos `6d84c48581` | Modelo de prueba, no se redistribuye | Benchmarks de fase 0 y 1 |
| Rune | https://github.com/unstablebuild/rune | GPL-3.0 | `7f3c7f5027` | Solo lectura como referencia (GPL: prohibido copiar) | No definido en la spec |

## Notas
- Enlaces de Colibri, Edge0, Strata y Rune aportados por el dueño del proyecto (2026-11-21).
- Rune es GPL-3.0: no se copia código. Además su descripción en GitHub lo muestra como IDE/multiplexor de terminal, lo que no parece encajar con el uso previsto; conviene confirmar que es el proyecto correcto.
- Para los repos con doble licencia se comprobó que existen ambos archivos de licencia; el texto del archivo MIT no se abrió uno por uno.
