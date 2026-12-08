// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unica puerta a llama.cpp/ggml. Unico crate del workspace con `unsafe` permitido.

pub mod expertos;
pub mod lote;
pub mod prefetch;
#[cfg(windows)]
pub mod sistema_windows;
pub mod tope_ram;

/// K4: el hilo actual pasa a prioridad baja (solo Windows; en otros sistemas no hace nada).
pub fn bajar_prioridad_hilo() {
    #[cfg(windows)]
    sistema_windows::bajar_prioridad_hilo();
}

use std::ffi::{CStr, CString, c_void};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::num::NonZeroU32;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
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

/// Politica de flash attention del contexto (T1.38b). `Auto` es el valor por defecto de llama.cpp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PoliticaFlash {
    #[default]
    Auto,
    On,
    Off,
}

impl PoliticaFlash {
    /// Valor del enum de llama.cpp (`llama_flash_attn_type`).
    pub fn como_llama(self) -> llama_cpp_sys_2::llama_flash_attn_type {
        match self {
            Self::Auto => llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_AUTO,
            Self::On => llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_ENABLED,
            Self::Off => llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_DISABLED,
        }
    }

    pub fn texto(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

impl std::str::FromStr for PoliticaFlash {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "auto" => Ok(Self::Auto),
            "on" => Ok(Self::On),
            "off" => Ok(Self::Off),
            otro => Err(format!("valor invalido '{otro}' (auto, on u off)")),
        }
    }
}

