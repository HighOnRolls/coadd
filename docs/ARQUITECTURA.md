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
| `dei-red` | lib | Capa de red (T1.2, PROTOCOLO v0): mensajes, cuadros y transporte libp2p. Sin modelo; no depende de `dei-ggml` (T1.3 suma la conversión f32/f16 de las activaciones). |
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
    /// `<arq>.embedding_length` (T0.8).
    pub n_embd: u32,
}

pub struct OpcionesGeneracion { pub max_tokens: u32 /* 64 */, pub contexto: u32 /* 2048 */, pub hilos: u32 /* 0 = el 4 fijo de llama.cpp; dei-cli resuelve 0 a núcleos físicos antes de llamar */ }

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
    /// Igual que `generar` (mismo código) más el registro que pida `traza`. Con `{false, false}` no instala callback.
    pub fn generar_trazado(&self, motor: &Motor, prompt: &str, opciones: &OpcionesGeneracion, traza: OpcionesTraza) -> Result<(Generacion, Traza), ErrorGgml>;
    /// Texto de un solo token (puede ser medio carácter UTF-8).
    pub fn texto_de_token(&self, token: i32) -> String;
}

pub const COMMIT_LLAMA_CPP: &str = "d81235049384534c167caea52b85a694f6103d14"; // ver ADR 0012
pub const MAX_TOKENS_PROMPT_TRAZA: u32 = 512;

pub struct OpcionesTraza { pub tiempos: bool, pub ruteo: bool }
pub enum Fase { Prompt, Generado }
pub struct PasoRuteo { pub fase: Fase, pub pos: u32, pub token: i32, pub expertos: Vec<Vec<u8>> /* [capa][k] */, pub pesos: Vec<Vec<f32>> /* [capa][k] */ }
pub struct TiempoCapa { pub atencion_ms: f64, pub router_ms: f64, pub expertos_ms: f64 }
pub struct TiempoDecode { pub fase: Fase, pub tokens: u32, pub entrada_ms: f64, pub capas: Vec<TiempoCapa>, pub salida_ms: f64, pub fuera_ms: f64, pub total_ms: f64 }
pub struct Traza { pub ruteo: Vec<PasoRuteo>, pub tiempos: Vec<TiempoDecode> }
```
`ErrorGgml` suma las variantes `Carga`, `Contexto`, `Tokenizacion`, `Decodificacion` y `Traza`.

#### Callback de evaluación (T0.5)
`generar_trazado` instala el `cb_eval` de ggml con `LlamaContextParams::with_cb_eval`, que no existe en llama-cpp-2 0.1.161: está en el parche local `vendor/llama-cpp-2/` (ADR 0013, diff exacto en `vendor/llama-cpp-2/PARCHE-DEI.md`). Todo el `unsafe` del callback vive en `dei-ggml`. T1.31 (ADR 0019): el mismo parche agrega `LlamaModelParams::with_use_extra_bufts`; `Motor::sin_repack(bool)` lo aplica a las cargas siguientes y el flag `--sin-repack` (`nodo`, `red generar`, `red servir`, `bloque medir`, `generar`) apaga el repack de pesos para que los expertos queden en mmap (modelos mayores que la RAM, p. ej. gpt-oss-120b MXFP4). Por defecto el repack sigue encendido; cada comando imprime `configuracion: repack=...` por stderr.
- El estado (`EstadoTraza`) va en un `Box` que se crea antes que el contexto y se destruye después (el contexto vive dentro de `generar_interno`, que recibe el estado desde afuera). El cuerpo del callback va en `catch_unwind`: un pánico no cruza FFI; marca un flag y el decode devuelve `ErrorGgml::Traza`.
- Fase `ask`: decide por el nombre exacto del tensor, sin reservar memoria. Nombres de OLMoE (verificados volcando un decode): `embd`, `ffn_inp-N`, `ffn_moe_topk-N` (I32, vista no contigua `[k, n]`), `ffn_moe_weights-N` (F32, `[1, k, n]`), `l_out-N`, `result_output`. Las vistas llevan sufijos (` (view)`) y no cuentan.
- Segmentos de tiempo: `embd` marca el fin de la entrada; atención = hasta `ffn_inp-N`; router = hasta `ffn_moe_topk-N`; expertos = hasta `l_out-N`; salida = hasta `result_output`. El costo de leer ids y pesos dentro del callback no se cuenta.
- Con `ruteo` se piden logits de todos los tokens del prompt (si no, llama.cpp descarta tokens antes del FFN de la última capa) y el prompt se limita a 512 tokens (un solo micro-lote).

#### Build portable (T0.11, ADR 0014)
Feature `portable` de `dei-ggml` (reexportado como `portable` en `dei-cli`), apagado por defecto: activa `dynamic-backends` en `llama-cpp-2` y `llama-cpp-sys-2`, que compila ggml con `GGML_BACKEND_DL` y `GGML_CPU_ALL_VARIANTS` (una DLL `ggml-cpu-<variante>.dll` por variante de CPU, más `ggml.dll`, `ggml-base.dll`, `llama.dll` y `llama-common.dll`). `llama_backend_init` no carga backends solo: con el feature, `Motor::iniciar` llama a `cargar_backends_dinamicos` (carga las DLL de la carpeta del ejecutable con `load_backends_from_path`, antes de iniciar el backend) y ggml elige la mejor variante que soporte el CPU. No agrega `unsafe` en `dei-ggml` (el `unsafe` está dentro del parche vendor). Sin el feature, el build es el de siempre.

#### Bloques de capas (T1.1, ADR 0016)
Un nodo de la fase 1 corre capas contiguas `desde..=hasta`. Interfaz nueva de `dei-ggml` (todo el `unsafe` nuevo vive acá, con `// SAFETY:`):
- `cortar_bloque(origen, desde, hasta, salida, sin_cabeza) -> InformeCorte`: escribe un GGUF con las capas `desde..=hasta` renumeradas desde 0 y `block_count` ajustado; el resto de los metadatos se copia. Lleva siempre `token_embd`, `output_norm` y `output` (el grafo de llama.cpp referencia `tok_embd` aunque la entrada sea `embd`, y `olmoe` exige `output`). Usa `gguf_*` de `llama-cpp-sys-2` (el vendor `llama-cpp-2` solo lee GGUF) y copia los tensores por tramos del archivo original, sin cargarlos en memoria. `InformeCorte.bytes_agregados` = peso de lo que exige llama.cpp y el bloque no usa.
- `sin_cabeza` (T1.1b, solo si el bloque no es el último): `token_embd` y `output` salen con forma `{n_embd, 1}` (se cambian `ne[1]` y `nb[2..3]` del tensor de ggml antes de `gguf_add_tensor`; se copia solo la primera fila) y `tokenizer.ggml.tokens`/`scores`/`token_type` se recortan a un token (`recortar_vocabulario`). llama.cpp solo exige `scores` y `token_type` con al menos tantos elementos como tokens (`llama-vocab.cpp:2519`, `:2537`) y desactiva con advertencia los ids especiales fuera de rango (`:2653`); los tensores se piden con `n_vocab = vocab.n_tokens()` (`llama-model.h:879`, `olmoe.cpp:15,19`). Un bloque así no tokeniza: solo recibe `embd`.
- `TablaEmbedding::abrir(gguf_entero)` / `filas(ids) -> Vec<f32>`: embedding hecho en Rust para el primer bloque sin cabeza. Lee de a una fila de `token_embd.weight` del GGUF original y la pasa a f32 con `ggml_get_type_traits(tipo)->to_float` (F32 se copia; el resto lo des-cuantiza ggml). `unsafe` solo en `dei-ggml`.
- `Modelo::tokenizar(texto)`, `Modelo::abrir_bloque(motor, contexto, hilos, es_ultimo) -> SesionBloque`: contexto de llama.cpp con su caché KV normal.
- `SesionBloque::avanzar(EntradaBloque, pos0) -> SalidaBloque`: `EntradaBloque::Tokens` (primer bloque) o `EntradaBloque::Oculto` (`n_tokens * n_embd` f32, fila por token; usa `LlamaBatch::new_embd`/`add_embd` del parche vendor). Un bloque no final pide logits de todos los tokens (si no, llama.cpp descarta filas antes del FFN de la última capa) y captura `l_out-(capas-1)` con `cb_eval` (`Captura`, mismo patrón que la traza: `Box` que vive más que el contexto, `catch_unwind`); devuelve `oculto` y no `logits`. El bloque final devuelve los logits del último token.
- `correr_bloques(motor, bloques, tabla, prompt, n_gen, hilos) -> CorridaBloques`: encadena bloques en serie en el proceso, greedy; con un modelo entero es la línea de base. Con `tabla: Some(..)` el primer bloque recibe el embedding de `TablaEmbedding` en vez de los tokens. `SalidaBloque`/`CorridaBloques.ms_partes` separan, por bloque no final, ms hasta `l_out-(n-1)` (capas) y ms hasta el fin del decode (norma + cabeza).
- `ErrorGgml` suma `Corte` y `Bloque`.

