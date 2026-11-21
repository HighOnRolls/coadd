# Arquitectura de DEI

Interfaces: se definen en cada spec.

| # | Módulo | Qué hace | Inspirado en | Modo |
|---|---|---|---|---|
| 01 | Expert Prefetcher | Predice qué expertos pedirá el próximo token y los trae antes | Edge0 | Reimplementación |
| 02 | Expert Cache Manager | Mantiene en RAM los expertos más usados y saca los fríos | Edge0, Strata | Reimplementación |
| 03 | Adaptive Memory Manager | Reparte RAM, SSD y CPU según la máquina y el uso del dueño | Strata | Reimplementación |
| 04 | Distributed Session Manager | Guarda el estado de cada conversación repartida y la retoma si un nodo cae | Petals | Referencia |
| 05 | Node Health Monitor | Mide latencia y disponibilidad de nodos y detecta caídas | Petals, libp2p | Reimplementación sobre libp2p |
| 06 | Model Loading Toolkit | Lee GGUF, separa expertos en archivos y los carga por partes | AirLLM, llama.cpp, Colibri | Dependencia ggml + reimplementación de la separación |
| 07 | Expert Router | Decide qué nodo calcula cada experto de cada capa | Propio (ideas de Petals) | Propio |
| 08 | Recepcionista | Modelo local chico: responde lo privado, clasifica sensibilidad, limpia datos personales | Propio | Propio |
| 09 | Privacy Relay | Pasa la consulta por nodos intermedios | Propio (ideas de Tor y relays libp2p) | Propio |
| 10 | Manifest & Verification | Lista firmada de expertos con hash y pruebas al azar | Propio | Propio |
| 11 | Credits Ledger | Cuenta aporte y consumo, da prioridad al que aporta | Propio | Propio |

## Crates
Se suman de a uno por módulo cuando una spec lo pide (ADR 0011).

| Crate | Tipo | Rol |
|---|---|---|
| `dei-ggml` | lib | Única puerta a llama.cpp/ggml. Único crate con `unsafe` permitido (sus propios `[lints]`, no hereda `unsafe_code = "deny"`). |
| `dei-carga` | lib | Módulo 06 (Model Loading Toolkit). Por ahora solo valida archivos GGUF. |
| `dei-cli` | bin `dei` | Línea de comandos: `dei info`, `dei verificar <ruta>`. |

### Interfaz pública de `dei-ggml`
```rust
pub struct Motor { /* envuelve llama_cpp_2::llama_backend::LlamaBackend */ }

#[derive(Debug, thiserror::Error)]
pub enum ErrorGgml {
    #[error("no se pudo iniciar el motor de llama.cpp: {0}")]
    Inicio(String),
}

impl Motor {
    /// Inicia el backend de llama.cpp. Llamar una sola vez por proceso.
    pub fn iniciar() -> Result<Motor, ErrorGgml>;
    /// Texto con la info del sistema que reporta llama.cpp.
    pub fn info_sistema(&self) -> String;
}
```

### Interfaz pública de `dei-carga`
```rust
#[derive(Debug, thiserror::Error)]
pub enum ErrorCarga {
    Lectura { ruta: PathBuf, fuente: std::io::Error },
    NoEsGguf(PathBuf),
}

/// Verifica los bytes mágicos b"GGUF" y devuelve la versión del formato (u32 little-endian).
pub fn validar_gguf(ruta: &Path) -> Result<u32, ErrorCarga>;
```
`dei-carga` no depende de `dei-ggml` todavía (lectura en Rust puro).
