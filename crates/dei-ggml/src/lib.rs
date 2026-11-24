// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unica puerta a llama.cpp/ggml. Unico crate del workspace con `unsafe` permitido.

use std::ffi::{CStr, c_void};
use std::num::NonZeroU32;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_sys_2::ggml_tensor;

/// Version exacta de llama-cpp-2 (fijada en Cargo.toml; un test comprueba que coincidan).
pub const VERSION_LLAMA_CPP_2: &str = "0.1.161";

/// Commit de llama.cpp que trae `llama-cpp-sys-2` 0.1.161 (deducido, ver ADR 0012).
pub const COMMIT_LLAMA_CPP: &str = "d81235049384534c167caea52b85a694f6103d14";

/// Maximo de tokens de prompt cuando se traza: con mas, llama.cpp parte el decode en
/// varios micro-lotes (`n_ubatch` = 512) y cada decode dejaria de ser un solo grafo.
pub const MAX_TOKENS_PROMPT_TRAZA: u32 = 512;

/// Texto fijo que se repite para armar prompts de largo exacto en los benchmarks.
const TEXTO_BENCH: &str =
    "The quick brown fox jumps over the lazy dog while distributed experts compute tokens. ";

/// Motor de llama.cpp: mantiene vivo el backend mientras exista.
pub struct Motor {
    backend: LlamaBackend,
}