### Interfaz pública de `dei-red` (T1.2)
- `mensajes`: `Sobre { v, mensaje: Mensaje }` (`#[serde(flatten)]`, tag `tipo`), `Mensaje` con las variantes `Hola`, `AsignarBloque`, `BloqueListo`, `Pedido`, `AbrirSesion`, `CerrarSesion`, `Activaciones`, `Token`, `Latido`, `Error(ErrorMsg)`; `VERSION_MAYOR = 0`. Los campos desconocidos se ignoran. Los `bytes` van como CBOR byte string (`serde_bytes`).
- `cuadro`: `codificar(&Sobre, limite) -> Vec<u8>` (longitud LEB128 + CBOR), `decodificar(cuerpo)`, `decodificar_cuadro(cuadro, limite)`, `escribir_cuadro` / `leer_cuadro` (async; `leer_cuadro` controla el límite antes de reservar memoria y la versión mayor antes de interpretar el resto). `LIMITE_POR_DEFECTO` = 64 MiB.
- `transporte`: `Red::iniciar(clave, mdns)` (dentro de un runtime tokio), `escuchar(multiaddr)`, `conectar(multiaddr) -> PeerId`, `abrir(peer) -> Conexion`, `aceptar() -> Receiver<(PeerId, Conexion)>`; `Conexion::{enviar, enviar_sobre, recibir, cerrar}`; `cargar_o_crear_clave(ruta)` (Ed25519, protobuf de libp2p). Protocolo `/dei/pipeline/0` sobre `libp2p-stream` (un stream por par y por sesión; ver reporte T1.2). **T1.10:** `Red::iniciar_con(clave, mdns, Option<ConfigRelay>)` (con `Some` el nodo sirve de relay v2), `reservar(relay) -> Multiaddr` (`.../p2p-circuit`), `esperar_directo(peer, max) -> Option<bool>` (resultado de DCUtR); comportamientos relay cliente, DCUtR, identify y AutoNAT v2. CLI: `dei relay --escuchar --clave [--max-circuito-bytes --max-circuito-seg --max-reservas --max-circuitos (32) --max-circuitos-por-par (8)]` e imprime sus límites efectivos, `dei nodo --relay <multiaddr>` (`--escuchar` opcional si hay `--relay`); el plan acepta multiaddr `/p2p-circuit`. **T1.28:** `Red::iniciar_con(clave, mdns, relay, solo_relay)`; `--solo-relay` (solo pruebas) en `dei nodo`, `dei red generar` y `dei red servir`: sin DCUtR ni conexiones directas, solo `/p2p-circuit`; el log de cada conexión dice `directa` o `por relay`; un circuito cortado por el relay da `ErrorRed::Transporte(MSG_CIRCUITO_CORTADO)` y el pedido falla sin colgarse.
- `datos` (T1.3): `a_bytes(&[f32], "f32"|"f16")` y `de_bytes(&[u8], formato)` para el campo `datos` de `activaciones` (`half` para f16).
- Campos opcionales nuevos (T1.3): `AsignarBloque.ruta` y `Activaciones.ultimo` (ver PROTOCOLO secciones 5.2 y 5.4). Reexporta `PeerId`, `Multiaddr` y `multiaddr`.
- `eco`: `servir(entrantes)` y `cliente(red, peer, pasos, dim, semilla) -> Informe` (JSON: pasos, errores, rtt_ms mediana y p95).
- `ErrorRed` (thiserror): `CuadroGrande`, `LongitudInvalida`, `Version`, `Remoto`, `Cerrada`, etc.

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
- `dei nodo --escuchar <multiaddr> --clave <archivo> [--hilos N] [--bloques <carpeta>] [--mmap] [--sin-repack] [--latencia-artificial-ms L] [--variacion-ms V] [--inactividad-seg S]` (T1.3, `nodo.rs`): nodo de cálculo. Por defecto precarga el bloque entero en RAM (`Motor::cargar_modelo_con(ruta, precargar=true)`, `use_mmap=false`, T1.3c); `--mmap` vuelve al mmap (solo para medir). Un hilo propio corre llama.cpp (un solo bloque por proceso; una `SesionBloque` por sesión); las tareas de red le mandan órdenes por un canal. Atiende `hola`, `asignar_bloque` (verifica el sha256 del archivo de `ruta`, carga y responde `bloque_listo`; repetir la misma asignación no recarga), `abrir_sesion`/`cerrar_sesion`, `activaciones` (con `siguiente` reenvía y devuelve hacia atrás el `token` del siguiente; si es el último muestrea con `muestreo.rs`: greedy con temperatura 0, si no temperatura + top_k + top_p con semilla). Paso fuera de orden → `error` `paso_fuera_de_orden`. **Sesiones huérfanas (T1.18):** cuando la conexión que abrió una sesión se cierra (limpio o con error) `atender` le manda `Orden::Cerrar` por cada sesión que esa conexión abrió, y el hilo de llama.cpp libera además las que llevan más de `--inactividad-seg` (120 por defecto) sin órdenes (`liberar_vencidas`; barrido cada ≤1 s). Las opciones de `ejecutar` van agrupadas en `OpcionesNodo`. Imprime por stderr `escuchando en <multiaddr>/p2p/<PeerId>`. Por cada paso imprime por stderr `calculo paso <n> <ms>` (ms de cálculo del bloque; T1.4). **Demora artificial (T1.7, solo para pruebas; 0 por defecto):** `--latencia-artificial-ms L` demora L/2 ms (± V/2 uniforme con `--variacion-ms V`) cada mensaje que el nodo recibe por una conexión entrante y L/2 cada mensaje que envía por ella (`Demora` en `nodo.rs`; el protocolo y el orden no cambian: la espera es en línea). Cada enlace entrante suma un RTT de ~L; lo que el nodo reenvía al siguiente y el `token` que vuelve no se demoran en él sino en el siguiente (que demora su propio enlace entrante): con N nodos en cadena un ciclo suma N·L, y con distintos L por nodo, la suma de los L. La espera es híbrida (sleep hasta ~18 ms antes del plazo y el resto cediendo el hilo) porque el timer de Windows redondea hacia arriba (~15,6 ms): con sleep simple L = 40 midió +68 ms.
- `dei red generar --plan <plan.toml> --prompt TEXTO --clave <archivo> [--mmap] [--sin-repack] [--tokens N] [--formato f32|f16] [--hilos N] [--temperatura T --top-k K --top-p P --semilla S]` (T1.3, `generar.rs`): coordinador + terminal en un proceso; corre el primer bloque (sin cabeza, con `TablaEmbedding`; precargado en RAM salvo `--mmap`), hace `hola` + `asignar_bloque` + `abrir_sesion` con cada nodo, prefill en lotes de hasta 512 y generación token por token. Imprime el texto y, en la última línea de stdout, un JSON con `tokens`, `tps_generacion` (`tokens - 1` decodes), `ms_token` (mediana, p95), `ms_prefill` y `ms_token_crudo`. Más `ms_local_crudo` (ms de cálculo del primer bloque por paso; T1.4). `--repeticiones N` (T1.18) repite la generación N veces en el mismo proceso (carga una vez el primer bloque y las conexiones; sesión y KV nuevos en cada una) e imprime una línea JSON por repetición. El modelo entero se carga solo como vocabulario (`Motor::cargar_vocabulario`, `vocab_only`): cargarlo completo, con su repack, agotaba la RAM del coordinador con Qwen3-30B.
- `dei red servir --plan <plan.toml> --clave <archivo> [--escuchar 127.0.0.1:8080] [--permitir-red] [--mmap] [--sin-repack] [--formato f32|f16] [--hilos N] [--reconexion-s 15] [--pensar] [--max-tokens-defecto 256] [--sistema <archivo>] [--calentar 64]` (T1.6, T1.9, T1.14; `servir.rs` + `api.rs`): el mismo coordinador de `generar` (mismo plan, mismos nodos, primer bloque precargado) que queda escuchando HTTP con el **formato de mensajes de la API de OpenAI** (solo formato: no usa ninguna cuenta ni servicio externo). Los nodos se conectan al arrancar (y se reconectan solos, ver T1.9 abajo); cada pedido abre una sesión nueva (KV limpio) y la cierra al terminar. Rutas:
  - `GET /v1/models`: un modelo, `id` = nombre del GGUF del plan sin extensión. No mira los nodos.
  - `GET /health` (T1.9): ping del protocolo a cada nodo del plan, en paralelo, cada uno por un stream aparte (no toca la conexión de los pedidos, así que sirve también mientras se genera): manda `hola` y espera el `hola` del nodo (PROTOCOLO.md no cambia; `latido` no tiene respuesta, por eso no sirve de ping). 200 si todos contestan, 503 si alguno no (tope de 3 s por nodo); en ambos casos `{"estado": "ok"|"degradado", "nodos": [{"nodo": "<multiaddr> (capas a..=b)", "ok", "rtt_ms", "error"}]}`. **T1.26 (calentamiento):** `--calentar N` (por defecto 64; 0 = apagado) genera N tokens con un prompt fijo y neutro después de conectar los nodos y antes de aceptar pedidos (salida descartada; sesión y KV se cierran como las de un pedido) y lo repite tras un pedido en que un nodo se reconectó con proceso nuevo (el nodo informó `ms_carga` > 0 en `bloque_listo`; PROTOCOLO.md no cambia). Mientras calienta, `/health` responde **503 `{"estado":"calentando"}`** (sin lista de nodos) y `POST /v1/chat/completions` responde 503 `server_error`; log: `calentamiento: N tokens en X s`. Medición en `docs/reportes/T1.26.md`.
  - `POST /v1/chat/completions`: `messages` (`system`/`user`/`assistant`; `content` texto o partes `text`), `max_tokens` (por defecto 256, se recorta a lo que entra en `contexto_max`), `temperature` (por defecto 1; 0 = greedy), `top_p`, `seed`, `stop` (hasta 4) y `stream`. El prompt se arma con la plantilla del propio GGUF (`LlamaModel::chat_template` + `apply_chat_template` de llama-cpp-2, `vendor/llama-cpp-2/src/model.rs:319` y `:541`; envueltas en `Modelo::plantilla_chat`, `dei-ggml`), y se tokeniza leyendo los marcadores como tokens especiales (`tokenizar_chat`). `finish_reason`: `stop` (fin de secuencia o `stop`) o `length`. Con `stream: true` responde Server-Sent Events `chat.completion.chunk` y `data: [DONE]`.
  - Respuesta: además de `usage` trae `timings` `{prompt_ms, generacion_ms, tok_s}` (T1.9). `prompt_ms` = prefill hasta tener el primer token; `generacion_ms` = el resto; `tok_s` = pasos de decodificación por segundo de `generacion_ms` (el primer token sale del prefill: la misma definición que `tps_generacion` de `generar`; 0 si no hubo ningún paso). Con `stream: true` van en el último trozo antes de `[DONE]` (el del `finish_reason`).
  - Errores: `{"error": {"message", "type"}}` con 400 (pedido inválido, modelo sin plantilla, prompt más largo que el contexto), 404, 429, 500 o **503** (T1.9: un nodo no responde; `type` `server_error`, `Retry-After: 15`, y el mensaje nombra al nodo con multiaddr y rango de capas: "el nodo 0 (/ip4/.../p2p/..., capas 14..=27) no responde: ..."). **Privacidad (T1.7):** si `--escuchar` no es loopback (`--permitir-red`), el 503 y `/health` no llevan multiaddr, identidad ni el texto del error de transporte: solo "el nodo N (capas A..=B) no responde" (`/health`: `nodo` = "nodo N (capas A..=B)", `error` = "no responde"); el detalle completo va a stderr de `servir`. En loopback sigue como en T1.9. Un error que no se atribuye a ningún nodo (`atribuir` devuelve el original) no se filtra: ese texto sale tal cual.
  - Nodo caído y reconexión (T1.9): un error de red en un pedido no se reintenta a mitad de generación; el pedido falla y, para saber qué nodo fue, `servir` hace el mismo ping a todos y nombra a los que no contestan (503; si todos contestan, queda el error original). Tras cualquier error de ese tipo se descartan todas las conexiones; el pedido siguiente las reabre (misma multiaddr e identidad del plan, `hola` + `asignar_bloque` + `bloque_listo`: en un nodo vivo no recarga nada) con espera creciente 0,5 / 1 / 2 / 4 s hasta `--reconexion-s` (15 por defecto; es el tope para *empezar* un intento: un intento en curso no se corta, cargar un bloque puede tardar). Si no se logra: 503 con el último error. Un nodo que contesta con otra identidad que la del plan es un error inmediato (no se reintenta, no se acepta). `dei nodo` descarta su conexión al siguiente cuando falla, para reabrirla cuando el siguiente vuelva.
  - Se ignoran sin error `model`, `n`, `tools` y demás campos que DEI no usa.
  - Pensamiento, largo y sistema (T1.14): en plantillas con bloque `<think>` (Qwen3, Qwen3.6; `Modelo::plantilla_tiene_pensamiento` mira el texto de la plantilla del GGUF) el prompt se arma como la plantilla con `enable_thinking=false`: se agrega `<think>

</think>

` después del marcador del asistente (`Modelo::plantilla_chat_pensando`). Se enciende con `chat_template_kwargs.enable_thinking: true` en el pedido o con `--pensar` en el servidor (el pedido manda sobre el servidor). `--max-tokens-defecto` reemplaza el 256 fijo cuando el pedido no trae `max_tokens`. `--sistema <archivo>` antepone ese texto como mensaje `system` si el pedido no trae ninguno (ejemplo: `docs/sistema-breve.md`). El caché de prefijo sigue sin existir: ver `docs/diseno/cache-prefijo.md` (propuesta) y la medición de 5 turnos en `docs/reportes/T1.14.md`.
  - Limitaciones: **un pedido a la vez** (si llega otro mientras se genera: 429 con `Retry-After`, no se encola); **solo `127.0.0.1` por defecto** y sin autenticación (otra dirección exige `--permitir-red` y avisa); sin `tools`, imágenes ni embeddings; el GGUF tiene que traer `tokenizer.chat_template` (OLMoE-1B-7B-0924 base no la trae: responde 400); si un nodo falla a mitad de un pedido, ese pedido falla (no se reintenta) y los siguientes se recuperan solos cuando el nodo vuelve (T1.9). Un nodo libera las sesiones abiertas cuando el coordinador se cae (T1.18). `servir` carga el primer bloque una sola vez (`cargar_modelo_con` fuera del bucle de pedidos); cada pedido solo abre un `SesionBloque` nuevo.
