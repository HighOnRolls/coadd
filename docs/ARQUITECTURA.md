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
| `dei-cli` | bin `dei` | Línea de comandos (ver abajo). |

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
    /// Descarta los logs de llama.cpp (por defecto salen por stderr).
    pub fn silenciar_logs(&mut self);
    /// Carga un GGUF solo en CPU. Ruta inexistente: error, no panico.
    pub fn cargar_modelo(&self, ruta: &Path) -> Result<Modelo, ErrorGgml>;
}

pub struct Modelo { /* envuelve llama_cpp_2::model::LlamaModel */ }

pub struct InfoModelo {
    pub arquitectura: String,          // general.architecture
    pub parametros: u64,
    pub tamano_bytes: u64,
    pub capas: u32,                    // <arq>.block_count
    pub expertos: Option<u32>,         // <arq>.expert_count (None si no es MoE)
    pub expertos_usados: Option<u32>,  // <arq>.expert_used_count
    pub contexto_entrenamiento: u32,
    pub vocabulario: u32,
}

pub struct OpcionesGeneracion { pub max_tokens: u32 /* 64 */, pub contexto: u32 /* 2048 */, pub hilos: u32 /* 0 = llama.cpp decide */ }

pub struct Generacion {
    pub texto: String,
    pub tokens: Vec<i32>,      // ids generados, sin el prompt
    pub tokens_prompt: u32,
    pub ms_prompt: f64,
    pub ms_generacion: f64,
}

pub const VERSION_LLAMA_CPP_2: &str = "0.1.161";

pub struct Medicion { pub pp_tps: f64, pub tg_tps: f64 }

impl Modelo {
    pub fn info(&self) -> InfoModelo;
    /// pp: `tokens_pp` tokens de prompt exactos; tg: `tokens_tg` pasos greedy (sin cortar en fin de secuencia).
    pub fn medir(&self, motor: &Motor, tokens_pp: u32, tokens_tg: u32, hilos: u32) -> Result<Medicion, ErrorGgml>;
    /// Muestreo greedy: misma entrada -> misma salida. Corta en max_tokens o en fin de secuencia.
    pub fn generar(&self, motor: &Motor, prompt: &str, opciones: &OpcionesGeneracion) -> Result<Generacion, ErrorGgml>;
}
```
`ErrorGgml` suma las variantes `Carga`, `Contexto`, `Tokenizacion` y `Decodificacion`.

### Interfaz pública de `dei-carga`
```rust
#[derive(Debug, thiserror::Error)]
pub enum ErrorCarga {
    Lectura { ruta: PathBuf, fuente: std::io::Error },
    NoEsGguf(PathBuf),
}

/// Verifica los bytes mágicos b"GGUF" y devuelve la versión del formato (u32 little-endian).
pub fn validar_gguf(ruta: &Path) -> Result<u32, ErrorCarga>;
/// sha256 en hexadecimal, leyendo en bloques de 1 MB.
pub fn sha256_archivo(ruta: &Path) -> Result<String, ErrorCarga>;
```
`dei-carga` no depende de `dei-ggml` todavía (lectura en Rust puro).

### Comandos de `dei-cli`
- `dei info`: info del sistema de llama.cpp.
- `dei verificar <ruta>`: valida los bytes mágicos GGUF; salida 1 si falla.
- `dei modelo <ruta>`: arquitectura, parámetros (miles de millones), tamaño (GB), capas, expertos, contexto y vocabulario.
- `dei generar <ruta> [--prompt TEXTO] [--tokens N] [--hilos N]`: texto greedy y tokens/s del prompt y de la generación.
- `dei referencia <ruta> [--origen TEXTO] [--prompt TEXTO] [--tokens N] [--hilos N]`: imprime por stdout el JSON de referencia greedy (modelo, sha256, llama-cpp-2, CPU, prompt, tokens, texto). Regenera `docs/benchmarks/referencia-greedy.json`.
- `dei bench <ruta> [--repeticiones N] [--hilos N] [--json]`: pp512 y tg128 (media y desvío), RAM tras la carga y pico, segundos de carga. Una pasada de calentamiento no se cuenta.
- Opción global `--verbose`: muestra los logs de llama.cpp (por defecto se descartan).
- Test contra la referencia (`#[ignore]`, en `dei-cli`): `cargo test --workspace -- --ignored` compara los tokens con `docs/benchmarks/referencia-greedy.json`; si el sha256 de `DEI_MODELO_PRUEBA` no coincide, falla antes de comparar.