/// Modelo GGUF cargado en memoria.
pub struct Modelo {
    modelo: LlamaModel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InfoModelo {
    /// Metadato `general.architecture`.
    pub arquitectura: String,
    pub parametros: u64,
    pub tamano_bytes: u64,
    /// `<arq>.block_count`.
    pub capas: u32,
    /// `<arq>.expert_count` (None si no es MoE).
    pub expertos: Option<u32>,
    /// `<arq>.expert_used_count`.
    pub expertos_usados: Option<u32>,
    pub contexto_entrenamiento: u32,
    pub vocabulario: u32,
    /// `<arq>.embedding_length` (ancho del estado oculto).
    pub n_embd: u32,
}

#[derive(Debug, Clone)]
pub struct OpcionesGeneracion {
    pub max_tokens: u32,
    pub contexto: u32,
    /// 0 = el valor fijo de llama.cpp (4, no los nucleos del equipo): para medir,
    /// pasar siempre una cantidad explicita.
    pub hilos: u32,
}

impl Default for OpcionesGeneracion {
    fn default() -> Self {
        OpcionesGeneracion {
            max_tokens: 64,
            contexto: 2048,
            hilos: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Generacion {
    pub texto: String,
    /// Ids generados, sin el prompt.
    pub tokens: Vec<i32>,
    pub tokens_prompt: u32,
    /// Tiempo de procesar el prompt.
    pub ms_prompt: f64,
    /// Tiempo de generar los tokens nuevos.
    pub ms_generacion: f64,
}

/// Velocidades medidas por `Modelo::medir` (tokens por segundo).
#[derive(Debug, Clone, Copy)]
pub struct Medicion {
    /// Procesar el prompt.
    pub pp_tps: f64,
    /// Generar tokens uno por uno.
    pub tg_tps: f64,
}

/// Que se registra en `generar_trazado`.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpcionesTraza {
    pub tiempos: bool,
    pub ruteo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fase {
    Prompt,
    Generado,
}

/// Que expertos eligio el router para un token, en cada capa.
#[derive(Debug, Clone, PartialEq)]
pub struct PasoRuteo {
    pub fase: Fase,
    pub pos: u32,
    pub token: i32,
    /// [capa][k] ids de experto.
    pub expertos: Vec<Vec<u8>>,
    /// [capa][k] pesos del router, mismo orden que `expertos`.
    pub pesos: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TiempoCapa {
    pub atencion_ms: f64,
    pub router_ms: f64,
    pub expertos_ms: f64,
}

/// Tiempos de un decode (un lote de tokens por el modelo entero).
#[derive(Debug, Clone, PartialEq)]
pub struct TiempoDecode {
    pub fase: Fase,
    pub tokens: u32,
    /// Preparacion del grafo y embedding, hasta el primer tensor `embd`.
    pub entrada_ms: f64,
    pub capas: Vec<TiempoCapa>,
    /// Del ultimo `l_out` a los logits.
    pub salida_ms: f64,
    /// Total del decode menos la suma de todos los segmentos.
    pub fuera_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Traza {
    pub ruteo: Vec<PasoRuteo>,
    pub tiempos: Vec<TiempoDecode>,
}

#[derive(Debug, thiserror::Error)]
pub enum ErrorGgml {
    #[error("no se pudo iniciar el motor de llama.cpp: {0}")]
    Inicio(String),
    #[error("no se pudo cargar el modelo: {0}")]
    Carga(String),
    #[error("no se pudo crear el contexto: {0}")]
    Contexto(String),
    #[error("no se pudo tokenizar el texto: {0}")]
    Tokenizacion(String),
    #[error("fallo al decodificar: {0}")]
    Decodificacion(String),
    #[error("fallo al trazar: {0}")]
    Traza(String),
}

/// Tensor del grafo que nos interesa, identificado por su nombre exacto
/// (los tensores vista llevan sufijos como ` (view)` y no cuentan).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Evento {
    /// `embd`: salida del embedding.
    Entrada,
    /// `ffn_inp-N`: fin de la atencion y del residual de la capa N.
    FfnInp(usize),
    /// `ffn_moe_topk-N`: ids (I32, `[k, n]`) de los expertos elegidos.
    Topk(usize),
    /// `ffn_moe_weights-N`: pesos (F32, `[1, k, n]`) de esos expertos.
    Pesos(usize),
    /// `l_out-N`: fin de la capa N.
    LOut(usize),
    /// `result_output`: logits.
    Salida,
}

/// Numero de capa a partir del texto que sigue al guion; None si no son solo digitos.
fn numero(bytes: &[u8]) -> Option<usize> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    bytes.iter().try_fold(0usize, |acc, d| {
        acc.checked_mul(10)?.checked_add(usize::from(d - b'0'))
    })
}

/// Clasifica un tensor por nombre sin reservar memoria (se llama por cada nodo del grafo).
fn clasificar(nombre: &[u8]) -> Option<Evento> {
    if nombre == b"embd" {
        return Some(Evento::Entrada);
    }
    if nombre == b"result_output" {
        return Some(Evento::Salida);
    }
    let con_capa = |prefijo: &[u8], f: fn(usize) -> Evento| {
        nombre.strip_prefix(prefijo).and_then(numero).map(f)
    };
    con_capa(b"ffn_inp-", Evento::FfnInp)
        .or_else(|| con_capa(b"ffn_moe_topk-", Evento::Topk))
        .or_else(|| con_capa(b"ffn_moe_weights-", Evento::Pesos))
        .or_else(|| con_capa(b"l_out-", Evento::LOut))
}

/// Lo que cambia en cada decode y lo que se va acumulando.
struct Datos {
    fase: Fase,
    tokens: Vec<i32>,
    pos0: u32,
    inicio: Instant,
    /// Fin del evento anterior, sin contar lo que tardo el propio callback.
    ultimo_fin: Instant,
    entrada_ms: f64,
    capas: Vec<TiempoCapa>,
    salida_ms: f64,
    /// [capa][i * k + j]
    ids: Vec<Vec<u8>>,
    pesos: Vec<Vec<f32>>,
    ruteo: Vec<PasoRuteo>,
    tiempos: Vec<TiempoDecode>,
    error: Option<String>,
}

/// Estado que ve el callback de ggml. Vive en un `Box` creado antes que el contexto y
/// destruido despues (ver `generar_interno`), porque llama.cpp guarda el puntero.
struct EstadoTraza {
    tiempos: bool,
    ruteo: bool,
    n_capas: usize,
    k: usize,
    /// Fuera del `Mutex` para poder marcarlo aunque un panico lo envenene.
    panico: AtomicBool,
    datos: Mutex<Datos>,
}

impl EstadoTraza {
    fn nuevo(opciones: OpcionesTraza, n_capas: usize, k: usize) -> Self {
        let ahora = Instant::now();
        EstadoTraza {
            tiempos: opciones.tiempos,
            ruteo: opciones.ruteo,
            n_capas,
            k,
            panico: AtomicBool::new(false),
            datos: Mutex::new(Datos {
                fase: Fase::Prompt,
                tokens: Vec::new(),
                pos0: 0,
                inicio: ahora,
                ultimo_fin: ahora,
                entrada_ms: 0.0,
                capas: Vec::new(),
                salida_ms: 0.0,
                ids: vec![Vec::new(); n_capas],
                pesos: vec![Vec::new(); n_capas],
                ruteo: Vec::new(),
                tiempos: Vec::new(),
                error: None,
            }),
        }
    }

    fn datos(&self) -> MutexGuard<'_, Datos> {
        self.datos.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Decide en la fase `ask` si el tensor nos interesa (sin tocar sus datos).
    fn quiere(&self, evento: Evento) -> bool {
        match evento {
            Evento::Entrada | Evento::Salida => self.tiempos,
            Evento::FfnInp(n) | Evento::LOut(n) => self.tiempos && n < self.n_capas,
            Evento::Topk(n) => (self.tiempos || self.ruteo) && n < self.n_capas,
            Evento::Pesos(n) => self.ruteo && n < self.n_capas,
        }
    }

    /// Prepara el estado antes de cada `decode`.
    fn empezar(&self, fase: Fase, tokens: &[i32], pos0: u32) {
        let mut d = self.datos();
        d.fase = fase;
        d.tokens.clear();
        d.tokens.extend_from_slice(tokens);
        d.pos0 = pos0;
        d.entrada_ms = 0.0;
        d.salida_ms = 0.0;
        d.capas.clear();
        d.capas.resize(self.n_capas, TiempoCapa::default());
        // Se vacian para que datos de un decode anterior nunca pasen por actuales.
        d.ids.iter_mut().for_each(Vec::clear);
        d.pesos.iter_mut().for_each(Vec::clear);
        d.inicio = Instant::now();
        d.ultimo_fin = d.inicio;
    }

    /// Error pendiente del callback (panico o dato inesperado), si lo hubo.
    fn error(&self) -> Option<String> {
        if self.panico.load(Ordering::Relaxed) {
            return Some("panico dentro del callback de evaluacion".into());
        }
        self.datos().error.clone()
    }

    /// Cierra un decode exitoso: guarda tiempos y arma los pasos de ruteo.
    fn terminar(&self) -> Result<(), String> {
        let mut d = self.datos();
        let total_ms = d.inicio.elapsed().as_secs_f64() * 1000.0;
        let n = d.tokens.len();
        if self.tiempos {
            let suma: f64 = d.entrada_ms
                + d.salida_ms
                + d.capas
                    .iter()
                    .map(|c| c.atencion_ms + c.router_ms + c.expertos_ms)
                    .sum::<f64>();
            let registro = TiempoDecode {
                fase: d.fase,
                tokens: u32::try_from(n).unwrap_or(u32::MAX),
                entrada_ms: d.entrada_ms,
                capas: d.capas.clone(),
                salida_ms: d.salida_ms,
                fuera_ms: total_ms - suma,
                total_ms,
            };
            d.tiempos.push(registro);
        }
        if self.ruteo {
            let k = self.k;
            for (capa, (ids, pesos)) in d.ids.iter().zip(&d.pesos).enumerate() {
                if ids.len() != n * k || pesos.len() != n * k {
                    return Err(format!(
                        "faltan datos de ruteo en la capa {capa}: {} ids y {} pesos para {n} tokens",
                        ids.len(),
                        pesos.len()
                    ));
                }
            }
            let pasos: Vec<PasoRuteo> = (0..n)
                .map(|i| PasoRuteo {
                    fase: d.fase,
                    pos: d.pos0 + u32::try_from(i).unwrap_or(u32::MAX),
                    token: d.tokens[i],
                    expertos: d
                        .ids
                        .iter()
                        .map(|v| v[i * k..(i + 1) * k].to_vec())
                        .collect(),
                    pesos: d
                        .pesos
                        .iter()
                        .map(|v| v[i * k..(i + 1) * k].to_vec())
                        .collect(),
                })
                .collect();
            d.ruteo.extend(pasos);
        }
        Ok(())
    }

    fn en_traza(self) -> Traza {
        let d = self
            .datos
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        Traza {
            ruteo: d.ruteo,
            tiempos: d.tiempos,
        }
    }

    /// Cuerpo del callback. `true` en `ask` = queremos ese tensor; `true` fuera de `ask` =
    /// seguir calculando (`false` aborta el decode, y el error queda en `datos.error`).
    fn procesar(&self, t: &ggml_tensor, ask: bool) -> bool {
        // SAFETY: `name` es un arreglo de 64 bytes que ggml_set_name termina siempre en NUL.
        let nombre = unsafe { CStr::from_ptr(t.name.as_ptr()) }.to_bytes();
        let Some(evento) = clasificar(nombre) else {
            return false;
        };
        if ask {
            return self.quiere(evento);
        }
        let ini = Instant::now();
        let mut d = self.datos();
        if d.error.is_some() {
            return false;
        }
        let ms = |d: &Datos| ini.saturating_duration_since(d.ultimo_fin).as_secs_f64() * 1000.0;
        let resultado = match evento {
            Evento::Entrada => {
                d.entrada_ms = ms(&d);
                Ok(())
            }
            Evento::Salida => {
                d.salida_ms = ms(&d);
                Ok(())
            }
            Evento::FfnInp(n) => {
                let valor = ms(&d);
                d.capas[n].atencion_ms = valor;
                Ok(())
            }
            Evento::LOut(n) => {
                let valor = ms(&d);
                d.capas[n].expertos_ms = valor;
                Ok(())
            }
            Evento::Topk(n) => {
                if self.tiempos {
                    let valor = ms(&d);
                    d.capas[n].router_ms = valor;
                }
                if self.ruteo {
                    self.leer_topk(&mut d, n, t)
                } else {
                    Ok(())
                }
            }
            Evento::Pesos(n) => self.leer_pesos(&mut d, n, t),
        };
        if let Err(mensaje) = resultado {
            d.error = Some(mensaje);
            return false;
        }
        // Lo que tardo el callback no se cuenta en el segmento siguiente. Los eventos que
        // no cierran segmento (Pesos) solo corren hacia adelante el ultimo fin.
        d.ultimo_fin = match evento {
            Evento::Pesos(_) => d
                .ultimo_fin
                .checked_add(ini.elapsed())
                .unwrap_or_else(Instant::now),
            _ => Instant::now(),
        };
        true
    }

    fn leer_topk(&self, d: &mut Datos, capa: usize, t: &ggml_tensor) -> Result<(), String> {
        let (k, n) = (self.k, d.tokens.len());
        if t.type_ != llama_cpp_sys_2::GGML_TYPE_I32 || dim(t, 0) != k || dim(t, 1) != n {
            return Err(format!(
                "ffn_moe_topk-{capa} tiene tipo {} y forma {:?}; se esperaba I32 [{k}, {n}]",
                t.type_, t.ne
            ));
        }
        if t.data.is_null() {
            return Err(format!("ffn_moe_topk-{capa} no tiene datos"));
        }
        // shortcut: lectura directa de `data`, solo valida con backend CPU; pasar a
        // ggml_backend_tensor_get si algun dia se suma GPU.
        let ids = &mut d.ids[capa];
        ids.clear();
        for i in 0..n {
            for j in 0..k {
                // SAFETY: el tensor ya fue calculado (fase !ask) y `data` apunta a memoria de
                // CPU valida para la forma `ne` con los pasos `nb` (puede ser una vista no
                // contigua del argsort, por eso se usan los strides). Lectura sin alineacion
                // supuesta, de 4 bytes dentro de ese rango.
                let id = unsafe {
                    t.data
                        .cast::<u8>()
                        .add(j * t.nb[0] + i * t.nb[1])
                        .cast::<i32>()
                        .read_unaligned()
                };
                ids.push(u8::try_from(id).map_err(|_| {
                    format!("ffn_moe_topk-{capa}: el experto {id} no entra en un u8")
                })?);
            }
        }
        Ok(())
    }

    fn leer_pesos(&self, d: &mut Datos, capa: usize, t: &ggml_tensor) -> Result<(), String> {
        let (k, n) = (self.k, d.tokens.len());
        if t.type_ != llama_cpp_sys_2::GGML_TYPE_F32
            || dim(t, 0) != 1
            || dim(t, 1) != k
            || dim(t, 2) != n
        {
            return Err(format!(
                "ffn_moe_weights-{capa} tiene tipo {} y forma {:?}; se esperaba F32 [1, {k}, {n}]",
                t.type_, t.ne
            ));
        }
        if t.data.is_null() {
            return Err(format!("ffn_moe_weights-{capa} no tiene datos"));
        }
        let pesos = &mut d.pesos[capa];
        pesos.clear();
        for i in 0..n {
            for j in 0..k {
                // SAFETY: igual que en `leer_topk`: tensor calculado, memoria de CPU valida
                // para `ne` y `nb`, lectura de 4 bytes sin suponer alineacion.
                let peso = unsafe {
                    t.data
                        .cast::<u8>()
                        .add(j * t.nb[1] + i * t.nb[2])
                        .cast::<f32>()
                        .read_unaligned()
                };
                pesos.push(peso);
            }
        }
        Ok(())
    }
}

/// Tamano de la dimension `i` de un tensor (usize::MAX si fuera negativo, para que no coincida).
fn dim(t: &ggml_tensor, i: usize) -> usize {
    usize::try_from(t.ne[i]).unwrap_or(usize::MAX)
}

/// Callback `cb_eval` de ggml. Un panico que cruza FFI aborta el proceso: se atrapa aca.
unsafe extern "C" fn callback_eval(t: *mut ggml_tensor, ask: bool, user_data: *mut c_void) -> bool {
    if t.is_null() || user_data.is_null() {
        return false;
    }
    // SAFETY: `user_data` es el `*const EstadoTraza` que puso `Modelo::contexto`; el estado
    // es un Box que el llamador mantiene vivo mas que el contexto, y aca solo se usa como
    // `&` (la parte mutable esta detras de Mutex/Atomic).
    let estado = unsafe { &*user_data.cast::<EstadoTraza>() };
    // SAFETY: ggml pasa un tensor valido durante toda la llamada y nadie lo muta en ella.
    let tensor = unsafe { &*t };
    match catch_unwind(AssertUnwindSafe(|| estado.procesar(tensor, ask))) {
        Ok(seguir) => seguir,
        Err(_) => {
            estado.panico.store(true, Ordering::Relaxed);
            false
        }
    }
}

/// Un `decode` con el estado de traza preparado antes y cerrado despues.
fn decodificar(
    ctx: &mut LlamaContext<'_>,
    lote: &mut LlamaBatch<'_>,
    estado: Option<&EstadoTraza>,
    fase: Fase,
    tokens: &[i32],
    pos0: u32,
) -> Result<(), ErrorGgml> {
    if let Some(e) = estado {
        e.empezar(fase, tokens, pos0);
    }
    let resultado = ctx.decode(lote);
    if let Some(e) = estado {
        // El error del callback es la causa; el del decode, su consecuencia.
        if let Some(mensaje) = e.error() {
            return Err(ErrorGgml::Traza(mensaje));
        }
    }
    resultado.map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
    if let Some(e) = estado {
        e.terminar().map_err(ErrorGgml::Traza)?;
    }
    Ok(())
}

/// Con `portable`, ggml no trae el CPU enlazado: hay que cargar las DLL de backends
/// (una por variante de CPU) de la carpeta del ejecutable antes de iniciar el backend.
/// ggml elige la mejor variante que soporte el CPU.
#[cfg(feature = "portable")]
fn cargar_backends_dinamicos() -> Result<(), ErrorGgml> {
    let exe = std::env::current_exe().map_err(|e| ErrorGgml::Inicio(e.to_string()))?;
    let carpeta = exe
        .parent()
        .ok_or_else(|| ErrorGgml::Inicio("el ejecutable no tiene carpeta".to_string()))?;
    // llama-cpp-2 hace expect() sobre la ruta: se valida aca para devolver error.
    if carpeta.to_str().is_none() {
        return Err(ErrorGgml::Inicio(format!(
            "la carpeta {} no es UTF-8",
            carpeta.display()
        )));
    }
    llama_cpp_2::llama_backend::load_backends_from_path(carpeta);
    Ok(())
}

impl Motor {
    /// Inicia el backend de llama.cpp. Llamar una sola vez por proceso.
    pub fn iniciar() -> Result<Motor, ErrorGgml> {
        #[cfg(feature = "portable")]
        cargar_backends_dinamicos()?;
        let backend = LlamaBackend::init().map_err(|e| ErrorGgml::Inicio(e.to_string()))?;
        Ok(Motor { backend })
    }

    /// Descarta los logs de llama.cpp (por defecto salen por stderr).
    pub fn silenciar_logs(&mut self) {
        self.backend.void_logs();
    }

    /// Texto con la info del sistema que reporta llama.cpp (CPU, extensiones SIMD, backends).
    pub fn info_sistema(&self) -> String {
        // SAFETY: llama_print_system_info no recibe argumentos y devuelve un puntero a un
        // buffer estatico terminado en NUL, valido durante todo el proceso; se copia enseguida.
        unsafe {
            let ptr = llama_cpp_sys_2::llama_print_system_info();
            if ptr.is_null() {
                return String::new();
            }
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }

    /// Carga un modelo GGUF solo en CPU.
    pub fn cargar_modelo(&self, ruta: &Path) -> Result<Modelo, ErrorGgml> {
        // llama-cpp-2 hace un debug_assert (panico) si la ruta no existe: se evita aca.
        if !ruta.is_file() {
            return Err(ErrorGgml::Carga(format!(
                "{} no existe o no es un archivo",
                ruta.display()
            )));
        }
        let params = LlamaModelParams::default().with_n_gpu_layers(0);
        let modelo = LlamaModel::load_from_file(&self.backend, ruta, &params)
            .map_err(|e| ErrorGgml::Carga(e.to_string()))?;
        Ok(Modelo { modelo })
    }
}

impl Modelo {
    fn meta_u32(&self, clave: &str) -> Option<u32> {
        self.modelo.meta_val_str(clave).ok()?.trim().parse().ok()
    }

    pub fn info(&self) -> InfoModelo {
        let arquitectura = self
            .modelo
            .meta_val_str("general.architecture")
            .unwrap_or_default();
        InfoModelo {
            parametros: self.modelo.n_params(),
            tamano_bytes: self.modelo.size(),
            capas: self
                .meta_u32(&format!("{arquitectura}.block_count"))
                .unwrap_or(0),
            expertos: self.meta_u32(&format!("{arquitectura}.expert_count")),
            expertos_usados: self.meta_u32(&format!("{arquitectura}.expert_used_count")),
            contexto_entrenamiento: self.modelo.n_ctx_train(),
            vocabulario: u32::try_from(self.modelo.n_vocab()).unwrap_or(0),
            n_embd: self
                .meta_u32(&format!("{arquitectura}.embedding_length"))
                .unwrap_or(0),
            arquitectura,
        }
    }

    /// Texto de un solo token (puede ser medio caracter UTF-8: se reemplaza lo invalido).
    pub fn texto_de_token(&self, token: i32) -> String {
        let bytes = self
            .modelo
            .vocab()
            .detokenize(&[LlamaToken(token)], false, false);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// `traza`: si hay que instalar el callback de ggml; el estado al que apunta tiene que
    /// vivir mas que el contexto que se devuelve (llama.cpp guarda el puntero).
    fn contexto(
        &self,
        motor: &Motor,
        n_ctx: u32,
        n_batch: u32,
        hilos: u32,
        traza: Option<&EstadoTraza>,
    ) -> Result<LlamaContext<'_>, ErrorGgml> {
        let n_ctx = NonZeroU32::new(n_ctx)
            .ok_or_else(|| ErrorGgml::Contexto("el contexto no puede ser 0".into()))?;
        let mut params = LlamaContextParams::default()
            .with_n_ctx(Some(n_ctx))
            .with_n_batch(n_batch);
        if hilos > 0 {
            let hilos = i32::try_from(hilos)
                .map_err(|_| ErrorGgml::Contexto("cantidad de hilos fuera de rango".into()))?;
            params = params.with_n_threads(hilos).with_n_threads_batch(hilos);
        }
        if let Some(estado) = traza {
            // SAFETY: `callback_eval` atrapa los panicos y solo usa `user_data` como
            // `&EstadoTraza`; el puntero sale de una referencia que, por el contrato de este
            // metodo, sobrevive al contexto (el unico llamador es `generar_interno`, que
            // recibe el estado desde afuera y destruye el contexto antes de volver).
            params = unsafe {
                params.with_cb_eval(
                    Some(callback_eval),
                    std::ptr::from_ref(estado).cast_mut().cast(),
                )
            };
        }
        self.modelo
            .new_context(&motor.backend, params)
            .map_err(|e| ErrorGgml::Contexto(e.to_string()))
    }

    /// Mide velocidad de proceso de prompt (`tokens_pp` tokens exactos) y de generacion
    /// (`tokens_tg` tokens, greedy, sin cortar en fin de secuencia para medir siempre lo mismo).
    pub fn medir(
        &self,
        motor: &Motor,
        tokens_pp: u32,
        tokens_tg: u32,
        hilos: u32,
    ) -> Result<Medicion, ErrorGgml> {
        let decod = |e: llama_cpp_2::DecodeError| ErrorGgml::Decodificacion(e.to_string());
        let lote_err =
            |e: llama_cpp_2::llama_batch::BatchAddError| ErrorGgml::Decodificacion(e.to_string());
        let vocab = self.modelo.vocab();
        let repetido = TEXTO_BENCH.repeat(tokens_pp as usize / 4 + 1);
        let mut tokens = vocab.tokenize(repetido.as_bytes(), vocab.should_add_bos(), false);
        if tokens.len() < tokens_pp as usize {
            return Err(ErrorGgml::Tokenizacion(format!(
                "no se lograron {tokens_pp} tokens de prompt"
            )));
        }
        tokens.truncate(tokens_pp as usize);

        let mut ctx = self.contexto(
            motor,
            tokens_pp + tokens_tg + 8,
            tokens_pp.max(1),
            hilos,
            None,
        )?;

        // pp: todo el prompt en un decode, logits solo del ultimo.
        let mut lote = LlamaBatch::new(tokens.len().max(1), 1);
        for (i, t) in tokens.iter().enumerate() {
            let pos = i32::try_from(i).map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
            lote.add(*t, pos, &[0], i + 1 == tokens.len())
                .map_err(lote_err)?;
        }
        let inicio = Instant::now();
        ctx.decode(&mut lote).map_err(decod)?;
        let pp_tps = tokens_pp as f64 / inicio.elapsed().as_secs_f64();

        // tg: un solo token de arranque (sin prompt largo) y despues tokens_tg pasos.
        ctx.clear_kv_cache();
        let mut muestreador = LlamaSampler::greedy();
        let mut token = tokens[0];
        lote.clear();
        lote.add(token, 0, &[0], true).map_err(lote_err)?;
        ctx.decode(&mut lote).map_err(decod)?;
        let inicio = Instant::now();
        for i in 1..=tokens_tg {
            token = muestreador.sample(&ctx, 0);
            lote.clear();
            lote.add(token, i32::try_from(i).unwrap_or(i32::MAX), &[0], true)
                .map_err(lote_err)?;
            ctx.decode(&mut lote).map_err(decod)?;
        }
        let tg_tps = tokens_tg as f64 / inicio.elapsed().as_secs_f64();
        Ok(Medicion { pp_tps, tg_tps })
    }

    /// Muestreo greedy (siempre el token mas probable): misma entrada -> misma salida.
    pub fn generar(
        &self,
        motor: &Motor,
        prompt: &str,
        opciones: &OpcionesGeneracion,
    ) -> Result<Generacion, ErrorGgml> {
        self.generar_interno(motor, prompt, opciones, None)
    }

    /// Igual que `generar` (mismo codigo), mas el registro que pida `traza`. Con `traza` en
    /// `{false, false}` no se instala ningun callback.
    pub fn generar_trazado(
        &self,
        motor: &Motor,
        prompt: &str,
        opciones: &OpcionesGeneracion,
        traza: OpcionesTraza,
    ) -> Result<(Generacion, Traza), ErrorGgml> {
        if !traza.tiempos && !traza.ruteo {
            return Ok((self.generar(motor, prompt, opciones)?, Traza::default()));
        }
        let info = self.info();
        let k = info.expertos_usados.unwrap_or(0) as usize;
        if info.capas == 0 || (traza.ruteo && k == 0) {
            return Err(ErrorGgml::Traza(
                "el modelo no informa capas o expertos usados (no es MoE)".into(),
            ));
        }
        // El estado se crea antes que el contexto (que vive dentro de `generar_interno`) y se
        // destruye despues de el.
        let estado = Box::new(EstadoTraza::nuevo(traza, info.capas as usize, k));
        let generacion = self.generar_interno(motor, prompt, opciones, Some(&estado))?;
        Ok((generacion, estado.en_traza()))
    }

    fn generar_interno(
        &self,
        motor: &Motor,
        prompt: &str,
        opciones: &OpcionesGeneracion,
        estado: Option<&EstadoTraza>,
    ) -> Result<Generacion, ErrorGgml> {
        let mut ctx = self.contexto(
            motor,
            opciones.contexto,
            opciones.contexto,
            opciones.hilos,
            estado,
        )?;

        let vocab = self.modelo.vocab();
        let del_prompt = vocab.tokenize(prompt.as_bytes(), vocab.should_add_bos(), false);
        if del_prompt.is_empty() {
            return Err(ErrorGgml::Tokenizacion("el prompt quedo sin tokens".into()));
        }
        let tokens_prompt = u32::try_from(del_prompt.len())
            .map_err(|_| ErrorGgml::Tokenizacion("prompt demasiado largo".into()))?;
        if tokens_prompt > opciones.contexto {
            return Err(ErrorGgml::Contexto(format!(
                "el prompt tiene {tokens_prompt} tokens y el contexto es {}",
                opciones.contexto
            )));
        }
        if estado.is_some() && tokens_prompt > MAX_TOKENS_PROMPT_TRAZA {
            return Err(ErrorGgml::Traza(format!(
                "el prompt tiene {tokens_prompt} tokens y para trazar el maximo es {MAX_TOKENS_PROMPT_TRAZA}"
            )));
        }
        // Con ruteo hacen falta logits de todos los tokens: sin ellos llama.cpp descarta,
        // antes del FFN de la ultima capa, los tokens que no los piden.
        let logits_de_todos = estado.is_some_and(|e| e.ruteo);

        let mut lote = LlamaBatch::new(del_prompt.len().max(1), 1);
        let ultimo = del_prompt.len() - 1;
        for (i, token) in del_prompt.iter().enumerate() {
            let pos = i32::try_from(i).map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
            lote.add(*token, pos, &[0], logits_de_todos || i == ultimo)
                .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
        }
        let ids_prompt: Vec<i32> = del_prompt.iter().map(|t| t.0).collect();
        let inicio = Instant::now();
        decodificar(&mut ctx, &mut lote, estado, Fase::Prompt, &ids_prompt, 0)?;
        let ms_prompt = inicio.elapsed().as_secs_f64() * 1000.0;

        let mut muestreador = LlamaSampler::greedy();
        let mut generados: Vec<LlamaToken> = Vec::new();
        let mut pos = i32::try_from(del_prompt.len())
            .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
        let inicio = Instant::now();
        let mut indice = lote.n_tokens() - 1;
        while u32::try_from(generados.len()).unwrap_or(u32::MAX) < opciones.max_tokens {
            let token = muestreador.sample(&ctx, indice);
            if vocab.is_eog(token) {
                break;
            }
            generados.push(token);
            lote.clear();
            lote.add(token, pos, &[0], true)
                .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
            decodificar(
                &mut ctx,
                &mut lote,
                estado,
                Fase::Generado,
                &[token.0],
                u32::try_from(pos).unwrap_or(u32::MAX),
            )?;
            pos += 1;
            indice = 0;
        }
        let ms_generacion = inicio.elapsed().as_secs_f64() * 1000.0;

        let bytes = vocab.detokenize(&generados, false, false);
        Ok(Generacion {
            texto: String::from_utf8_lossy(&bytes).into_owned(),
            tokens: generados.iter().map(|t| t.0).collect(),
            tokens_prompt,
            ms_prompt,
            ms_generacion,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    const PROMPT: &str = "The three most important ideas in distributed computing are";

    /// Un solo Motor por proceso: llama.cpp no admite iniciar el backend dos veces.
    fn motor() -> &'static Motor {
        static MOTOR: OnceLock<Motor> = OnceLock::new();
        MOTOR.get_or_init(|| Motor::iniciar().expect("el motor debe iniciar"))
    }

    fn cargar_de_entorno() -> Modelo {
        let ruta = std::env::var("DEI_MODELO_PRUEBA")
            .expect("falta la variable DEI_MODELO_PRUEBA con la ruta del GGUF de OLMoE");
        motor()
            .cargar_modelo(Path::new(&ruta))
            .expect("el modelo debe cargar")
    }

    #[test]
    fn la_version_declarada_coincide_con_cargo_toml() {
        let cargo = include_str!("../Cargo.toml");
        assert!(cargo.contains(&format!(
            "llama-cpp-2 = {{ version = \"={VERSION_LLAMA_CPP_2}\""
        )));
    }

    #[test]
    fn clasificar_nombres_de_tensores() {
        assert_eq!(clasificar(b"embd"), Some(Evento::Entrada));
        assert_eq!(clasificar(b"result_output"), Some(Evento::Salida));
        assert_eq!(clasificar(b"ffn_inp-0"), Some(Evento::FfnInp(0)));
        assert_eq!(clasificar(b"ffn_moe_topk-15"), Some(Evento::Topk(15)));
        assert_eq!(clasificar(b"ffn_moe_weights-7"), Some(Evento::Pesos(7)));
        assert_eq!(clasificar(b"l_out-3"), Some(Evento::LOut(3)));
    }

    #[test]
    fn clasificar_descarta_vistas_y_nombres_parecidos() {
        assert_eq!(clasificar(b"ffn_moe_topk-0 (view)"), None);
        assert_eq!(clasificar(b"ffn_moe_weights-0 (reshaped)"), None);
        assert_eq!(clasificar(b"ffn_moe_weights_norm-0"), None);
        assert_eq!(clasificar(b"ffn_inp-"), None);
        assert_eq!(clasificar(b"ffn_inp-+1"), None);
        assert_eq!(clasificar(b"l_out"), None);
        assert_eq!(clasificar(b"norm-0"), None);
        assert_eq!(clasificar(b""), None);
        // Un numero que desborda usize no es una capa valida.
        assert_eq!(clasificar(b"l_out-99999999999999999999999999"), None);
    }

    #[test]
    fn quiere_solo_lo_que_pidio_la_traza() {
        let solo_tiempos = EstadoTraza::nuevo(
            OpcionesTraza {
                tiempos: true,
                ruteo: false,
            },
            16,
            8,
        );
        assert!(solo_tiempos.quiere(Evento::LOut(15)));
        assert!(solo_tiempos.quiere(Evento::Topk(0)));
        assert!(!solo_tiempos.quiere(Evento::Pesos(0)));
        assert!(!solo_tiempos.quiere(Evento::LOut(16)));
        let solo_ruteo = EstadoTraza::nuevo(
            OpcionesTraza {
                tiempos: false,
                ruteo: true,
            },
            16,
            8,
        );
        assert!(solo_ruteo.quiere(Evento::Topk(0)));
        assert!(solo_ruteo.quiere(Evento::Pesos(0)));
        assert!(!solo_ruteo.quiere(Evento::FfnInp(0)));
        assert!(!solo_ruteo.quiere(Evento::Entrada));
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn medir_da_velocidades_positivas() {
        let m = cargar_de_entorno().medir(motor(), 64, 8, 0).unwrap();
        assert!(m.pp_tps > 0.0 && m.tg_tps > 0.0);
    }

    #[test]
    fn el_motor_inicia_y_reporta_info() {
        assert!(!motor().info_sistema().trim().is_empty());
    }

    #[test]
    fn cargar_ruta_inexistente_devuelve_error() {
        let r = motor().cargar_modelo(Path::new("no/existe.gguf"));
        assert!(matches!(r, Err(ErrorGgml::Carga(_))));
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn info_de_olmoe() {
        let info = cargar_de_entorno().info();
        assert_eq!(info.arquitectura, "olmoe");
        assert_eq!(info.capas, 16);
        assert_eq!(info.expertos, Some(64));
        assert_eq!(info.expertos_usados, Some(8));
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn generacion_determinista() {
        let modelo = cargar_de_entorno();
        let opciones = OpcionesGeneracion {
            max_tokens: 32,
            ..OpcionesGeneracion::default()
        };
        let a = modelo.generar(motor(), PROMPT, &opciones).unwrap();
        let b = modelo.generar(motor(), PROMPT, &opciones).unwrap();
        assert_eq!(a.tokens, b.tokens);
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn genera_texto_no_vacio() {
        let modelo = cargar_de_entorno();
        let g = modelo
            .generar(motor(), PROMPT, &OpcionesGeneracion::default())
            .unwrap();
        assert!(!g.tokens.is_empty());
        assert!(!g.texto.trim().is_empty());
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn sin_traza_da_lo_mismo_que_generar() {
        let modelo = cargar_de_entorno();
        let opciones = OpcionesGeneracion {
            max_tokens: 16,
            ..OpcionesGeneracion::default()
        };
        let normal = modelo.generar(motor(), PROMPT, &opciones).unwrap();
        let (con, traza) = modelo
            .generar_trazado(motor(), PROMPT, &opciones, OpcionesTraza::default())
            .unwrap();
        assert_eq!(normal.tokens, con.tokens);
        assert!(traza.ruteo.is_empty() && traza.tiempos.is_empty());
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn la_traza_de_ruteo_tiene_la_forma_esperada() {
        let modelo = cargar_de_entorno();
        let info = modelo.info();
        let (capas, k) = (info.capas as usize, info.expertos_usados.unwrap() as usize);
        let n_expertos = info.expertos.unwrap();
        let opciones = OpcionesGeneracion {
            max_tokens: 16,
            ..OpcionesGeneracion::default()
        };
        let (g, traza) = modelo
            .generar_trazado(
                motor(),
                PROMPT,
                &opciones,
                OpcionesTraza {
                    tiempos: true,
                    ruteo: true,
                },
            )
            .unwrap();

        let del_prompt = g.tokens_prompt as usize;
        assert_eq!(traza.ruteo.len(), del_prompt + g.tokens.len());
        for (i, paso) in traza.ruteo.iter().enumerate() {
            let fase = if i < del_prompt {
                Fase::Prompt
            } else {
                Fase::Generado
            };
            assert_eq!(paso.fase, fase, "fase del paso {i}");
            assert_eq!(paso.pos as usize, i, "posicion del paso {i}");
            assert_eq!(paso.expertos.len(), capas);
            assert_eq!(paso.pesos.len(), capas);
            for capa in 0..capas {
                let ids = &paso.expertos[capa];
                assert_eq!(ids.len(), k, "paso {i} capa {capa}");
                assert!(ids.iter().all(|&e| u32::from(e) < n_expertos));
                let mut ordenados = ids.clone();
                ordenados.sort_unstable();
                ordenados.dedup();
                assert_eq!(
                    ordenados.len(),
                    k,
                    "expertos repetidos en paso {i} capa {capa}"
                );
                let pesos = &paso.pesos[capa];
                assert_eq!(pesos.len(), k);
                assert!(
                    pesos.iter().all(|p| p.is_finite() && *p > 0.0),
                    "pesos no validos en paso {i} capa {capa}: {pesos:?}"
                );
            }
        }
        // Los tokens generados quedan en la traza en el mismo orden.
        let en_traza: Vec<i32> = traza.ruteo[del_prompt..].iter().map(|p| p.token).collect();
        assert_eq!(en_traza, g.tokens);

        assert_eq!(traza.tiempos.len(), 1 + g.tokens.len());
        for t in &traza.tiempos {
            assert_eq!(t.capas.len(), capas);
            assert!(t.total_ms > 0.0 && t.entrada_ms >= 0.0 && t.salida_ms >= 0.0);
            assert!(t.fuera_ms >= 0.0, "los segmentos suman mas que el total");
        }
    }
}