- Transferencia de bloques (T1.11, `transferencia.rs`, PROTOCOLO 5.6): con `--bloques <carpeta>`, un `asignar_bloque` sin `ruta` hace que el nodo baje `<carpeta>/<modelo.id>` del coordinador con `pedir_bloque`/`trozo_bloque` (trozos de 4 MiB, reanudable desde `<id>.parcial`, sha256 verificado antes de cargar). Un archivo existente con otro sha256 pasa a `.viejo[.N]`; nunca se borra un bloque. El coordinador (`generar.rs::conectar_nodo`) sirve desde `origen` del plan con `responder_pedido`. `nombre_valido` rechaza separadores y `..` en el nombre (viene de la red).
- `dei bloque manifiesto --modelo X --cortes 0-17s,18-47 --salida m.toml [--carpeta D]` (T1.11, `manifiesto.rs`): corta cada bloque (`s` = sin cabeza), mide bytes y sha256 y escribe `[modelo]` (nombre, sha256, bytes) + `[[bloques]]` (archivo, desde, hasta, sin_cabeza, bytes, sha256). Sin `--carpeta` los bloques cortados se borran. El plan todavia no lee el manifiesto: el sha256 se copia a mano.
- Plan TOML (`plan.rs`; T1.11: nodo con `origen` = archivo del bloque en el coordinador y `ruta` opcional): `modelo` (GGUF entero: tokeniza y da la tabla de embedding), `contexto_max` (2048 por defecto), `[primer_bloque]` (`ruta`, `hasta`; empieza en la capa 0) y `[[nodos]]` en orden de capas (`multiaddr` con `/p2p/<PeerId>`, `ruta` del bloque en ese nodo, `desde`, `hasta`, `sha256` del archivo del bloque). Se valida: nodo sin PeerId, capas contiguas, sha256 de 64 hexadecimales.
- `dei red eco --escuchar <multiaddr> --clave <archivo>` / `dei red eco --conectar <multiaddr> --clave <archivo> [--pasos N] [--dim D] [--semilla S] [--mdns]` (T1.2): prueba de eco entre dos procesos; el que conecta imprime el JSON del informe. La clave se crea si no existe.
- `dei info`: info del sistema de llama.cpp.
- `dei verificar <ruta>`: valida los bytes mágicos GGUF; salida 1 si falla.
- `dei modelo <ruta>`: arquitectura, parámetros (miles de millones), tamaño (GB), capas, expertos, contexto y vocabulario.
- `dei generar <ruta> [--prompt TEXTO] [--tokens N] [--hilos N] [--sin-repack]`: texto greedy y tokens/s del prompt y de la generación.
- `dei referencia <ruta> [--origen TEXTO] [--prompt TEXTO] [--tokens N] [--hilos N]`: imprime por stdout el JSON de referencia greedy (modelo, sha256, llama-cpp-2, CPU, prompt, tokens, texto). Regenera `docs/benchmarks/referencia-greedy.json`.
- `dei bench <ruta> [--repeticiones N] [--hilos N] [--json]`: pp512 y tg128 (media y desvío), RAM tras la carga y pico, segundos de carga. Una pasada de calentamiento no se cuenta.
- `dei bloque cortar --modelo X --desde I --hasta J --salida Y.gguf [--sin-cabeza]`: ver `cortar_bloque`; imprime tensores, tamaño y MB agregados.
- `dei bloque medir --entero X [--bloques A.gguf B.gguf] [--bloques-sin-cabeza C.gguf B.gguf] [--tokens 128] [--repeticiones 5] [--hilos N] [--sin-repack]`: tg del modelo entero contra los bloques en serie, por etapas (entero, bloques, sin cabeza; cada etapa se carga, se mide con un calentamiento y se libera antes de la siguiente, para no tener nunca dos juegos de modelos en RAM; el intercalado se hace entre procesos, T1.5b); imprime el JSON crudo (tokens/s por repetición y ms por token de capas y de cabeza de cada bloque no final; los `--bloques-sin-cabeza` leen el embedding de `--entero`).
- `dei trazar <ruta> [--prompts JSON] [--salida CARPETA] [--docs CARPETA] [--max-tokens N] [--hilos N]`: corre los prompts de `docs/benchmarks/prompts-ruteo.json` con tiempos y ruteo. Escribe `trazas/<equipo>/<id>.jsonl` (una línea por token con los 8 expertos y pesos de cada capa; no se commitea) y `docs/benchmarks/tiempos-capa-<equipo>.json` y `.md` (promedio por capa de atención, router y expertos, % en expertos, y la sobrecarga de cada modo de traza).
- Rutas (T0.6): `trazar` y `analizar-ruteo` no dependen del directorio actual. Buscan la raíz del repo subiendo desde el directorio actual hasta el primer `Cargo.toml` con `[workspace]` (módulo `rutas`) y escriben ahí `trazas/` y `docs/benchmarks/`; si no la encuentran dan error y piden `--docs`/`--salida`/`--trazas`. `--docs` y `--salida` fuerzan otra carpeta.
- `dei analizar-ruteo [--trazas CARPETA] [--docs CARPETA] [--expertos N]`: lee todos los `.jsonl` de `trazas/<equipo>` (cada archivo es un prompt; valida posiciones continuas, mismas capas y k en todas las líneas, ids en `0..E`, sin expertos repetidos en una capa) y escribe `docs/benchmarks/ruteo-<equipo>.json` y `.md`. `E` sale de `--expertos` o, si no se da, del mayor id + 1 de los datos. Módulo `analisis/` de `dei-cli` (sin crate nuevo). Métricas, por capa, en total y separadas por fase (`prompt` y `generado`), cada una contra su línea de base: (1) solapamiento entre tokens seguidos contra azar uniforme k²/E y contra barajado entre prompts; (2) caché LRU de 8, 16, 24 y 32 expertos por capa contra el mismo cálculo con los tokens barajados; (3) popularidad (top 8 y 16, entropía normalizada, máximo/medio, nunca usados); (4) coactivación con lift; (5) predicción de la capa L+1 desde la L dejando un prompt afuera, contra los más populares; (6) concentración de pesos; (7) bucles de 8-gramas en lo generado; (8) tabla por prompt. Sorteos con SplitMix64 propio y semilla fija (`SEMILLA` en `analisis/mod.rs`) y 20 repeticiones: mismas trazas, mismo JSON (sin fecha adentro).
- `--hilos 0` (en `generar`, `referencia`, `bench` y `trazar`) = núcleos físicos del equipo (`num_cpus`), calculado en `dei-cli` y pasado explícito a llama.cpp, que con 0 usa un 4 fijo. Los JSON guardan `hilos` (usados) y `hilos_pedidos`.
- Opción global `--verbose`: muestra los logs de llama.cpp (por defecto se descartan).
- Test contra la referencia (`#[ignore]`, en `dei-cli`): `cargo test --workspace -- --ignored` compara los tokens con `docs/benchmarks/referencia-greedy.json`; si el sha256 de `DEI_MODELO_PRUEBA` no coincide, falla antes de comparar. Con solo `tiempos` los tokens tienen que ser idénticos a la referencia; con `ruteo` (logits de todo el prompt) el test informa si difieren, sin fallar.
- `dei equipo medir [--archivo X] [--modelo Y.gguf]` (T1.12a, `crates/dei-cli/src/equipo.rs`): JSON con núcleos físicos y lógicos, RAM total y libre (PowerShell en Windows, `/proc/meminfo` en Linux; `null` si el sistema lo niega, p. ej. por SSH sin admin), ancho de banda de lectura de memoria (buffer de 1 GiB, 1 hilo y N hilos físicos, mediana de 5), disco con `--archivo` (lectura secuencial de 1 MiB y aleatoria de 4 KiB y 64 KiB sin caché del sistema: `FILE_FLAG_NO_BUFFERING` en Windows, `O_DIRECT` en Linux; clase HDD/SSD/NVMe) y con `--modelo` los bytes leídos por token en decode (`gguf::leer_cabecera` da tensores y `expert_used_count`) y el techo `tok/s <= GB/s de N hilos / bytes por token`.
- `dei estimar --modelo X.gguf --equipo a.json [--equipo b.json] [--latencia-ms L] [--corte K]` (T1.12b, `crates/dei-cli/src/estimador.rs`): con los JSON de `dei equipo medir` (RAM libre obligatoria; disco opcional, sin él se asume NVMe) imprime tok/s de cada equipo solo y, con 2 equipos, repartido en cadena (corte dado o el mejor). Cuenta: ms/token de un bloque = bytes activos / (GB/s × eficiencia); la eficiencia depende de residente/RAM libre (≤ 1: 1,00; ≤ 1,3: 0,95; > 1,3 con NVMe/SSD: recta 0,88→0,45 entre r = 1,39 y 1,89, piso 0,20; HDD: 1 tok/s del modelo entero); el repartido suma los dos bloques + L + 3 ms por enlace. Constantes con fuente en el módulo; validación y límites en `docs/reportes/T1.12b.md`. Solo 2 equipos por ahora. T1.21: cada equipo solo y el repartido suman `arranque_s` y `tok_s_primeros_n` (`--primeros N`, 128 por defecto): el bloque con mmap (1 < r ≤ 1,3) paga un exceso `a·exp(−t/52)` ms por token. T1.24 (estimador v1): la amplitud `a` es por rol, sin escala por GB (coordinador 105,29 ms ≈ 5,4 s; nodo 57,31 ms ≈ 2,95 s; un punto medido por rol), el repartido informa también `arranque_nodo_s`; se suma un costo de contexto `0,00279·posición` ms por token (0 en la posición 0) y `tok_s` es el régimen en la posición 448 (centro de los tokens 385–512); la eficiencia con precarga (`EFIC_CABE`) pasa de 1,00 a 0,8567 (mediana de los `calculo paso` de régimen de la PC en T1.20 y T1.23). Validación cruzada T1.20 ↔ T1.23 contra el estimador de `main` en `docs/reportes/T1.24.md` (`scripts/validar-t124.py`). **Salida nueva** `--repartos` (con 2 equipos y opcional `--marcar-corte K`; reemplaza la salida normal): `{latencia_ms, primeros_n, repartos: [...]}` con todos los cortes cada 2 capas (0-1, 0-3, …, 0-45) y las dos asignaciones de coordinador (el primer bloque lo coordina; la cabeza de salida va en el último nodo), ordenados por tok/s en régimen; cada fila trae `puesto`, `coordina`, `nodo`, `capas_coordinador`, `capas_nodo`, los campos de `repartido` (`ms_primero`, `ms_segundo`, `ms_red`, `tok_s`, `arranque_s`, `arranque_nodo_s`, `tok_s_primeros_n`) y `marcas` (`mejor-1`, `mejor-2`, `referencia`). **T1.24b (formato del JSON de equipo):** campos opcionales `eficiencia` (fracción del techo con el bloque en RAM, propia del equipo; si falta se usa 0,8567 y la salida trae `advertencias: ["<equipo>: eficiencia sin calibrar ..."]`) y `factor_mmap` (0 < f ≤ 1, penalización relativa por paginar, solo con 1 < r ≤ 1,3; si falta, 1). Desaparece `EFIC_MMAP`: con mmap la eficiencia es `eficiencia × factor_mmap`; la recta de r > 1,3 sigue absoluta. Calibración y validación cruzada en `docs/reportes/T1.24b.md` (`scripts/validar-t124b.py`).
- `dei simular` (T0.8, `crates/dei-cli/src/simulador/`, sin crate nuevo): simulador de dos nodos. `dei simular calibrar` lee los archivos de `docs/benchmarks/` (más el GGUF de `DEI_MODELO_PRUEBA` o `--modelo`) y escribe `sim/calibracion.json`: cada valor con `archivo` y `sha256` del archivo de origen, o `null` con `motivo` (los `null` se listan al terminar). `dei simular` (opciones `--escenario <archivo>`, `--docs <carpeta>`, `--semilla <n>`, por defecto 8) corre todos los `sim/escenarios/*.toml` y escribe `docs/benchmarks/simulacion-dos-nodos.json` y `.md` (con semilla, commit y sha256 de la calibración; sin fecha: misma semilla, mismo JSON). Módulos: `motor.rs` (lógica pura, sin archivos), `calibracion.rs`, `escenario.rs` (TOML → motor), `informe.rs` y `mod.rs` (ajustes y validación).