/// Motor de llama.cpp: mantiene vivo el backend mientras exista.
pub struct Motor {
    backend: LlamaBackend,
    /// Politica de flash attention de los contextos nuevos (T1.38b): 0 auto, 1 on, 2 off.
    flash_attn: std::sync::atomic::AtomicU8,
    /// Sin repack de pesos (`use_extra_bufts = false`): los expertos quedan en mmap (T1.31).
    sin_repack: std::sync::atomic::AtomicBool,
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
    #[error("no se pudo cortar el bloque: {0}")]
    Corte(String),
    #[error("fallo al ejecutar el bloque: {0}")]
    Bloque(String),
    #[error("el modelo no trae plantilla de chat (tokenizer.chat_template)")]
    SinPlantilla,
    #[error("no se pudo aplicar la plantilla de chat: {0}")]
    Plantilla(String),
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
        Ok(Motor {
            backend,
            flash_attn: 0.into(),
            sin_repack: false.into(),
        })
    }

    /// Apaga el repack de pesos de llama.cpp en las cargas siguientes (modelos mayores que la RAM, T1.31).
    pub fn sin_repack(&self, activo: bool) {
        self.sin_repack
            .store(activo, std::sync::atomic::Ordering::Relaxed);
    }

    /// Fija la flash attention de los contextos que se creen despues (T1.38b).
    pub fn flash_attn(&self, politica: PoliticaFlash) {
        let v = match politica {
            PoliticaFlash::Auto => 0,
            PoliticaFlash::On => 1,
            PoliticaFlash::Off => 2,
        };
        self.flash_attn
            .store(v, std::sync::atomic::Ordering::Relaxed);
    }

    /// Politica de flash attention vigente.
    pub fn politica_flash(&self) -> PoliticaFlash {
        match self.flash_attn.load(std::sync::atomic::Ordering::Relaxed) {
            1 => PoliticaFlash::On,
            2 => PoliticaFlash::Off,
            _ => PoliticaFlash::Auto,
        }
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

    /// Carga un modelo GGUF solo en CPU, con mmap (las paginas se leen del disco al usarlas).
    pub fn cargar_modelo(&self, ruta: &Path) -> Result<Modelo, ErrorGgml> {
        self.cargar_modelo_con(ruta, false)
    }

    /// Carga solo el vocabulario y los metadatos (sin pesos): para tokenizar y leer la info sin gastar RAM.
    pub fn cargar_vocabulario(&self, ruta: &Path) -> Result<Modelo, ErrorGgml> {
        if !ruta.is_file() {
            return Err(ErrorGgml::Carga(format!(
                "{} no existe o no es un archivo",
                ruta.display()
            )));
        }
        let params = LlamaModelParams::default().with_vocab_only(true);
        let modelo = LlamaModel::load_from_file(&self.backend, ruta, &params)
            .map_err(|e| ErrorGgml::Carga(e.to_string()))?;
        Ok(Modelo { modelo })
    }
    /// Igual que `cargar_modelo`; con `precargar` lee el archivo entero a RAM (sin mmap).
    pub fn cargar_modelo_con(&self, ruta: &Path, precargar: bool) -> Result<Modelo, ErrorGgml> {
        // llama-cpp-2 hace un debug_assert (panico) si la ruta no existe: se evita aca.
        if !ruta.is_file() {
            return Err(ErrorGgml::Carga(format!(
                "{} no existe o no es un archivo",
                ruta.display()
            )));
        }
        if !precargar {
            prefetch::preparar(ruta);
        }
        let params = LlamaModelParams::default()
            .with_n_gpu_layers(0)
            .with_use_mmap(!precargar)
            .with_use_extra_bufts(!self.sin_repack.load(std::sync::atomic::Ordering::Relaxed));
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
        let callback = traza.map(|estado| {
            (
                callback_eval as FnCallback,
                std::ptr::from_ref(estado).cast_mut().cast::<c_void>(),
            )
        });
        // SAFETY: `callback_eval` atrapa los panicos y solo usa `user_data` como
        // `&EstadoTraza`; el puntero sale de una referencia que, por el contrato de este
        // metodo, sobrevive al contexto (el unico llamador es `generar_interno`, que
        // recibe el estado desde afuera y destruye el contexto antes de volver).
        unsafe { self.contexto_con_callback(motor, n_ctx, n_batch, hilos, callback) }
    }

    /// # Safety
    /// Si hay `callback`, su puntero de usuario tiene que ser valido hasta que el contexto
    /// devuelto se destruya, y la funcion tiene que atrapar panicos.
    unsafe fn contexto_con_callback(
        &self,
        motor: &Motor,
        n_ctx: u32,
        n_batch: u32,
        hilos: u32,
        callback: Option<(FnCallback, *mut c_void)>,
    ) -> Result<LlamaContext<'_>, ErrorGgml> {
        let n_ctx = NonZeroU32::new(n_ctx)
            .ok_or_else(|| ErrorGgml::Contexto("el contexto no puede ser 0".into()))?;
        let mut params = LlamaContextParams::default()
            .with_n_ctx(Some(n_ctx))
            .with_n_batch(n_batch)
            .with_flash_attention_policy(motor.politica_flash().como_llama());
        if hilos > 0 {
            let hilos = i32::try_from(hilos)
                .map_err(|_| ErrorGgml::Contexto("cantidad de hilos fuera de rango".into()))?;
            params = params.with_n_threads(hilos).with_n_threads_batch(hilos);
        }
        if let Some((f, datos)) = callback {
            // SAFETY: por el contrato de esta funcion.
            params = unsafe { params.with_cb_eval(Some(f), datos) };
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
        self.generar_interno(motor, prompt, opciones, None, false)
    }

    /// Como `generar` para un prompt ya armado con la plantilla de chat: los marcadores
    /// (`<|im_start|>`) se leen como tokens especiales (K4).
    pub fn generar_chat(
        &self,
        motor: &Motor,
        prompt: &str,
        opciones: &OpcionesGeneracion,
    ) -> Result<Generacion, ErrorGgml> {
        self.generar_interno(motor, prompt, opciones, None, true)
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
        let generacion = self.generar_interno(motor, prompt, opciones, Some(&estado), false)?;
        Ok((generacion, estado.en_traza()))
    }

    fn generar_interno(
        &self,
        motor: &Motor,
        prompt: &str,
        opciones: &OpcionesGeneracion,
        estado: Option<&EstadoTraza>,
        chat: bool,
    ) -> Result<Generacion, ErrorGgml> {
        let mut ctx = self.contexto(
            motor,
            opciones.contexto,
            opciones.contexto,
            opciones.hilos,
            estado,
        )?;

        let vocab = self.modelo.vocab();
        let del_prompt: Vec<LlamaToken> = if chat {
            self.tokenizar_chat(prompt)
                .into_iter()
                .map(LlamaToken)
                .collect()
        } else {
            vocab.tokenize(prompt.as_bytes(), vocab.should_add_bos(), false)
        };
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

// ---------------------------------------------------------------------------------------------
// Bloques de capas (T1.1): cortar un GGUF y correr un bloque con entrada/salida de estado oculto.
// ---------------------------------------------------------------------------------------------

/// Que paso con un corte de GGUF (`cortar_bloque`).
#[derive(Debug, Clone, PartialEq)]
pub struct InformeCorte {
    pub arquitectura: String,
    pub capas_originales: u32,
    pub tensores: usize,
    pub bytes_archivo: u64,
    /// Bytes de tensores que no son del bloque pero llama.cpp exige para cargarlo:
    /// `token_embd` si `desde > 0`, `output_norm` + `output` si `hasta` no es la ultima capa.
    pub bytes_agregados: u64,
}

/// Numero N de un nombre `blk.N.resto`; None si no es un tensor de capa.
fn capa_de_tensor(nombre: &str) -> Option<(u32, &str)> {
    let resto = nombre.strip_prefix("blk.")?;
    let (n, cola) = resto.split_once('.')?;
    Some((n.parse().ok()?, cola))
}

fn cstring(texto: &str) -> Result<CString, ErrorGgml> {
    CString::new(texto).map_err(|_| ErrorGgml::Corte(format!("{texto:?} tiene un NUL")))
}

/// Deja el vocabulario de `dst` en un token (el primero de `src`): `tokenizer.ggml.tokens`,
/// `scores` y `token_type`. llama.cpp solo exige que `scores` y `token_type` tengan al menos tantos
/// elementos como `tokens` (llama-vocab.cpp:2519 y :2537); los ids especiales fuera de rango se
/// desactivan con una advertencia (:2653) y `merges` no se valida contra el vocabulario.
///
/// # Safety
/// `src` y `dst` tienen que ser contextos GGUF validos.
unsafe fn recortar_vocabulario(
    src: *mut llama_cpp_sys_2::gguf_context,
    dst: *mut llama_cpp_sys_2::gguf_context,
) -> Result<(), ErrorGgml> {
    use llama_cpp_sys_2 as sys;
    let corte = |m: String| ErrorGgml::Corte(m);
    // SAFETY: contextos validos por el contrato; los punteros que devuelve gguf viven en `src`
    // y se copian (cadena) o se leen 4 bytes (numeros) antes de seguir.
    unsafe {
        let clave = cstring("tokenizer.ggml.tokens")?;
        let id = sys::gguf_find_key(src, clave.as_ptr());
        if id < 0 || sys::gguf_get_arr_n(src, id) == 0 {
            return Err(corte("el modelo no tiene tokenizer.ggml.tokens".into()));
        }
        let primero = CString::from(CStr::from_ptr(sys::gguf_get_arr_str(src, id, 0)));
        let mut ptr = primero.as_ptr();
        sys::gguf_set_arr_str(dst, clave.as_ptr(), &raw mut ptr, 1);
        for nombre in ["tokenizer.ggml.scores", "tokenizer.ggml.token_type"] {
            let c = cstring(nombre)?;
            let id = sys::gguf_find_key(src, c.as_ptr());
            if id < 0 {
                continue;
            }
            let tipo = sys::gguf_get_arr_type(src, id);
            if tipo != sys::GGUF_TYPE_FLOAT32 && tipo != sys::GGUF_TYPE_INT32 {
                return Err(corte(format!("{nombre} no es un arreglo de 4 bytes")));
            }
            sys::gguf_set_arr_data(dst, c.as_ptr(), tipo, sys::gguf_get_arr_data(src, id), 1);
        }
    }
    Ok(())
}

/// Libera los contextos de GGUF y de ggml al salir, aunque el corte falle. `dst` se libera
/// antes que `ggml` porque sus tensores apuntan a ese contexto.
struct Liberar {
    src: *mut llama_cpp_sys_2::gguf_context,
    dst: *mut llama_cpp_sys_2::gguf_context,
    ggml: *mut llama_cpp_sys_2::ggml_context,
}

impl Drop for Liberar {
    fn drop(&mut self) {
        // SAFETY: los punteros salen de `gguf_init_from_file`/`gguf_init_empty` (o son nulos) y
        // solo se liberan aca, una vez.
        unsafe {
            for g in [self.src, self.dst] {
                if !g.is_null() {
                    llama_cpp_sys_2::gguf_free(g);
                }
            }
            if !self.ggml.is_null() {
                llama_cpp_sys_2::ggml_free(self.ggml);
            }
        }
    }
}

/// Escribe un GGUF con solo las capas `desde..=hasta` del original, renumeradas desde 0.
/// Siempre lleva `token_embd`, `output_norm` y `output` (llama.cpp los exige al cargar, ver
/// docs/reportes/T1.1.md). No carga los tensores en memoria: los copia por tramos.
///
/// `sin_cabeza` (solo si el bloque no es el ultimo, T1.1b): `token_embd` y `output` salen con
/// forma `{n_embd, 1}` y el vocabulario del tokenizador se recorta a un token. Un bloque asi no
/// tokeniza ni da logits utiles: solo recibe `embd` (ver `TablaEmbedding`).
pub fn cortar_bloque(
    origen: &Path,
    desde: u32,
    hasta: u32,
    salida: &Path,
    sin_cabeza: bool,
) -> Result<InformeCorte, ErrorGgml> {
    let c_salida = ruta_c(salida)?;
    let mut liberar = abrir_gguf(origen)?;
    // SAFETY: `src` y `ctx_ggml` son validos hasta que `liberar` se destruya.
    unsafe {
        cortar_interno(
            &mut liberar,
            origen,
            (desde, hasta),
            sin_cabeza,
            &c_salida,
            salida,
        )
    }
}

fn ruta_c(p: &Path) -> Result<CString, ErrorGgml> {
    cstring(
        p.to_str()
            .ok_or_else(|| ErrorGgml::Corte(format!("{} no es UTF-8", p.display())))?,
    )
}

/// Abre un GGUF sin cargar los datos (solo cabecera, metadatos e info de tensores).
fn abrir_gguf(origen: &Path) -> Result<Liberar, ErrorGgml> {
    let c_origen = ruta_c(origen)?;
    let mut ctx_ggml: *mut llama_cpp_sys_2::ggml_context = std::ptr::null_mut();
    // SAFETY: `ctx_ggml` es un puntero de salida valido y `c_origen` termina en NUL.
    let src = unsafe {
        llama_cpp_sys_2::gguf_init_from_file(
            c_origen.as_ptr(),
            llama_cpp_sys_2::gguf_init_params {
                no_alloc: true,
                ctx: &raw mut ctx_ggml,
            },
        )
    };
    let liberar = Liberar {
        src,
        dst: std::ptr::null_mut(),
        ggml: ctx_ggml,
    };
    if src.is_null() {
        return Err(ErrorGgml::Corte(format!(
            "{} no es un GGUF valido",
            origen.display()
        )));
    }
    Ok(liberar)
}

/// Un tensor del origen que entra al bloque.
struct Elegido {
    /// Indice en el GGUF de origen.
    indice: i64,
    nombre: String,
    /// Nombre en el bloque (las capas se renumeran desde 0).
    nuevo: String,
    /// Bytes que se copian (una fila si `sin_cabeza` recorta el tensor).
    bytes: u64,
    /// Bytes que no son del bloque pero llama.cpp exige.
    sobra: bool,
}

struct Seleccion {
    arquitectura: String,
    capas: u32,
    clave_bloques: CString,
    tensores: Vec<Elegido>,
}

/// Que tensores usa el bloque `desde..=hasta`: la unica fuente para `cortar_bloque` y
/// `rangos_bloque`, asi no pueden divergir. No modifica `src` ni `ctx`.
///
/// # Safety
/// `src` y `ctx` tienen que ser los de un `gguf_init_from_file` con `no_alloc`.
unsafe fn seleccionar(
    src: *mut llama_cpp_sys_2::gguf_context,
    ctx: *mut llama_cpp_sys_2::ggml_context,
    (desde, hasta): (u32, u32),
    sin_cabeza: bool,
) -> Result<Seleccion, ErrorGgml> {
    use llama_cpp_sys_2 as sys;
    let corte = |m: String| ErrorGgml::Corte(m);
    // SAFETY: (todo el bloque) `src` y `ctx` son validos por el contrato de la funcion; cada
    // cadena que devuelve gguf apunta a memoria del contexto y se copia enseguida.
    unsafe {
        let clave_arq = cstring("general.architecture")?;
        let id = sys::gguf_find_key(src, clave_arq.as_ptr());
        if id < 0 {
            return Err(corte("falta general.architecture".into()));
        }
        let arquitectura = CStr::from_ptr(sys::gguf_get_val_str(src, id))
            .to_string_lossy()
            .into_owned();
        let clave_texto = format!("{arquitectura}.block_count");
        let clave_bloques = cstring(&clave_texto)?;
        let id = sys::gguf_find_key(src, clave_bloques.as_ptr());
        if id < 0 {
            return Err(corte(format!("falta {clave_texto}")));
        }
        let capas = sys::gguf_get_val_u32(src, id);
        if desde > hasta || hasta >= capas {
            return Err(corte(format!(
                "rango {desde}..={hasta} fuera de las {capas} capas del modelo"
            )));
        }
        if sin_cabeza && hasta + 1 == capas {
            return Err(corte(
                "--sin-cabeza no vale para el ultimo bloque: necesita su cabeza".into(),
            ));
        }
        let mut tensores = Vec::new();
        for i in 0..sys::gguf_get_n_tensors(src) {
            let nombre = CStr::from_ptr(sys::gguf_get_tensor_name(src, i))
                .to_string_lossy()
                .into_owned();
            let nuevo = match capa_de_tensor(&nombre) {
                Some((n, cola)) if (desde..=hasta).contains(&n) => {
                    format!("blk.{}.{cola}", n - desde)
                }
                Some(_) => continue,
                None => nombre.clone(),
            };
            let mut bytes = sys::gguf_get_tensor_size(src, i) as u64;
            if sin_cabeza && matches!(nombre.as_str(), "token_embd.weight" | "output.weight") {
                let t = sys::ggml_get_tensor(ctx, cstring(&nombre)?.as_ptr());
                if t.is_null() {
                    return Err(corte(format!("el tensor {nombre} no esta en el contexto")));
                }
                // Una sola fila: `nb[1]` es el tamano de una fila en bytes, de cualquier tipo.
                bytes = (*t).nb[1] as u64;
            }
            let sobra = (nombre == "token_embd.weight" && desde > 0)
                || (matches!(nombre.as_str(), "output_norm.weight" | "output.weight")
                    && hasta + 1 < capas);
            tensores.push(Elegido {
                indice: i,
                nombre,
                nuevo,
                bytes,
                sobra,
            });
        }
        Ok(Seleccion {
            arquitectura,
            capas,
            clave_bloques,
            tensores,
        })
    }
}

/// Un tensor del GGUF de origen (`listar_tensores`).
#[derive(Debug, Clone, PartialEq)]
pub struct InfoTensor {
    pub nombre: String,
    /// Desplazamiento absoluto en el archivo (ya suma `inicio_datos`).
    pub offset: u64,
    pub bytes: u64,
}

/// Cabecera y tensores de un GGUF, en orden de archivo (T3.10).
#[derive(Debug, Clone, PartialEq)]
pub struct ListaTensores {
    /// `0..inicio_datos` es la cabecera completa (metadatos, info de tensores y relleno).
    pub inicio_datos: u64,
    pub tensores: Vec<InfoTensor>,
}

/// Todos los tensores de `origen` con su desplazamiento y tamano. Solo lee la cabecera.
pub fn listar_tensores(origen: &Path) -> Result<ListaTensores, ErrorGgml> {
    let liberar = abrir_gguf(origen)?;
    // SAFETY: `src` es valido hasta que `liberar` se destruya; cada nombre se copia enseguida.
    unsafe {
        let src = liberar.src;
        let inicio_datos = llama_cpp_sys_2::gguf_get_data_offset(src) as u64;
        let mut tensores: Vec<InfoTensor> = (0..llama_cpp_sys_2::gguf_get_n_tensors(src))
            .map(|i| InfoTensor {
                nombre: CStr::from_ptr(llama_cpp_sys_2::gguf_get_tensor_name(src, i))
                    .to_string_lossy()
                    .into_owned(),
                offset: inicio_datos + llama_cpp_sys_2::gguf_get_tensor_offset(src, i) as u64,
                bytes: llama_cpp_sys_2::gguf_get_tensor_size(src, i) as u64,
            })
            .collect();
        tensores.sort_by_key(|t| t.offset);
        Ok(ListaTensores {
            inicio_datos,
            tensores,
        })
    }
}

/// Numero de capa de un tensor `blk.N.resto`; None para embedding, salida y normas finales.
pub fn capa_del_tensor(nombre: &str) -> Option<u32> {
    capa_de_tensor(nombre).map(|(n, _)| n)
}

/// Bytes del GGUF de origen que hacen falta para cortar un bloque (`rangos_bloque`).
#[derive(Debug, Clone, PartialEq)]
pub struct RangosBloque {
    /// Donde empiezan los datos de tensores: `0..inicio_datos` es la cabecera completa.
    pub inicio_datos: u64,
    /// `(desplazamiento absoluto, bytes)` de cada tensor del bloque, en orden de archivo.
    pub rangos: Vec<(u64, u64)>,
}

/// Que bytes de `origen` usa `cortar_bloque(origen, desde, hasta, .., sin_cabeza)`. Sirve con un
/// archivo que solo tenga la cabecera real (el resto puede ser ceros o estar disperso).
pub fn rangos_bloque(
    origen: &Path,
    desde: u32,
    hasta: u32,
    sin_cabeza: bool,
) -> Result<RangosBloque, ErrorGgml> {
    let liberar = abrir_gguf(origen)?;
    // SAFETY: `src` y `ggml` son validos hasta que `liberar` se destruya.
    unsafe {
        let sel = seleccionar(liberar.src, liberar.ggml, (desde, hasta), sin_cabeza)?;
        let inicio_datos = llama_cpp_sys_2::gguf_get_data_offset(liberar.src) as u64;
        let mut rangos: Vec<(u64, u64)> = sel
            .tensores
            .iter()
            .map(|e| {
                let off = llama_cpp_sys_2::gguf_get_tensor_offset(liberar.src, e.indice) as u64;
                (inicio_datos + off, e.bytes)
            })
            .collect();
        rangos.sort_unstable();
        Ok(RangosBloque {
            inicio_datos,
            rangos,
        })
    }
}

/// # Safety
/// `liberar.src` y `liberar.ggml` tienen que ser los de un `gguf_init_from_file` con `no_alloc`.
unsafe fn cortar_interno(
    liberar: &mut Liberar,
    origen: &Path,
    (desde, hasta): (u32, u32),
    sin_cabeza: bool,
    c_salida: &CStr,
    salida: &Path,
) -> Result<InformeCorte, ErrorGgml> {
    use llama_cpp_sys_2 as sys;
    let (src, ctx) = (liberar.src, liberar.ggml);
    let corte = |m: String| ErrorGgml::Corte(m);
    let io = |e: std::io::Error| ErrorGgml::Corte(e.to_string());
    // SAFETY: (todo el bloque) `src` y `ctx` son validos por el contrato de la funcion; cada
    // cadena que devuelve gguf apunta a memoria del contexto y se copia enseguida.
    unsafe {
        let sel = seleccionar(src, ctx, (desde, hasta), sin_cabeza)?;
        let (arquitectura, capas) = (sel.arquitectura, sel.capas);
        let dst = sys::gguf_init_empty();
        liberar.dst = dst;
        sys::gguf_set_kv(dst, src);
        sys::gguf_set_val_u32(dst, sel.clave_bloques.as_ptr(), hasta - desde + 1);
        if sin_cabeza {
            recortar_vocabulario(src, dst)?;
        }

        // (offset en el origen, bytes) de cada tensor, en el orden en que entran a `dst`.
        let mut copias: Vec<(u64, u64)> = Vec::new();
        let mut agregados = 0u64;
        for e in &sel.tensores {
            let t = sys::ggml_get_tensor(ctx, cstring(&e.nombre)?.as_ptr());
            if t.is_null() {
                return Err(corte(format!(
                    "el tensor {} no esta en el contexto",
                    e.nombre
                )));
            }
            sys::ggml_set_name(t, cstring(&e.nuevo)?.as_ptr());
            if sin_cabeza && matches!(e.nombre.as_str(), "token_embd.weight" | "output.weight") {
                (*t).ne[1] = 1;
                (*t).nb[2] = (*t).nb[1];
                (*t).nb[3] = (*t).nb[1];
                // El cuantizado exige que el tensor ocupe lo que dice la forma.
                debug_assert_eq!(sys::ggml_nbytes(t) as u64, e.bytes);
            }
            if e.sobra {
                agregados += e.bytes;
            }
            sys::gguf_add_tensor(dst, t);
            copias.push((sys::gguf_get_tensor_offset(src, e.indice) as u64, e.bytes));
        }

        if !sys::gguf_write_to_file(dst, c_salida.as_ptr(), true) {
            return Err(corte(format!("no se pudo escribir {}", salida.display())));
        }
        let meta = sys::gguf_get_meta_size(dst) as u64;
        let alineacion = sys::gguf_get_alignment(dst) as u64;
        let inicio_datos = sys::gguf_get_data_offset(src) as u64;
        let mut entrada = File::open(origen).map_err(io)?;
        let mut sal = std::fs::OpenOptions::new()
            .append(true)
            .open(salida)
            .map_err(io)?;
        let largo = sal.metadata().map_err(io)?.len();
        if largo != meta {
            return Err(corte(format!(
                "la cabecera escrita pesa {largo} bytes y se esperaban {meta}"
            )));
        }
        let mut escritos = meta;
        for (idx, (offset_src, bytes)) in copias.iter().enumerate() {
            let destino = meta + sys::gguf_get_tensor_offset(dst, idx as i64) as u64;
            relleno(&mut sal, destino - escritos)?;
            entrada
                .seek(SeekFrom::Start(inicio_datos + offset_src))
                .map_err(io)?;
            let copiados = std::io::copy(&mut (&mut entrada).take(*bytes), &mut sal).map_err(io)?;
            if copiados != *bytes {
                return Err(corte(format!(
                    "el origen termino antes: {copiados} de {bytes}"
                )));
            }
            escritos = destino + bytes;
        }
        relleno(&mut sal, escritos.next_multiple_of(alineacion) - escritos)?;
        sal.flush().map_err(io)?;
        Ok(InformeCorte {
            arquitectura,
            capas_originales: capas,
            tensores: copias.len(),
            bytes_archivo: sal.metadata().map_err(io)?.len(),
            bytes_agregados: agregados,
        })
    }
}

/// Crea (o reabre) `ruta` con `tamano` bytes y sin ocupar disco hasta que se escriba: en Windows
/// hay que marcar el archivo como disperso (`FSCTL_SET_SPARSE`) antes de estirarlo; en Linux
/// `set_len` ya deja huecos. Si el archivo ya existe con ese tamano no se toca su contenido.
pub fn archivo_disperso(ruta: &Path, tamano: u64) -> std::io::Result<File> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(ruta)?;
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;
        let mut devuelto = 0u32;
        // SAFETY: el handle es valido mientras `f` vive; FSCTL_SET_SPARSE sin buffer de entrada
        // marca el archivo entero y `devuelto` es un puntero de salida valido.
        let ok = unsafe {
            DeviceIoControl(
                f.as_raw_handle().cast(),
                FSCTL_SET_SPARSE,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &raw mut devuelto,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    if f.metadata()?.len() != tamano {
        f.set_len(tamano)?;
    }
    Ok(f)
}

fn relleno(sal: &mut File, n: u64) -> Result<(), ErrorGgml> {
    let ceros = [0u8; 4096];
    let mut falta = n;
    while falta > 0 {
        let tanda = usize::try_from(falta.min(ceros.len() as u64)).unwrap_or(ceros.len());
        sal.write_all(&ceros[..tanda])
            .map_err(|e| ErrorGgml::Corte(e.to_string()))?;
        falta -= tanda as u64;
    }
    Ok(())
}

/// Captura de la salida de la ultima capa del bloque (`l_out-(n-1)`), todas las filas.
struct Captura {
    /// `l_out-(n-1)`; None en el bloque final (que solo registra ruteo).
    objetivo: Option<Vec<u8>>,
    /// T1.32: si esta, el callback anota ahi los expertos de cada `ffn_moe_topk-N`.
    registro: Option<Arc<expertos::RegistroRuteo>>,
    /// E3c: si esta, pide la lectura de los expertos elegidos apenas se conoce el top-k.
    lote: Option<Arc<lote::Lote>>,
    n_embd: usize,
    panico: AtomicBool,
    datos: Mutex<DatosCaptura>,
}

#[derive(Default)]
struct DatosCaptura {
    /// Momento en que termino de calcularse `l_out-(n-1)` (separa las capas de la cabeza).
    instante: Option<Instant>,
    filas: usize,
    oculto: Vec<f32>,
    error: Option<String>,
}

impl Captura {
    /// Anota los expertos de cada token de `ffn_moe_topk-capa` (I32, `[k, n]`). Best effort: si la
    /// forma no es la esperada se cuenta como descartado y el calculo sigue igual. Siempre
    /// devuelve true: en !ask, false abortaria el grafo.
    fn registrar(reg: &expertos::RegistroRuteo, capa: usize, t: &ggml_tensor, ask: bool) -> bool {
        if ask {
            return true;
        }
        let (k, n) = (dim(t, 0), dim(t, 1));
        if t.type_ != llama_cpp_sys_2::GGML_TYPE_I32 || t.data.is_null() || k == 0 || n == 0 {
            reg.descartados.fetch_add(1, Ordering::Relaxed);
            return true;
        }
        let mut ids = Vec::with_capacity(k);
        for i in 0..n {
            ids.clear();
            for j in 0..k {
                // SAFETY: tensor ya calculado (fase !ask), memoria de CPU valida para `ne` con
                // los pasos `nb` (puede ser una vista no contigua); lectura de 4 bytes sin
                // suponer alineacion.
                let id = unsafe {
                    t.data
                        .cast::<u8>()
                        .add(j * t.nb[0] + i * t.nb[1])
                        .cast::<i32>()
                        .read_unaligned()
                };
                match u32::try_from(id) {
                    Ok(v) => ids.push(v),
                    Err(_) => {
                        reg.descartados.fetch_add(1, Ordering::Relaxed);
                        return true;
                    }
                }
            }
            reg.anotar(capa, &ids);
        }
        true
    }

    /// Un `MUL_MAT_ID` trae como `src[0]` el tensor de expertos: de ahi sale la base del mapeo.
    fn aprender_base(lote: &lote::Lote, t: &ggml_tensor) {
        // SAFETY: `src[0]` de un MUL_MAT_ID es un tensor valido mientras dura el callback; su
        // nombre termina en NUL (ggml_set_name).
        let Some(w) = (unsafe { t.src[0].as_ref() }) else {
            return;
        };
        if w.data.is_null() {
            return;
        }
        // SAFETY: igual que arriba.
        let nombre = unsafe { CStr::from_ptr(w.name.as_ptr()) }.to_string_lossy();
        lote.aprender(&nombre, w.data as usize);
    }

    /// Lee los ids del token unico (decode) y pide los expertos al sistema. Con varios tokens
    /// (prompt) no hace nada: casi todos los expertos se usan y el disco ya lee en secuencia.
    fn pedir_lote(lote: &lote::Lote, capa: usize, t: &ggml_tensor) {
        let (k, n) = (dim(t, 0), dim(t, 1));
        if n != 1
            || k == 0
            || k > 64
            || t.type_ != llama_cpp_sys_2::GGML_TYPE_I32
            || t.data.is_null()
        {
            return;
        }
        let ids: Vec<u32> = (0..k)
            .filter_map(|j| {
                // SAFETY: tensor ya calculado (fase !ask), memoria de CPU valida para `ne` con
                // los pasos `nb`; lectura de 4 bytes sin suponer alineacion.
                let id = unsafe {
                    t.data
                        .cast::<u8>()
                        .add(j * t.nb[0])
                        .cast::<i32>()
                        .read_unaligned()
                };
                u32::try_from(id).ok()
            })
            .collect();
        lote.pedir(capa, &ids);
    }

    fn procesar(&self, t: &ggml_tensor, ask: bool) -> bool {
        // SAFETY: `name` es un arreglo de 64 bytes que ggml_set_name termina siempre en NUL.
        let nombre = unsafe { CStr::from_ptr(t.name.as_ptr()) }.to_bytes();
        if let Some(lote) = &self.lote {
            if ask && t.op == llama_cpp_sys_2::GGML_OP_MUL_MAT_ID {
                Self::aprender_base(lote, t);
            }
            if let Some(Evento::Topk(capa)) = clasificar(nombre) {
                if ask {
                    return true;
                }
                Self::pedir_lote(lote, capa, t);
                if self.registro.is_none() {
                    return true;
                }
            }
        }
        if let (Some(reg), Some(Evento::Topk(capa))) = (&self.registro, clasificar(nombre)) {
            return Self::registrar(reg, capa, t, ask);
        }
        if self.objetivo.as_deref() != Some(nombre) {
            return false;
        }
        if ask {
            return true;
        }
        let mut d = self.datos.lock().unwrap_or_else(PoisonError::into_inner);
        if d.error.is_some() {
            return false;
        }
        let (n_embd, filas) = (self.n_embd, d.filas);
        if t.type_ != llama_cpp_sys_2::GGML_TYPE_F32
            || dim(t, 0) != n_embd
            || dim(t, 1) != filas
            || t.data.is_null()
        {
            d.error = Some(format!(
                "{} tiene tipo {} y forma {:?}; se esperaba F32 [{n_embd}, {filas}]",
                String::from_utf8_lossy(nombre),
                t.type_,
                t.ne
            ));
            return false;
        }
        d.oculto.clear();
        for i in 0..filas {
            for j in 0..n_embd {
                // SAFETY: tensor ya calculado (fase !ask), memoria de CPU valida para `ne` con
                // los pasos `nb`; lectura de 4 bytes sin suponer alineacion.
                let v = unsafe {
                    t.data
                        .cast::<u8>()
                        .add(j * t.nb[0] + i * t.nb[1])
                        .cast::<f32>()
                        .read_unaligned()
                };
                d.oculto.push(v);
            }
        }
        d.instante = Some(Instant::now());
        true
    }
}

/// Callback `cb_eval` de la captura; atrapa panicos (no pueden cruzar FFI).
unsafe extern "C" fn callback_captura(
    t: *mut ggml_tensor,
    ask: bool,
    user_data: *mut c_void,
) -> bool {
    if t.is_null() || user_data.is_null() {
        return false;
    }
    // SAFETY: `user_data` es el `*const Captura` que puso `abrir_bloque`; vive mas que el
    // contexto (campo posterior en `SesionBloque`) y aca solo se usa como `&`.
    let captura = unsafe { &*user_data.cast::<Captura>() };
    // SAFETY: ggml pasa un tensor valido durante toda la llamada.
    let tensor = unsafe { &*t };
    match catch_unwind(AssertUnwindSafe(|| captura.procesar(tensor, ask))) {
        Ok(seguir) => seguir,
        Err(_) => {
            captura.panico.store(true, Ordering::Relaxed);
            false
        }
    }
}

/// Entrada de un bloque: tokens (el primero) o el estado oculto que salio del bloque anterior
/// (`n_tokens * n_embd` floats, fila por token).
#[derive(Debug, Clone, Copy)]
pub enum EntradaBloque<'a> {
    Tokens(&'a [i32]),
    Oculto(&'a [f32]),
}

/// Salida de un bloque. Un bloque no final entrega `oculto` (todas las filas) y `logits` vacio;
/// el final entrega los logits del ultimo token y `oculto` vacio.
#[derive(Debug, Clone, Default)]
pub struct SalidaBloque {
    pub oculto: Vec<f32>,
    pub logits: Vec<f32>,
    /// Solo bloques no finales: ms hasta que `l_out-(n-1)` esta calculado (las capas).
    pub ms_capas: f64,
    /// Solo bloques no finales: ms desde ahi hasta el fin del decode (norma + cabeza de salida).
    pub ms_cabeza: f64,
}

/// Contexto de llama.cpp (con su cache KV) para correr un bloque de capas.
pub struct SesionBloque<'m> {
    // El orden importa: el contexto se destruye antes que la captura que usa su callback.
    ctx: LlamaContext<'m>,
    captura: Option<Box<Captura>>,
    n_embd: usize,
    es_ultimo: bool,
}

type FnCallback = unsafe extern "C" fn(*mut ggml_tensor, bool, *mut c_void) -> bool;

impl Modelo {
    /// Arma el prompt con la plantilla de chat del propio GGUF (`tokenizer.chat_template`),
    /// dejando abierto el turno del asistente. `mensajes`: pares (rol, contenido).
    pub fn plantilla_chat(&self, mensajes: &[(String, String)]) -> Result<String, ErrorGgml> {
        let plantilla = self
            .modelo
            .chat_template(None)
            .map_err(|_| ErrorGgml::SinPlantilla)?;
        let mensajes = mensajes
            .iter()
            .map(|(r, c)| LlamaChatMessage::new(r.clone(), c.clone()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| ErrorGgml::Plantilla(e.to_string()))?;
        self.modelo
            .apply_chat_template(&plantilla, &mensajes, true)
            .map_err(|e| ErrorGgml::Plantilla(e.to_string()))
    }

    /// Como `plantilla_chat`, pero respeta `enable_thinking` en las plantillas con bloque
    /// `<think>` (Qwen3, Qwen3.6): con `pensar = false` agrega el bloque de pensamiento vacio
    /// despues del marcador del asistente, igual que la plantilla Jinja con `enable_thinking=false`.
    /// En plantillas sin `<think>` no cambia nada.
    pub fn plantilla_chat_pensando(
        &self,
        mensajes: &[(String, String)],
        pensar: bool,
    ) -> Result<String, ErrorGgml> {
        let mut texto = self.plantilla_chat(mensajes)?;
        if !pensar && self.plantilla_tiene_pensamiento() {
            texto.push_str(
                "<think>

</think>

",
            );
        }
        Ok(texto)
    }

    /// La plantilla de chat del GGUF menciona un bloque `<think>`.
    pub fn plantilla_tiene_pensamiento(&self) -> bool {
        self.modelo
            .chat_template(None)
            .ok()
            .and_then(|p| p.to_str().ok().map(|t| t.contains("<think>")))
            .unwrap_or(false)
    }

    /// Tokeniza un prompt ya armado con la plantilla: los marcadores del chat (`<|user|>`)
    /// se leen como tokens especiales y no se agrega un BOS si el texto ya empieza con el.
    pub fn tokenizar_chat(&self, texto: &str) -> Vec<i32> {
        let vocab = self.modelo.vocab();
        // Solo se consulta el texto del BOS si el modelo agrega uno (si no, el id puede ser -1).
        let agregar_bos = vocab.should_add_bos() && {
            let bos = vocab.detokenize(&[vocab.bos()], false, true);
            bos.is_empty() || !texto.as_bytes().starts_with(&bos)
        };
        vocab
            .tokenize(texto.as_bytes(), agregar_bos, true)
            .iter()
            .map(|t| t.0)
            .collect()
    }

    /// El token termina la generacion (EOS, EOT, etc.).
    pub fn es_fin_de_generacion(&self, token: i32) -> bool {
        self.modelo.vocab().is_eog(LlamaToken(token))
    }

    /// Bytes de un token (pueden ser medio caracter UTF-8).
    pub fn bytes_de_token(&self, token: i32) -> Vec<u8> {
        self.modelo
            .vocab()
            .detokenize(&[LlamaToken(token)], false, false)
    }

    /// Tokeniza con BOS si el modelo lo pide (igual que `generar`).
    pub fn tokenizar(&self, texto: &str) -> Vec<i32> {
        let vocab = self.modelo.vocab();
        vocab
            .tokenize(texto.as_bytes(), vocab.should_add_bos(), false)
            .iter()
            .map(|t| t.0)
            .collect()
    }

    /// Abre una sesion para correr este modelo (entero o un bloque de `cortar_bloque`).
    /// `es_ultimo`: el bloque produce logits; si no, entrega el estado oculto de su ultima capa.
    pub fn abrir_bloque(
        &self,
        motor: &Motor,
        contexto: u32,
        hilos: u32,
        es_ultimo: bool,
    ) -> Result<SesionBloque<'_>, ErrorGgml> {
        self.abrir_bloque_con(motor, contexto, hilos, es_ultimo, None, None)
    }

    /// Como `abrir_bloque`, y con `registro` el callback anota el ruteo de cada token (T1.32).
    pub fn abrir_bloque_con(
        &self,
        motor: &Motor,
        contexto: u32,
        hilos: u32,
        es_ultimo: bool,
        registro: Option<Arc<expertos::RegistroRuteo>>,
        lote: Option<Arc<lote::Lote>>,
    ) -> Result<SesionBloque<'_>, ErrorGgml> {
        let info = self.info();
        let n_embd = info.n_embd as usize;
        if n_embd == 0 || info.capas == 0 {
            return Err(ErrorGgml::Bloque(
                "el modelo no informa capas ni n_embd".into(),
            ));
        }
        let captura = (!es_ultimo || registro.is_some() || lote.is_some()).then(|| {
            Box::new(Captura {
                objetivo: (!es_ultimo).then(|| format!("l_out-{}", info.capas - 1).into_bytes()),
                registro,
                lote,
                n_embd,
                panico: AtomicBool::new(false),
                datos: Mutex::new(DatosCaptura::default()),
            })
        });
        let callback = captura.as_deref().map(|c| {
            (
                callback_captura as FnCallback,
                std::ptr::from_ref(c).cast_mut().cast::<c_void>(),
            )
        });
        // SAFETY: el `Box<Captura>` queda en `SesionBloque` despues del contexto, asi que vive
        // mas que el; `callback_captura` solo lo usa como `&` y atrapa panicos.
        let ctx =
            unsafe { self.contexto_con_callback(motor, contexto, contexto, hilos, callback)? };
        Ok(SesionBloque {
            ctx,
            captura,
            n_embd,
            es_ultimo,
        })
    }
}

impl SesionBloque<'_> {
    /// Procesa un lote de tokens/filas consecutivas desde la posicion `pos0` (la cache KV del
    /// bloque avanza sola).
    pub fn avanzar(
        &mut self,
        entrada: EntradaBloque<'_>,
        pos0: u32,
    ) -> Result<SalidaBloque, ErrorGgml> {
        let err = |m: String| ErrorGgml::Bloque(m);
        let n = match entrada {
            EntradaBloque::Tokens(t) => t.len(),
            EntradaBloque::Oculto(h) => {
                if h.len() % self.n_embd != 0 {
                    return Err(err(format!(
                        "el estado oculto tiene {} floats y n_embd es {}",
                        h.len(),
                        self.n_embd
                    )));
                }
                h.len() / self.n_embd
            }
        };
        if n == 0 {
            return Err(err("lote vacio".into()));
        }
        let pos = |i: usize| {
            i32::try_from(pos0 as usize + i).map_err(|e| ErrorGgml::Bloque(e.to_string()))
        };
        // Un bloque no final necesita las filas de todos los tokens: con logits solo del ultimo,
        // llama.cpp descarta las demas antes del FFN de la ultima capa. El final, solo el ultimo.
        let pide = |i: usize| !self.es_ultimo || i + 1 == n;
        let mut lote = match entrada {
            EntradaBloque::Tokens(tokens) => {
                let mut l = LlamaBatch::new(n, 1);
                for (i, t) in tokens.iter().enumerate() {
                    l.add(LlamaToken(*t), pos(i)?, &[0], pide(i))
                        .map_err(|e| err(e.to_string()))?;
                }
                l
            }
            EntradaBloque::Oculto(h) => {
                let mut l = LlamaBatch::new_embd(n, self.n_embd, 1);
                for (i, fila) in h.chunks_exact(self.n_embd).enumerate() {
                    l.add_embd(fila, pos(i)?, &[0], pide(i))
                        .map_err(|e| err(e.to_string()))?;
                }
                l
            }
        };
        if let Some(c) = &self.captura {
            let mut d = c.datos.lock().unwrap_or_else(PoisonError::into_inner);
            d.filas = n;
            d.oculto.clear();
            d.error = None;
            d.instante = None;
        }
        let t0 = Instant::now();
        let resultado = self.ctx.decode(&mut lote);
        let t1 = Instant::now();
        let mut salida = SalidaBloque::default();
        if let Some(c) = &self.captura {
            if c.panico.load(Ordering::Relaxed) {
                return Err(err("panico dentro del callback de captura".into()));
            }
            let mut d = c.datos.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(m) = d.error.take() {
                return Err(err(m));
            }
            salida.oculto = std::mem::take(&mut d.oculto);
            if let Some(t) = d.instante {
                salida.ms_capas = (t - t0).as_secs_f64() * 1000.0;
                salida.ms_cabeza = (t1 - t).as_secs_f64() * 1000.0;
            }
        }
        resultado.map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
        if self.es_ultimo {
            let indice = i32::try_from(n - 1).map_err(|e| err(e.to_string()))?;
            salida.logits = self.ctx.get_logits_ith(indice).to_vec();
        } else if salida.oculto.len() != n * self.n_embd {
            return Err(err(format!(
                "no se capturo el estado oculto: {} floats para {n} tokens",
                salida.oculto.len()
            )));
        }
        Ok(salida)
    }
}

/// Filas de `token_embd` leidas del GGUF original y pasadas a f32: el embedding que un bloque sin
/// cabeza (vocabulario de 1 token) no puede hacer solo. Lee de a una fila por token, sin cargar la
/// tabla entera.
pub struct TablaEmbedding {
    archivo: File,
    inicio: u64,
    n_embd: usize,
    n_vocab: usize,
    bytes_fila: usize,
    a_f32: llama_cpp_sys_2::ggml_to_float_t,
}

impl TablaEmbedding {
    /// Abre `token_embd.weight` del GGUF `origen` (el modelo entero).
    pub fn abrir(origen: &Path) -> Result<TablaEmbedding, ErrorGgml> {
        use llama_cpp_sys_2 as sys;
        let err = |m: String| ErrorGgml::Bloque(m);
        let ruta = cstring(
            origen
                .to_str()
                .ok_or_else(|| err(format!("{} no es UTF-8", origen.display())))?,
        )?;
        let mut ctx: *mut sys::ggml_context = std::ptr::null_mut();
        // SAFETY: `ctx` es un puntero de salida valido y `ruta` termina en NUL.
        let gguf = unsafe {
            sys::gguf_init_from_file(
                ruta.as_ptr(),
                sys::gguf_init_params {
                    no_alloc: true,
                    ctx: &raw mut ctx,
                },
            )
        };
        // `Liberar` suelta los dos contextos al salir, tambien si algo falla.
        let _liberar = Liberar {
            src: gguf,
            dst: std::ptr::null_mut(),
            ggml: ctx,
        };
        if gguf.is_null() {
            return Err(err(format!("{} no es un GGUF valido", origen.display())));
        }
        let nombre = cstring("token_embd.weight")?;
        // SAFETY: `gguf` y `ctx` son validos hasta que `_liberar` se destruya; el tensor, si
        // existe, es del contexto y solo se leen sus campos.
        let (tipo, desplazamiento, ne, bytes_fila, a_f32) = unsafe {
            let id = sys::gguf_find_tensor(gguf, nombre.as_ptr());
            let t = sys::ggml_get_tensor(ctx, nombre.as_ptr());
            if id < 0 || t.is_null() {
                return Err(err("el GGUF no tiene token_embd.weight".into()));
            }
            let tipo = sys::gguf_get_tensor_type(gguf, id);
            let desplazamiento = sys::gguf_get_data_offset(gguf) as u64
                + sys::gguf_get_tensor_offset(gguf, id) as u64;
            let ne = ((*t).ne[0], (*t).ne[1]);
            let bytes_fila = sys::ggml_row_size(tipo, ne.0);
            let traits = sys::ggml_get_type_traits(tipo);
            let a_f32 = if traits.is_null() {
                None
            } else {
                (*traits).to_float
            };
            (tipo, desplazamiento, ne, bytes_fila, a_f32)
        };
        // F32 no trae `to_float` en ggml: se copia tal cual.
        if a_f32.is_none() && tipo != sys::GGML_TYPE_F32 {
            return Err(err(format!("ggml no des-cuantiza el tipo {tipo}")));
        }
        Ok(TablaEmbedding {
            archivo: File::open(origen).map_err(|e| err(e.to_string()))?,
            inicio: desplazamiento,
            n_embd: usize::try_from(ne.0).map_err(|e| err(e.to_string()))?,
            n_vocab: usize::try_from(ne.1).map_err(|e| err(e.to_string()))?,
            bytes_fila,
            a_f32,
        })
    }

    /// `ids.len() * n_embd` floats, una fila por token, como espera `EntradaBloque::Oculto`.
    pub fn filas(&mut self, ids: &[i32]) -> Result<Vec<f32>, ErrorGgml> {
        let err = |m: String| ErrorGgml::Bloque(m);
        let mut salida = vec![0f32; ids.len() * self.n_embd];
        let mut crudo = vec![0u8; self.bytes_fila];
        for (fila, &id) in salida.chunks_exact_mut(self.n_embd).zip(ids) {
            let fila_id = usize::try_from(id)
                .ok()
                .filter(|&i| i < self.n_vocab)
                .ok_or_else(|| {
                    err(format!(
                        "token {id} fuera del vocabulario ({})",
                        self.n_vocab
                    ))
                })?;
            self.archivo
                .seek(SeekFrom::Start(
                    self.inicio + (fila_id * self.bytes_fila) as u64,
                ))
                .map_err(|e| err(e.to_string()))?;
            self.archivo
                .read_exact(&mut crudo)
                .map_err(|e| err(e.to_string()))?;
            match self.a_f32 {
                // SAFETY: `crudo` tiene `bytes_fila` = `ggml_row_size(tipo, n_embd)` bytes, justo
                // lo que `to_float` lee para `n_embd` elementos, y `fila` tiene `n_embd` floats.
                Some(a_f32) => unsafe {
                    a_f32(crudo.as_ptr().cast(), fila.as_mut_ptr(), self.n_embd as i64);
                },
                None => {
                    let (bloques, _) = crudo.as_chunks::<4>();
                    for (x, b) in fila.iter_mut().zip(bloques) {
                        *x = f32::from_le_bytes(*b);
                    }
                }
            }
        }
        Ok(salida)
    }
}

/// Resultado de `correr_bloques`.
#[derive(Debug, Clone)]
pub struct CorridaBloques {
    /// Logits del ultimo token del prompt.
    pub logits_prompt: Vec<f32>,
    /// Tokens generados (greedy, sin cortar en fin de secuencia).
    pub tokens: Vec<i32>,
    /// Tiempo de la generacion (despues del prompt), con `tokens.len() - 1` decodes.
    pub ms_generacion: f64,
    /// Por bloque, en la generacion: suma de `(ms_capas, ms_cabeza)` de `SalidaBloque`
    /// (el ultimo bloque queda en 0).
    pub ms_partes: Vec<(f64, f64)>,
}

fn argmax(v: &[f32]) -> i32 {
    let mut mejor = 0;
    for (i, x) in v.iter().enumerate() {
        if *x > v[mejor] {
            mejor = i;
        }
    }
    i32::try_from(mejor).unwrap_or(i32::MAX)
}

/// Pasa el prompt y genera `n_gen` tokens greedy encadenando `bloques` en serie en este
/// proceso: el primero recibe tokens, cada uno entrega su estado oculto al siguiente y el
/// ultimo da los logits. Con un solo modelo entero es la linea de base. Con `tabla`, el primer
/// bloque (sin cabeza, no tokeniza) recibe el embedding hecho aca en vez de los tokens.
pub fn correr_bloques(
    motor: &Motor,
    bloques: &[&Modelo],
    mut tabla: Option<&mut TablaEmbedding>,
    prompt: &[i32],
    n_gen: u32,
    hilos: u32,
) -> Result<CorridaBloques, ErrorGgml> {
    if bloques.is_empty() || prompt.is_empty() || n_gen == 0 {
        return Err(ErrorGgml::Bloque(
            "faltan bloques, prompt o tokens a generar".into(),
        ));
    }
    let n_prompt = u32::try_from(prompt.len()).map_err(|e| ErrorGgml::Bloque(e.to_string()))?;
    let contexto = n_prompt + n_gen + 8;
    let mut sesiones = bloques
        .iter()
        .enumerate()
        .map(|(i, b)| b.abrir_bloque(motor, contexto, hilos, i + 1 == bloques.len()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut ms_partes = vec![(0.0, 0.0); sesiones.len()];
    let mut paso =
        |tokens: &[i32], pos0: u32, partes: &mut [(f64, f64)]| -> Result<Vec<f32>, ErrorGgml> {
            let mut oculto: Vec<f32> = match tabla.as_deref_mut() {
                Some(t) => t.filas(tokens)?,
                None => Vec::new(),
            };
            let ultimo = sesiones.len() - 1;
            for (i, s) in sesiones.iter_mut().enumerate() {
                let entrada = if i == 0 && tabla.is_none() {
                    EntradaBloque::Tokens(tokens)
                } else {
                    EntradaBloque::Oculto(&oculto)
                };
                let salida = s.avanzar(entrada, pos0)?;
                partes[i].0 += salida.ms_capas;
                partes[i].1 += salida.ms_cabeza;
                if i == ultimo {
                    return Ok(salida.logits);
                }
                oculto = salida.oculto;
            }
            Err(ErrorGgml::Bloque("sin bloques".into()))
        };
    let logits_prompt = paso(prompt, 0, &mut ms_partes)?;
    ms_partes.fill((0.0, 0.0));
    let mut logits = logits_prompt.clone();
    let mut tokens = Vec::new();
    let mut pos = n_prompt;
    let inicio = Instant::now();
    for i in 0..n_gen {
        let token = argmax(&logits);
        tokens.push(token);
        if i + 1 < n_gen {
            logits = paso(&[token], pos, &mut ms_partes)?;
            pos += 1;
        }
    }
    Ok(CorridaBloques {
        logits_prompt,
        tokens,
        ms_generacion: inicio.elapsed().as_secs_f64() * 1000.0,
        ms_partes,
    })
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

    #[test]
    #[ignore = "necesita DEI_MODELO_PRUEBA (OLMoE base, sin plantilla) y DEI_MODELO_PLANTILLA (un GGUF con plantilla)"]
    fn plantilla_de_chat_del_gguf() {
        let sin = motor()
            .cargar_vocabulario(Path::new(
                &std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA"),
            ))
            .unwrap();
        let m = [("user".to_string(), "hola".to_string())];
        assert!(matches!(
            sin.plantilla_chat(&m),
            Err(ErrorGgml::SinPlantilla)
        ));
        let con = motor()
            .cargar_vocabulario(Path::new(
                &std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"),
            ))
            .unwrap();
        let texto = con.plantilla_chat(&m).unwrap();
        assert!(texto.contains("hola"), "{texto}");
        assert!(texto.contains("assistant"), "{texto}");
        // Los marcadores del chat se leen como un solo token especial, no como texto suelto.
        assert!(con.tokenizar_chat(&texto).len() < con.tokenizar(&texto).len());
        eprintln!("{texto:?}");
        // T1.14: sin pensar, el prompt de Qwen3 termina con el bloque de pensamiento vacio.
        assert!(
            con.plantilla_tiene_pensamiento(),
            "la plantilla de prueba debe ser Qwen3"
        );
        let apagado = con.plantilla_chat_pensando(&m, false).unwrap();
        assert!(
            apagado.ends_with(
                "<think>

</think>

"
            ),
            "{apagado:?}"
        );
        assert!(apagado.starts_with(&texto), "{apagado:?}");
        assert_eq!(con.plantilla_chat_pensando(&m, true).unwrap(), texto);
        assert!(!sin.plantilla_tiene_pensamiento());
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

    /// T1.31: el repack solo cambia la disposicion de los pesos en memoria, no los tokens.
    /// Se comparan dos cargas en el mismo proceso (el backend no admite iniciarse dos veces).
    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn golden_igual_con_y_sin_repack() {
        let opciones = OpcionesGeneracion {
            max_tokens: 32,
            ..OpcionesGeneracion::default()
        };
        let con = cargar_de_entorno()
            .generar(motor(), PROMPT, &opciones)
            .unwrap();
        motor().sin_repack(true);
        let sin = cargar_de_entorno()
            .generar(motor(), PROMPT, &opciones)
            .unwrap();
        motor().sin_repack(false);
        assert_eq!(con.tokens, sin.tokens);
    }

    /// T1.38b: la politica llega a los params del contexto de llama.cpp.
    #[test]
    fn politica_flash_llega_a_los_params() {
        for (txt, esperado) in [
            ("auto", llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_AUTO),
            ("on", llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_ENABLED),
            ("off", llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_DISABLED),
        ] {
            let p: PoliticaFlash = txt.parse().unwrap();
            let params = LlamaContextParams::default().with_flash_attention_policy(p.como_llama());
            assert_eq!(params.flash_attention_policy(), esperado);
            motor().flash_attn(p);
            assert_eq!(motor().politica_flash(), p);
        }
        motor().flash_attn(PoliticaFlash::Auto);
        assert!("x".parse::<PoliticaFlash>().is_err());
    }

    /// T1.38b: compara los tokens con flash on y off; si difieren, reporta cuantos coinciden.
    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn golden_flash_on_contra_off() {
        let opciones = OpcionesGeneracion {
            max_tokens: 32,
            ..OpcionesGeneracion::default()
        };
        motor().flash_attn(PoliticaFlash::On);
        let on = cargar_de_entorno()
            .generar(motor(), PROMPT, &opciones)
            .unwrap();
        motor().flash_attn(PoliticaFlash::Off);
        let off = cargar_de_entorno()
            .generar(motor(), PROMPT, &opciones)
            .unwrap();
        motor().flash_attn(PoliticaFlash::Auto);
        let iguales = on
            .tokens
            .iter()
            .zip(&off.tokens)
            .take_while(|(a, b)| a == b)
            .count();
        eprintln!(
            "flash on/off: {iguales} tokens coinciden antes de la primera diferencia (on={}, off={}); identicos={}",
            on.tokens.len(),
            off.tokens.len(),
            on.tokens == off.tokens
        );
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

    /// Corta `ruta` en dos bloques (`corte` es la primera capa del segundo), corre prompt de 32
    /// tokens + 32 generados en serie y lo compara con el modelo entero. Con `sin_cabeza` el
    /// primer bloque sale sin cabeza ni vocabulario y el embedding se hace con `TablaEmbedding`.
    fn comparar_bloques(ruta: &Path, corte: u32, sin_cabeza: bool) {
        let entero = motor().cargar_modelo(ruta).expect("el modelo debe cargar");
        let capas = entero.info().capas;
        let carpeta = std::env::temp_dir().join(format!("dei-t11-{}", std::process::id()));
        std::fs::create_dir_all(&carpeta).unwrap();
        let (a, b) = (carpeta.join("a.gguf"), carpeta.join("b.gguf"));
        cortar_bloque(ruta, 0, corte - 1, &a, sin_cabeza).unwrap();
        cortar_bloque(ruta, corte, capas - 1, &b, false).unwrap();
        let (ba, bb) = (
            motor().cargar_modelo(&a).unwrap(),
            motor().cargar_modelo(&b).unwrap(),
        );
        let mut prompt = entero.tokenizar(&TEXTO_BENCH.repeat(8));
        prompt.truncate(32);
        assert_eq!(prompt.len(), 32);
        let hilos = 8;
        let ref_ = correr_bloques(motor(), &[&entero], None, &prompt, 32, hilos).unwrap();
        let mut tabla = sin_cabeza.then(|| TablaEmbedding::abrir(ruta).unwrap());
        let por_bloques =
            correr_bloques(motor(), &[&ba, &bb], tabla.as_mut(), &prompt, 32, hilos).unwrap();
        let maximo = ref_.logits_prompt.iter().fold(0f32, |m, x| m.max(x.abs()));
        let diff = ref_
            .logits_prompt
            .iter()
            .zip(&por_bloques.logits_prompt)
            .fold(0f32, |m, (x, y)| m.max((x - y).abs()));
        eprintln!(
            "logits: dif maxima {diff:e}, maximo {maximo}, relativa {:e}",
            diff / maximo
        );
        assert!(diff / maximo <= 1e-3, "logits distintos: {}", diff / maximo);
        assert_eq!(ref_.tokens, por_bloques.tokens);
        let _ = std::fs::remove_dir_all(&carpeta);
    }

    /// Los 32 tokens greedy del modelo entero (OLMoE) para un prompt fijo: la referencia de los
    /// tests que reparten el modelo (T1.3 en adelante). Con `DEI_ACTUALIZAR_GOLDEN=1` la reescribe.
    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn olmoe_entero_da_los_tokens_del_golden() {
        let modelo = cargar_de_entorno();
        let prompt = TEXTO_BENCH.repeat(2).trim_end().to_string();
        let ids: Vec<i32> = modelo.tokenizar(&prompt);
        let r = correr_bloques(motor(), &[&modelo], None, &ids, 32, 4).unwrap();
        let ruta = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/olmoe.json");
        let actual = serde_json::json!({
            "modelo": "OLMoE-1B-7B-0924-Q4_K_M",
            "prompt": prompt,
            "prompt_tokens": ids,
            "tokens": r.tokens,
        });
        if std::env::var("DEI_ACTUALIZAR_GOLDEN").is_ok() {
            std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            std::fs::write(
                &ruta,
                serde_json::to_string_pretty(&actual).unwrap()
                    + "
",
            )
            .unwrap();
        }
        let guardado: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&ruta).unwrap()).unwrap();
        assert_eq!(guardado, actual);
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn olmoe_en_dos_bloques_da_lo_mismo_que_entero() {
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA");
        comparar_bloques(Path::new(&ruta), 8, false);
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn olmoe_sin_cabeza_da_lo_mismo_que_entero() {
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA");
        comparar_bloques(Path::new(&ruta), 8, true);
    }

    #[test]
    #[ignore = "necesita Qwen3-30B-A3B en DEI_MODELO_PRUEBA_QWEN"]
    fn qwen_en_dos_bloques_da_lo_mismo_que_entero() {
        let ruta = std::env::var("DEI_MODELO_PRUEBA_QWEN").expect("falta DEI_MODELO_PRUEBA_QWEN");
        comparar_bloques(Path::new(&ruta), 24, false);
    }

    /// Genera `n_gen` tokens greedy con un solo bloque entero; con `m` > 0 registra el ruteo y
    /// dispara el prefetch tras cada paso (como el nodo). Devuelve tokens y ms de generacion.
    fn generar_con_prefetch(ruta: &Path, m: usize, n_gen: u32) -> (Vec<i32>, f64) {
        use crate::expertos::Prefetch;
        let modelo = motor().cargar_modelo(ruta).unwrap();
        let prompt = modelo.tokenizar(TEXTO_BENCH.repeat(2).trim_end());
        let pf = (m > 0).then(|| Prefetch::nuevo(ruta, m).unwrap());
        let mut s = modelo
            .abrir_bloque_con(
                motor(),
                prompt.len() as u32 + n_gen + 8,
                4,
                true,
                pf.as_ref().map(Prefetch::registro),
                None,
            )
            .unwrap();
        let mut paso = |entrada: &[i32], pos: u32| {
            if let Some(p) = &pf {
                p.detener();
            }
            let logits = s
                .avanzar(EntradaBloque::Tokens(entrada), pos)
                .unwrap()
                .logits;
            if let Some(p) = &pf {
                p.disparar();
            }
            logits
        };
        let mut logits = paso(&prompt, 0);
        let (mut tokens, mut pos) = (Vec::new(), prompt.len() as u32);
        let inicio = Instant::now();
        for i in 0..n_gen {
            let t = argmax(&logits);
            tokens.push(t);
            if i + 1 < n_gen {
                logits = paso(&[t], pos);
                pos += 1;
            }
        }
        let ms = inicio.elapsed().as_secs_f64() * 1000.0;
        if let Some(p) = &pf {
            let r = p.registro();
            eprintln!(
                "prefetch: trabajos {} bytes {} cortados {} errores {} descartados {}",
                p.estadisticas.trabajos.load(Ordering::Relaxed),
                p.estadisticas.bytes_leidos.load(Ordering::Relaxed),
                p.estadisticas.trabajos_cortados.load(Ordering::Relaxed),
                p.estadisticas.errores.load(Ordering::Relaxed),
                r.descartados.load(Ordering::Relaxed)
            );
            assert_eq!(r.descartados.load(Ordering::Relaxed), 0);
            assert!(!r.mas_usados(0, 4).is_empty(), "el registro quedo vacio");
        }
        (tokens, ms)
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn olmoe_golden_igual_con_prefetch_0_y_16() {
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA");
        let ruta = Path::new(&ruta);
        let guardado: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/olmoe.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let golden: Vec<i64> = serde_json::from_value(guardado["tokens"].clone()).unwrap();
        for m in [0, 16] {
            let (tokens, _) = generar_con_prefetch(ruta, m, 32);
            let tokens: Vec<i64> = tokens.into_iter().map(i64::from).collect();
            assert_eq!(
                tokens, golden,
                "tokens distintos con --prefetch-expertos {m}"
            );
        }
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn olmoe_mapa_de_expertos_no_se_solapa_y_cubre_los_tensores() {
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA");
        let mapa = expertos::MapaExpertos::leer(Path::new(&ruta)).unwrap();
        let t = mapa.tensores();
        assert_eq!(mapa.n_capas(), 16);
        assert_eq!(t.len(), 16 * 3, "gate, up y down por capa");
        let mut franjas: Vec<(u64, u64)> = Vec::new();
        for x in t {
            assert_eq!(x.n_expertos, 64);
            let mut fin = x.inicio;
            for e in 0..x.n_expertos {
                let (o, b) = x.rango(e).unwrap();
                assert_eq!(o, fin, "{} experto {e} no es contiguo", x.nombre);
                fin = o + b;
                franjas.push((o, b));
            }
            assert_eq!(fin, x.inicio + x.bytes_totales());
        }
        franjas.sort_unstable();
        for w in franjas.windows(2) {
            assert!(w[0].0 + w[0].1 <= w[1].0, "rangos solapados: {w:?}");
        }
        let archivo = std::fs::metadata(&ruta).unwrap().len();
        assert!(franjas.last().map(|(o, b)| o + b).unwrap() <= archivo);
    }

    /// T1.32: sobrecosto del registro de ruteo y del prefetch (alternando para no sesgar por
    /// calentamiento). Escribe el crudo en DEI_CRUDO_T132 si esta definida.
    #[test]
    #[ignore = "medicion: necesita DEI_MODELO_PRUEBA y corre sola"]
    fn medir_sobrecosto_de_registro_y_prefetch() {
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA");
        let ruta = Path::new(&ruta);
        let mut csv = String::from(
            "rep,m,tok_s
",
        );
        let _ = generar_con_prefetch(ruta, 0, 16); // calentamiento
        for rep in 0..5 {
            for m in [0usize, 16] {
                let (_, ms) = generar_con_prefetch(ruta, m, 64);
                csv += &format!(
                    "{rep},{m},{:.3}
",
                    63.0 * 1000.0 / ms
                );
            }
        }
        eprint!("{csv}");
        if let Ok(destino) = std::env::var("DEI_CRUDO_T132") {
            std::fs::write(destino, csv).unwrap();
        }
    }
}