### Fórmulas de `dei simular` (documentadas también en `simulador/motor.rs`)
- Unidades: `capas + 1` (la salida cuenta como una); un bloque de `n` capas pesa `n / (capas + 1)` y el último suma la salida. Saltos por pasada: cambios de nodo en el anillo `origen → bloques → origen`; local = 0.
- Generación, pasada de `b` tokens: `Σ frac · t_nodo(b) + viajes · RTT + saltos · bytes/ancho_banda`, con `t_nodo(1) = ms_token_tg` y `t_nodo(b>1) = t_lote(b)`; bytes por salto = `n_embd · bytes_por_valor · b`. Adivinar: `b = D + 1`, pasadas = `ceil(respuesta / tokens_por_pasada)`.
- Prefill sin pipeline (RPC): por trozo de `ubatch` (512) tokens, `Σ frac · ms_token_pp · n + viajes · RTT + saltos · bytes(n)/ancho_banda`. Prefill en pipeline por trozos de `u` (64): cada salto y cada bloque es una etapa; tiempo = llenado + (trozos − 1) · etapa más lenta (con un trozo da lo mismo que sin pipeline).
- RTT por viaje: despierto (lista caliente, o lognormal con mediana y p95) o dormido (lista fría). Sin latido: cada viaje paga el despertar con probabilidad `p_despertar` y el primer viaje de la consulta también si `pausa_s > 0`. Con latido, nunca. Ráfagas: Poisson sobre el tiempo simulado; durante la ráfaga el RTT repite las muestras observadas.
- Retorno de logits (T0.8j): `[escenario.red] bytes_retorno_por_token` (opcional, 0 por defecto; con 0 todo resultado es idéntico al anterior). Suma `bytes · b · 8 / (ancho_banda_mbps · 1e3)` ms a cada pasada de generación (`b` = tokens de la pasada; 1 sin adivinar) y una sola vez al prefill (solo vuelve el último logit); solo si hay red. `condicion = "sesion"` toma el RTT (`principal/ping-200/mediana_ms`, constante) y el ancho de banda (`principal/m5/mediana_inverso`) de `docs/benchmarks/sesion-DESKTOP-3HOB43F.json` vía `sim/calibracion.json` (claves nuevas: `configs.M3_sesion`, `configs.M4_sesion`, `rtt.principal_a_melina__sesion`, `ancho_banda_mbps.sesion_nodo_a_principal`). Roles de escenario: `ajuste_viajes` ahora es `cal-M3-sesion`; `cal-B-maximo` es `control` (fila sin criterio); `nulo = "<config>"` agrega la fila del modelo nulo; `nota` va al informe.
- Monte Carlo: 2000 corridas por escenario con `StdRng::seed_from_u64(semilla)`; p95 = valor ordenado en la posición `round(0,95·(n−1))`. Ajustes por bisección sobre la media de ms/token: `viajes_por_token` del RPC (B con Wi-Fi en máximo) y `p_despertar` (B con Wi-Fi original).

### `dei simular` grande (T0.8b, mismo módulo `simulador/`, sin crate nuevo)
El modo «fracciones» de T0.8 (`dei simular`) no cambia (`sim/escenarios/grande.toml` queda fuera de su lectura). Comandos nuevos:
- `dei simular gguf <ruta>`: lee solo la cabecera del GGUF (`gguf.rs`) y escribe `sim/modelos/olmoe-gguf.json` (parámetros y bytes por capa: atención, router, expertos, otros; salida; embedding; bits por peso).
- `dei simular ruteo [--trazas CARPETA]`: desde `trazas/<equipo>` (expertos por id, fase generada) escribe `sim/ruteo-OLMoE.json` con P(remoto) y la fragilidad para m = 2, 4, 8, 16 y u = 0, 2, 5, 10 % (`ruteo.rs`); lleva el sha256 de cada traza.
- `dei simular grande [--escenario ARCHIVO] [--docs CARPETA] [--semilla N]`: lee `sim/escenarios/grande.toml`, `sim/calibracion.json`, `sim/modelos/*.toml` y escribe `docs/benchmarks/simulacion-grande.json` y `.md` (semilla, commit, sha256 de cada entrada, margen contra 2 tok/s). Módulos: `grande.rs` (lógica pura), `perfil.rs` (config.json de Hugging Face → parámetros y bytes), `grande_cmd.rs` (archivos e informe).
- Campo `base` del escenario de `dei simular grande` (T0.12): `base = "<ruta relativa al archivo>"` de primer nivel. Se lee la base entera y cada sección de primer nivel presente en el archivo la reemplaza completa (sin mezcla campo por campo). Una sola base: si la base tiene `base`, es error; si no existe, el error trae la ruta. La base entra a las `entradas` con su sha256. `sim/escenarios/grande-qwen/*.toml` usan `base = "../grande.toml"` (`leer_grande` en `grande_cmd.rs`).
- `dei analizar-ruteo` suma al JSON y al `.md` la distribución de la parte del 7.º y 8.º experto en el top-k renormalizado (`pesos.cola`).
- `dei analizar-conjunto [--trazas CARPETA] [--docs CARPETA]` (E2, módulo `analisis/conjunto.rs`): solo lee las trazas (sin correr el motor) y escribe `docs/benchmarks/conjunto-<equipo>.json` y `.md`. Mide por prompt, capa y fase: expertos distintos / E (cortes 16, 32, 64, 128 y todos), contra una base barajada entre prompts (`StdRng`, semilla `SEMILLA`, 20 repeticiones); cobertura del 90 %; bloques de 16 y 32 expertos tocados; etiquetas de expertos por el texto de los tokens que los eligen (top 15 sin stopwords, y fracción por clase); y localidad temporal (reuso con ventanas 1–16 y acumulado; precarga de M = k·{1,2,4,8} expertos según la ventana, contra azar y popularidad sin la conversación). Usa `texto` de `LineaJson`, opcional en trazas viejas.

Fórmulas (también en el encabezado de `simulador/grande.rs` y `simulador/perfil.rs`):
- Bytes activos por token: `Σ capas (atención + router + fijo + k/E · expertos) + salida` (el embedding lee una fila: no cuenta). `tg = a + bytes/BW`; `pp por token = 2 · parámetros_activos / FLOPS`. Cada nodo ajusta `BW` y `FLOPS` con un solo dato (su tg128 y su pp512 de OLMoE con k = 8); `a = 0` (supuesto).
- Parámetros por capa (perfil): atención GQA `d·H·hd + 2·d·Hkv·hd + H·hd·d`; MLA (aproximada) con las matrices `q_a, q_b, kv_a, kv_b, o`; router `d·E`; expertos `E·3·d·f`; compartidos `n_sh·3·d·f`; capa densa `3·d·intermediate_size`; salida y embedding `V·d`. Tamaño Q4_K_M = parámetros × bits/peso del GGUF de OLMoE (supuesto).
- Anillo de N nodos (principal, MELINA y chicos): capas contiguas en proporción a la RAM útil (16 GB → 11); por token, N saltos de `RTT/2` (supuesto) y `hidden·4 bytes/ancho_banda` por salto. «No entra» si los pesos y el KV no caben; nodos mínimos = el menor N que entra.
- D5 (expertos en un bloque): atención, router, compartidos y salida en la cabeza; expertos en m nodos (la cabeza guarda E/m). 1 RTT por capa si algún experto elegido es remoto (en paralelo): `P(remoto) = 1 − C(E/m, k)/C(E, k)` (hipergeométrica) o desde las trazas (OLMoE). Cómputo de expertos optimista (reparto ideal entre m).
- Fragilidad: se saltea el viaje de una capa si la parte remota del top-k renormalizado es menor que u; se pierde esa parte del peso. Calidad de la salida: no medida.
- Varios pedidos k: intercalado (periodo `max(latencia, k · etapa más lenta)`) o en lote (`t_lote(k)/t_lote(1)` de `lote-DESKTOP-3HOB43F.json` sobre el cómputo y k veces los bytes por salto); KV por pedido = `kv_bytes_token_capa · contexto · capas` (f16; MLA: caché comprimida).
- Perfiles de nodo: `mixta` (principal, MELINA y chicos de 8 GB supuestos, 5,5 GB útiles) y `11gb` (todos con la velocidad de la principal y 11 GB útiles); «nodos mínimos» se informa con los dos. Si una capa entera no entra en un nodo, `D5 con la mezcla` (cabeza = principal con atención, router, compartidos, salida y KV; expertos repartidos según la RAM libre). El informe desglosa ms/token en cómputo, RTT y bytes de los saltos y trae la predicción de Qwen3-30B-A3B entre las dos PC. `scripts/cpu-top.ps1` da el top de CPU en %; `scripts/medir-expertos-usados.ps1` mide k = 2, 4, 8, 16 con `llama-completion` (el JSON guarda solo texto: ver errores-T0.8b, punto 5).


### `dei simular esparsos` (T0.8d, mismo módulo `simulador/`, sin crate nuevo)
- `dei simular esparsos [--escenario ARCHIVO] [--docs CARPETA] [--semilla N]`: lee `sim/escenarios/esparsos.toml` (2000 corridas, semilla 8), `sim/calibracion.json` y `sim/modelos/*.toml` y escribe `docs/benchmarks/simulacion-esparsos.json` y `.md` (`esparsos.rs`). Trae: escenarios de gpt-oss-120b y Qwen3-Next con nodos de 11 GB solos (`11gb`) o con 1 nodo GPU supuesto (`gpu-ram`, `gpu-bw`); la predicción registrada; el hueco contra el piso de Qwen3-235B y GLM-4.5-Air; y el contraste de Qwen3-30B-A3B con el GGUF de T0.8c.
- `dei simular gguf <ruta> [--destino ARCHIVO]`: sin `--destino` escribe `sim/modelos/olmoe-gguf.json` (como antes); con `--destino`, la cabecera de otro modelo (`sim/modelos/qwen3-30b-a3b-gguf.json`).
- Desglose (también en `simulacion-grande.md`, tabla del anillo): `ms/token = cómputo + red + otros`. Cómputo = `Σ bytes_i/BW_i` (`grande.rs`, `computo_anillo`), red = `RTT/2` de los saltos + `hidden·4/ancho_banda` por salto, otros = lo que queda (hoy solo la latencia fija `a`, supuesta 0). Piso = bytes activos / BW de la principal.
- Colocación (`grande::Colocacion`): `PorRam` (T0.8b, por defecto) o `PorBw`: nodos por BW decreciente, cada uno lleno hasta su RAM útil; la salida va al último nodo con capas (o a uno aparte si no cabe) y los nodos vacíos salen del anillo (no pagan salto).
- Perfiles (`perfil.rs`): `atencion = "hibrida"` (Qwen3-Next: 1 de cada `full_attention_interval` capas completa con puerta en q, el resto Gated DeltaNet; experto compartido desde `shared_expert_intermediate_size`; sin la capa MTP), `num_local_experts` (gpt-oss) y bits por clase opcionales (`bits_expertos`, `bits_resto`, `bits_origen`: supuesto o un GGUF citado).
