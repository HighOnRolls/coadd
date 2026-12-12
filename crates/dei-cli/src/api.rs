// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Capa HTTP de `dei red servir` (T1.6): formato de mensajes compatible con la API de OpenAI
//! (`GET /v1/models`, `POST /v1/chat/completions` con y sin streaming SSE).
//!
//! Esta capa no sabe nada del modelo: valida el pedido, se lo pasa al trabajador
//! (`servir.rs`) por un canal y traduce los eventos que vuelven a JSON o SSE. Un solo pedido
//! a la vez: si llega otro mientras se genera, responde 429 (no se encola).

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::UnboundedReceiverStream;

/// Tokens de respuesta por defecto si el pedido no trae `max_tokens` ni se pasa
/// `--max-tokens-defecto` al servidor.
pub const MAX_TOKENS_POR_DEFECTO: u32 = 256;

/// Error ya listo para devolver: codigo HTTP + `{"error": {"message", "type"}}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorApi {
    pub estado: u16,
    pub tipo: &'static str,
    pub mensaje: String,
}

impl ErrorApi {
    pub fn pedido_invalido(mensaje: impl Into<String>) -> Self {
        Self {
            estado: 400,
            tipo: "invalid_request_error",
            mensaje: mensaje.into(),
        }
    }

    pub fn interno(mensaje: impl Into<String>) -> Self {
        Self {
            estado: 500,
            tipo: "server_error",
            mensaje: mensaje.into(),
        }
    }

    /// Un nodo del plan no responde (T1.9): 503, con el nombre del nodo en el mensaje.
    pub fn nodo_caido(mensaje: impl Into<String>) -> Self {
        Self {
            estado: 503,
            tipo: "server_error",
            mensaje: mensaje.into(),
        }
    }

    /// K3a: la red todavia se esta armando (`paso` dice cual). 503 con tipo propio para que la
    /// pagina no lo confunda con un problema de internet.
    pub fn preparando(paso: &str) -> Self {
        Self {
            estado: 503,
            tipo: TIPO_PREPARANDO,
            mensaje: format!("la red se está preparando ({paso}): reintentá en unos segundos"),
        }
    }

    /// K3a: la red esta calentando (primer arranque), tipo propio como `preparando`.
    pub fn calentando() -> Self {
        Self {
            estado: 503,
            tipo: TIPO_CALENTANDO,
            mensaje: "la red está calentando (primer arranque): reintentá en unos segundos".into(),
        }
    }

    pub fn json(&self) -> Value {
        json!({"error": {"message": self.mensaje, "type": self.tipo}})
    }
}

pub const TIPO_PREPARANDO: &str = "red_preparandose";
pub const TIPO_CALENTANDO: &str = "red_calentando";

impl IntoResponse for ErrorApi {
    fn into_response(self) -> Response {
        let estado = StatusCode::from_u16(self.estado).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut r = (estado, axum::Json(self.json())).into_response();
        let espera = match self.estado {
            429 => Some("5"),
            503 => Some("15"),
            _ => None,
        };
        if let Some(e) = espera {
            r.headers_mut()
                .insert(header::RETRY_AFTER, header::HeaderValue::from_static(e));
        }
        r
    }
}

// ---------- pedido ----------

#[derive(Deserialize)]
struct MensajeEntrada {
    role: String,
    content: Contenido,
}

/// `content` puede ser un texto o una lista de partes `{"type": "text", "text": ...}`.
#[derive(Deserialize)]
#[serde(untagged)]
enum Contenido {
    Texto(String),
    Partes(Vec<Parte>),
}

#[derive(Deserialize)]
struct Parte {
    #[serde(rename = "type")]
    tipo: String,
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Stop {
    Uno(String),
    Varios(Vec<String>),
}

/// Cuerpo de `POST /v1/chat/completions`. Los campos que DEI no usa (`model`, `n`, `tools`...)
/// se ignoran sin error, como hacen las apps de chat al mandarlos de rutina.
#[derive(Deserialize)]
struct PedidoEntrada {
    messages: Vec<MensajeEntrada>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    top_p: Option<f32>,
    seed: Option<u64>,
    stop: Option<Stop>,
    #[serde(default)]
    stream: bool,
    chat_template_kwargs: Option<KwargsPlantilla>,
    /// K3a: contexto maximo (tokens de entrada) que quiere el usuario; extension de DEI.
    contexto_max: Option<u32>,
}

/// `chat_template_kwargs` de los clientes compatibles con OpenAI; solo se lee `enable_thinking`.
#[derive(Deserialize)]
struct KwargsPlantilla {
    enable_thinking: Option<bool>,
}

/// Pedido validado.
#[derive(Debug, Clone, PartialEq)]
pub struct Pedido {
    /// Pares (rol, texto).
    pub mensajes: Vec<(String, String)>,
    /// `None` = el pedido no lo trae: se usa el valor por defecto del servidor.
    pub max_tokens: Option<u32>,
    pub temperatura: f32,
    pub top_p: f32,
    pub semilla: Option<u64>,
    pub stop: Vec<String>,
    pub stream: bool,
    /// `chat_template_kwargs.enable_thinking`; `None` = el valor por defecto del servidor.
    pub pensar: Option<bool>,
    /// K3a: contexto maximo de entrada pedido. `None` = no recortar el historial (API local).
    pub contexto_max: Option<u32>,
}

/// Valores que el anfitrion aplico de verdad a un pedido (K3a), para que la pagina los muestre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aplicado {
    /// Tokens de respuesta maximos usados (ya acotados por el tope y por el contexto).
    pub max_tokens: u32,
    /// Contexto de entrada maximo usado (ya acotado por el tope de la red); 0 = sin limite pedido.
    pub contexto_max: u32,
    /// Mensajes viejos que se descartaron para que el historial entrara.
    pub descartados: u32,
    /// La plantilla del modelo permite apagar el pensamiento.
    pub soporta_pensar: bool,
}

impl Aplicado {
    pub fn json(&self) -> Value {
        json!({
            "max_tokens": self.max_tokens,
            "contexto_max": self.contexto_max,
            "descartados": self.descartados,
            "soporta_pensar": self.soporta_pensar,
        })
    }
}

/// K3a: descarta los mensajes mas viejos (no `system`) hasta que `cabe` diga que entra; nunca el
/// ultimo. Tras descartar deja el historial empezando por un `user` (se descartan tambien las
/// respuestas del asistente que quedaron sueltas al principio). Devuelve cuantos descarto.
pub fn recortar_historial(
    mensajes: &mut Vec<(String, String)>,
    mut cabe: impl FnMut(&[(String, String)]) -> bool,
) -> u32 {
    let primero = mensajes.iter().take_while(|m| m.0 == "system").count();
    let mut descartados = 0;
    while !cabe(mensajes) && mensajes.len() - primero > 1 {
        mensajes.remove(primero);
        descartados += 1;
        while mensajes.len() - primero > 1 && mensajes[primero].0 == "assistant" {
            mensajes.remove(primero);
            descartados += 1;
        }
    }
    descartados
}

pub fn validar(cuerpo: &[u8]) -> Result<Pedido, ErrorApi> {
    let e: PedidoEntrada = serde_json::from_slice(cuerpo)
        .map_err(|e| ErrorApi::pedido_invalido(format!("cuerpo invalido: {e}")))?;
    if e.messages.is_empty() {
        return Err(ErrorApi::pedido_invalido("`messages` esta vacio"));
    }
    let mut mensajes = Vec::new();
    for (i, m) in e.messages.into_iter().enumerate() {
        if !matches!(m.role.as_str(), "system" | "user" | "assistant") {
            return Err(ErrorApi::pedido_invalido(format!(
                "messages[{i}].role {:?}: solo system, user o assistant",
                m.role
            )));
        }
        let texto = match m.content {
            Contenido::Texto(t) => t,
            Contenido::Partes(ps) => {
                let mut t = String::new();
                for p in ps {
                    match (p.tipo.as_str(), p.text) {
                        ("text", Some(x)) => t.push_str(&x),
                        (otro, _) => {
                            return Err(ErrorApi::pedido_invalido(format!(
                                "messages[{i}].content: la parte de tipo {otro:?} no esta soportada (solo text)"
                            )));
                        }
                    }
                }
                t
            }
        };
        mensajes.push((m.role, texto));
    }
    let temperatura = e.temperature.unwrap_or(1.0);
    if !(0.0..=2.0).contains(&temperatura) {
        return Err(ErrorApi::pedido_invalido("`temperature` fuera de 0..=2"));
    }
    let top_p = e.top_p.unwrap_or(1.0);
    if !(top_p > 0.0 && top_p <= 1.0) {
        return Err(ErrorApi::pedido_invalido("`top_p` fuera de (0, 1]"));
    }
    if e.contexto_max == Some(0) {
        return Err(ErrorApi::pedido_invalido(
            "`contexto_max` tiene que ser al menos 1",
        ));
    }
    if e.max_tokens == Some(0) {
        return Err(ErrorApi::pedido_invalido(
            "`max_tokens` tiene que ser al menos 1",
        ));
    }
    let stop = match e.stop {
        None => vec![],
        Some(Stop::Uno(s)) => vec![s],
        Some(Stop::Varios(v)) => v,
    };
    if stop.len() > 4 || stop.iter().any(String::is_empty) {
        return Err(ErrorApi::pedido_invalido(
            "`stop`: hasta 4 textos, ninguno vacio",
        ));
    }
    Ok(Pedido {
        mensajes,
        max_tokens: e.max_tokens,
        temperatura,
        top_p,
        semilla: e.seed,
        stop,
        stream: e.stream,
        pensar: e.chat_template_kwargs.and_then(|k| k.enable_thinking),
        contexto_max: e.contexto_max,
    })
}

// ---------- salida ----------

/// Tiempos de un pedido (T1.9). `tok_s` cuenta solo los pasos de decodificacion (el primer token
/// sale del prefill), la misma definicion que `tps_generacion` de `dei red generar`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timings {
    pub prompt_ms: f64,
    pub generacion_ms: f64,
    pub tok_s: f64,
}

impl Timings {
    pub fn json(&self) -> Value {
        json!({
            "prompt_ms": self.prompt_ms,
            "generacion_ms": self.generacion_ms,
            "tok_s": self.tok_s,
        })
    }
}

pub fn respuesta_json(
    id: &str,
    creado: u64,
    modelo: &str,
    texto: &str,
    razon: &str,
    (n_prompt, n_generados): (u32, u32),
    timings: Timings,
) -> Value {
    json!({
        "id": id,
        "object": "chat.completion",
        "created": creado,
        "model": modelo,
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": texto},
            "finish_reason": razon,
        }],
        "usage": {
            "prompt_tokens": n_prompt,
            "completion_tokens": n_generados,
            "total_tokens": n_prompt + n_generados,
        },
        "timings": timings.json(),
    })
}

/// Trozo `chat.completion.chunk`: `delta` es lo que va en `choices[0].delta`.
pub fn trozo_json(id: &str, creado: u64, modelo: &str, delta: Value, razon: Option<&str>) -> Value {
    json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": creado,
        "model": modelo,
        "choices": [{"index": 0, "delta": delta, "finish_reason": razon}],
    })
}

fn sse(v: &Value) -> Bytes {
    Bytes::from(format!("data: {v}\n\n"))
}

pub fn modelos_json(id: &str, creado: u64) -> Value {
    json!({
        "object": "list",
        "data": [{"id": id, "object": "model", "created": creado, "owned_by": "dei"}],
    })
}

/// Evento del trabajador hacia la capa HTTP.
#[derive(Debug, Clone)]
pub enum Evento {
    Texto(String),
    Fin {
        razon: &'static str,
        n_prompt: u32,
        n_generados: u32,
        timings: Timings,
        aplicado: Aplicado,
    },
    Error(ErrorApi),
}

pub struct Trabajo {
    pub pedido: Pedido,
    pub id: String,
    pub eventos: mpsc::UnboundedSender<Evento>,
    /// T3.17: topes de un pedido que viene de otro miembro (`None` = la API local del anfitrion).
    pub topes: Option<Topes>,
}

/// Topes que el anfitrion fija para los pedidos de los miembros (`dei red crear`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Topes {
    /// `max_tokens` maximo por pedido.
    pub max_tokens: u32,
    /// Largo maximo del prompt, en tokens (ya con la plantilla de chat).
    pub max_prompt: u32,
}

pub const TOPE_TOKENS_POR_DEFECTO: u32 = 4096;
pub const TOPE_PROMPT_POR_DEFECTO: u32 = 16384;

/// Estado de un nodo segun el ping (`GET /health`).
#[derive(Debug, Clone, PartialEq)]
pub struct EstadoNodo {
    /// "<multiaddr> (capas a..=b)".
    pub nodo: String,
    /// Tiempo de ida y vuelta del ping, si respondio.
    pub rtt_ms: Option<f64>,
    /// Por que no respondio, si no lo hizo.
    pub error: Option<String>,
}

pub type FuturoSalud = Pin<Box<dyn Future<Output = Vec<EstadoNodo>> + Send>>;

#[derive(Clone)]
pub struct Estado {
    pub trabajos: mpsc::Sender<Trabajo>,
    pub libre: Arc<Semaphore>,
    /// T1.26: `true` mientras `servir` calienta; `/health` da 503 y los pedidos se rechazan.
    pub calentando: Arc<std::sync::atomic::AtomicBool>,
    pub modelo: Arc<str>,
    /// Hace el ping a todos los nodos del plan.
    pub salud: Arc<dyn Fn() -> FuturoSalud + Send + Sync>,
}

fn ahora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Las rutas sin el 404 final: `dei app` las suma a su propio router (T3.17).
pub fn rutas(estado: Estado) -> Router {
    Router::new()
        .route("/v1/models", get(modelos))
        .route("/health", get(salud))
        .route("/v1/chat/completions", post(chat))
        .with_state(estado)
}

pub fn router(estado: Estado) -> Router {
    rutas(estado).fallback(|| async {
        ErrorApi {
            estado: 404,
            tipo: "invalid_request_error",
            mensaje: "ruta desconocida: DEI atiende /v1/models y /v1/chat/completions".into(),
        }
    })
}

/// Igualdad sin cortar en el primer byte distinto (T3.1); el largo si se filtra, no es el secreto.
pub(crate) fn iguales_ct(a: &[u8], b: &[u8]) -> bool {
    let mut d = u8::from(a.len() != b.len());
    for i in 0..a.len().max(b.len()) {
        d |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    d == 0
}

/// `host` (con o sin `:puerto`) es esta misma PC.
fn host_local(host: &str) -> bool {
    let h = host
        .rsplit_once(':')
        .filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit()));
    let h = if host.starts_with('[') {
        host.split(']').next().map(|x| format!("{x}]"))
    } else {
        None
    }
    .unwrap_or_else(|| h.map_or(host, |(n, _)| n).to_string());
    matches!(h.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

/// S1: con el servidor en loopback, rechaza lo que viene de una pagina web: `Host` que no es local
/// (DNS rebinding) u `Origin` que no es local (otra pagina haciendo pedidos desde el navegador).
/// Los clientes locales sin navegador (curl, otras apps) no mandan `Origin` y pasan.
pub fn solo_local(router: Router) -> Router {
    router.layer(axum::middleware::from_fn(
        |pedido: axum::extract::Request, siguiente: axum::middleware::Next| async move {
            let ok = {
                let texto = |k| pedido.headers().get(k).and_then(|v| v.to_str().ok());
                texto(header::HOST).is_none_or(host_local)
                    && texto(header::ORIGIN)
                        .is_none_or(|o| o.strip_prefix("http://").is_some_and(host_local))
            };
            if ok {
                return siguiente.run(pedido).await;
            }
            ErrorApi {
                estado: 403,
                tipo: "invalid_request_error",
                mensaje: "pedido rechazado: Host u Origin que no son de este equipo".into(),
            }
            .into_response()
        },
    ))
}

/// Con `clave`, toda ruta `/v1/*` exige `Authorization: Bearer <clave>` (401 al estilo OpenAI);
/// `/health` y el resto quedan abiertos. Sin clave devuelve el router tal cual (T3.1).
pub fn proteger(router: Router, clave: Option<Arc<str>>) -> Router {
    let Some(clave) = clave else { return router };
    router.layer(axum::middleware::from_fn(
        move |pedido: axum::extract::Request, siguiente: axum::middleware::Next| {
            let clave = clave.clone();
            async move {
                if pedido.uri().path().starts_with("/v1/") {
                    let ok = pedido
                        .headers()
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.strip_prefix("Bearer "))
                        .is_some_and(|t| iguales_ct(t.trim().as_bytes(), clave.as_bytes()));
                    if !ok {
                        let cuerpo = json!({"error": {
                            "message": "clave de API ausente o incorrecta: manda `Authorization: Bearer <clave>`",
                            "type": "invalid_request_error",
                            "code": "invalid_api_key",
                        }});
                        return (StatusCode::UNAUTHORIZED, axum::Json(cuerpo)).into_response();
                    }
                }
                siguiente.run(pedido).await
            }
        },
    ))
}

async fn modelos(State(e): State<Estado>) -> axum::Json<Value> {
    axum::Json(modelos_json(&e.modelo, ahora()))
}

/// 200 con el estado de cada nodo si todos responden el ping; 503 con el mismo detalle si no.
async fn salud(State(e): State<Estado>) -> Response {
    if e.calentando.load(std::sync::atomic::Ordering::Relaxed) {
        let cuerpo = json!({ "estado": "calentando" });
        return (StatusCode::SERVICE_UNAVAILABLE, axum::Json(cuerpo)).into_response();
    }
    let nodos = (e.salud)().await;
    let ok = nodos.iter().all(|n| n.error.is_none());
    let cuerpo = json!({
        "estado": if ok { "ok" } else { "degradado" },
        "nodos": nodos.iter().map(|n| json!({
            "nodo": n.nodo,
            "ok": n.error.is_none(),
            "rtt_ms": n.rtt_ms,
            "error": n.error,
        })).collect::<Vec<_>>(),
    });
    let estado = if ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (estado, axum::Json(cuerpo)).into_response()
}

async fn chat(State(e): State<Estado>, cuerpo: Bytes) -> Result<Response, ErrorApi> {
    let pedido = validar(&cuerpo)?;
    if e.calentando.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(ErrorApi {
            estado: 503,
            tipo: "server_error",
            mensaje: "DEI esta calentando (primer arranque): reintenta en unos segundos".into(),
        });
    }
    let permiso: OwnedSemaphorePermit = e.libre.clone().try_acquire_owned().map_err(|_| ErrorApi {
        estado: 429,
        tipo: "rate_limit_error",
        mensaje: "DEI esta generando otra respuesta y atiende un pedido a la vez: reintenta en unos segundos".into(),
    })?;
    let stream = pedido.stream;
    let id = format!("chatcmpl-{:016x}", rand::random::<u64>());
    let (tx, mut rx) = mpsc::unbounded_channel();
    e.trabajos
        .send(Trabajo {
            pedido,
            id: id.clone(),
            eventos: tx,
            topes: None,
        })
        .await
        .map_err(|_| ErrorApi::interno("el trabajador de DEI ya no esta"))?;
    let creado = ahora();
    let modelo = e.modelo.to_string();

    if !stream {
        let mut texto = String::new();
        loop {
            match rx.recv().await {
                Some(Evento::Texto(t)) => texto.push_str(&t),
                Some(Evento::Fin {
                    razon,
                    n_prompt,
                    n_generados,
                    timings,
                    aplicado,
                }) => {
                    drop(permiso);
                    let mut v = respuesta_json(
                        &id,
                        creado,
                        &modelo,
                        &texto,
                        razon,
                        (n_prompt, n_generados),
                        timings,
                    );
                    v["dei"] = aplicado.json();
                    return Ok(axum::Json(v).into_response());
                }
                Some(Evento::Error(err)) => return Err(err),
                None => return Err(ErrorApi::interno("la generacion se corto sin terminar")),
            }
        }
    }

    // Con stream el error de antes del primer trozo todavia puede ser un error HTTP normal.
    let primero = rx.recv().await;
    if let Some(Evento::Error(err)) = primero {
        return Err(err);
    }
    let inicial = sse(&trozo_json(
        &id,
        creado,
        &modelo,
        json!({"role": "assistant", "content": ""}),
        None,
    ));
    let eventos = tokio_stream::iter(primero).chain(UnboundedReceiverStream::new(rx));
    let cuerpo = tokio_stream::once(inicial)
        .chain(eventos.map(move |ev| {
            // El permiso vive mientras el cuerpo siga vivo (si el cliente corta, se libera).
            let _ = &permiso;
            let mut salida = Vec::new();
            match ev {
                Evento::Texto(t) => salida.extend(sse(&trozo_json(
                    &id,
                    creado,
                    &modelo,
                    json!({"content": t}),
                    None,
                ))),
                Evento::Fin {
                    razon,
                    timings,
                    aplicado,
                    ..
                } => {
                    let mut ultimo = trozo_json(&id, creado, &modelo, json!({}), Some(razon));
                    ultimo["timings"] = timings.json();
                    ultimo["dei"] = aplicado.json();
                    salida.extend(sse(&ultimo));
                    salida.extend_from_slice(
                        b"data: [DONE]

",
                    );
                }
                Evento::Error(err) => {
                    salida.extend(sse(&err.json()));
                    salida.extend_from_slice(
                        b"data: [DONE]

",
                    );
                }
            }
            Bytes::from(salida)
        }))
        .map(Ok::<_, Infallible>);
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(cuerpo))
        .unwrap_or_else(|_| ErrorApi::interno("no se pudo armar la respuesta").into_response()))
}

// ---------- texto ----------

/// Junta bytes de tokens y entrega solo texto UTF-8 completo (un caracter puede venir partido
/// entre dos tokens). Lo invalido se reemplaza.
#[derive(Default)]
pub struct Utf8Parcial(Vec<u8>);

impl Utf8Parcial {
    pub fn empujar(&mut self, bytes: &[u8]) -> String {
        self.0.extend_from_slice(bytes);
        let mut salida = String::new();
        loop {
            match std::str::from_utf8(&self.0) {
                Ok(s) => {
                    salida.push_str(s);
                    self.0.clear();
                    return salida;
                }
                Err(e) => {
                    let (bien, resto) = self.0.split_at(e.valid_up_to());
                    salida.push_str(&String::from_utf8_lossy(bien));
                    match e.error_len() {
                        // Secuencia incompleta al final: se espera al proximo token.
                        None => {
                            self.0 = resto.to_vec();
                            return salida;
                        }
                        Some(n) => {
                            salida.push('\u{FFFD}');
                            self.0 = resto[n..].to_vec();
                        }
                    }
                }
            }
        }
    }

    pub fn terminar(&mut self) -> String {
        let r = String::from_utf8_lossy(&self.0).into_owned();
        self.0.clear();
        r
    }
}

/// Corta en el primer `stop`; retiene el final que podria ser el comienzo de uno.
pub struct FiltroStop {
    stops: Vec<String>,
    pendiente: String,
}

impl FiltroStop {
    pub fn nuevo(stops: Vec<String>) -> Self {
        Self {
            stops,
            pendiente: String::new(),
        }
    }

    /// Devuelve (texto para emitir, si se encontro un `stop`).
    pub fn empujar(&mut self, t: &str) -> (String, bool) {
        self.pendiente.push_str(t);
        let corte = self
            .stops
            .iter()
            .filter_map(|s| self.pendiente.find(s.as_str()))
            .min();
        if let Some(i) = corte {
            let salida = self.pendiente[..i].to_string();
            self.pendiente.clear();
            return (salida, true);
        }
        let mut retener = 0;
        for s in &self.stops {
            for k in (1..=s.len().min(self.pendiente.len())).rev() {
                let desde = self.pendiente.len() - k;
                if self.pendiente.is_char_boundary(desde)
                    && s.as_bytes()
                        .starts_with(&self.pendiente.as_bytes()[desde..])
                {
                    retener = retener.max(k);
                    break;
                }
            }
        }
        let emitir = self.pendiente.len() - retener;
        let salida = self.pendiente[..emitir].to_string();
        self.pendiente.drain(..emitir);
        (salida, false)
    }

    pub fn terminar(&mut self) -> String {
        std::mem::take(&mut self.pendiente)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    fn pedido(json: &str) -> Result<Pedido, ErrorApi> {
        validar(json.as_bytes())
    }

    #[test]
    fn pedido_valido_con_valores_por_defecto() {
        let p = pedido(r#"{"messages":[{"role":"user","content":"hola"}]}"#).unwrap();
        assert_eq!(p.mensajes, vec![("user".to_string(), "hola".to_string())]);
        assert_eq!(p.max_tokens, None);
        assert_eq!(p.pensar, None);
        assert!((p.temperatura - 1.0).abs() < 1e-6);
        assert!(!p.stream && p.stop.is_empty() && p.semilla.is_none());
    }

    #[test]
    fn enable_thinking_se_lee_de_chat_template_kwargs() {
        let con = |k: &str| {
            pedido(&format!(
                r#"{{"messages":[{{"role":"user","content":"x"}}],"chat_template_kwargs":{k}}}"#
            ))
            .unwrap()
            .pensar
        };
        assert_eq!(con(r#"{"enable_thinking":true}"#), Some(true));
        assert_eq!(con(r#"{"enable_thinking":false}"#), Some(false));
        assert_eq!(con(r#"{"otra":1}"#), None);
    }

    #[test]
    fn contenido_en_partes_y_campos_ignorados() {
        let p = pedido(
            r#"{"model":"x","n":1,"messages":[{"role":"user","content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}],"stop":"fin","stream":true,"seed":7}"#,
        )
        .unwrap();
        assert_eq!(p.mensajes[0].1, "ab");
        assert_eq!(p.stop, vec!["fin"]);
        assert!(p.stream);
        assert_eq!(p.semilla, Some(7));
        let e = pedido(r#"{"messages":[{"role":"user","content":[{"type":"image_url"}]}]}"#)
            .unwrap_err();
        assert!(e.mensaje.contains("image_url"), "{}", e.mensaje);
    }

    #[test]
    fn pedidos_invalidos_dan_400() {
        for cuerpo in [
            "no es json",
            r#"{"messages":[]}"#,
            r#"{}"#,
            r#"{"messages":[{"role":"tool","content":"x"}]}"#,
            r#"{"messages":[{"role":"user","content":"x"}],"temperature":3}"#,
            r#"{"messages":[{"role":"user","content":"x"}],"top_p":0}"#,
            r#"{"messages":[{"role":"user","content":"x"}],"max_tokens":0}"#,
            r#"{"messages":[{"role":"user","content":"x"}],"stop":[""]}"#,
        ] {
            let e = pedido(cuerpo).unwrap_err();
            assert_eq!(
                (e.estado, e.tipo),
                (400, "invalid_request_error"),
                "{cuerpo}"
            );
        }
        let v = pedido(r#"{"messages":[]}"#).unwrap_err().json();
        assert!(v["error"]["message"].as_str().unwrap().contains("vacio"));
        assert_eq!(v["error"]["type"], "invalid_request_error");
    }

    #[test]
    fn json_de_respuesta_y_de_trozos() {
        let v = respuesta_json("id1", 5, "m", "hola", "length", (10, 3), TIMINGS);
        assert_eq!(v["object"], "chat.completion");
        assert_eq!(v["choices"][0]["message"]["content"], "hola");
        assert_eq!(v["choices"][0]["finish_reason"], "length");
        assert_eq!(v["usage"]["prompt_tokens"], 10);
        assert_eq!(v["usage"]["completion_tokens"], 3);
        assert_eq!(v["usage"]["total_tokens"], 13);
        let t = trozo_json("id1", 5, "m", json!({"content": "x"}), None);
        assert_eq!(t["object"], "chat.completion.chunk");
        assert!(t["choices"][0]["finish_reason"].is_null());
        assert_eq!(
            String::from_utf8(sse(&t).to_vec()).unwrap(),
            format!("data: {t}\n\n")
        );
        assert_eq!(modelos_json("olmoe", 1)["data"][0]["id"], "olmoe");
    }

    #[test]
    fn utf8_partido_entre_tokens() {
        let mut u = Utf8Parcial::default();
        let euro = "€".as_bytes(); // 3 bytes
        assert_eq!(u.empujar(&euro[..1]), "");
        assert_eq!(u.empujar(&euro[1..2]), "");
        assert_eq!(u.empujar(&euro[2..]), "€");
        assert_eq!(u.empujar(b"a\xFFb"), "a\u{FFFD}b");
        assert_eq!(u.empujar(&euro[..2]), "");
        assert_eq!(u.terminar(), "\u{FFFD}");
    }

    #[test]
    fn filtro_stop_corta_y_retiene_prefijos() {
        let mut f = FiltroStop::nuevo(vec!["FIN".into()]);
        assert_eq!(f.empujar("hola F"), ("hola ".to_string(), false));
        assert_eq!(f.empujar("I"), (String::new(), false));
        assert_eq!(f.empujar("Xz"), ("FIXz".to_string(), false));
        let mut f = FiltroStop::nuevo(vec!["FIN".into()]);
        assert_eq!(f.empujar("ab FI"), ("ab ".to_string(), false));
        assert_eq!(f.empujar("N resto"), (String::new(), true));
        let mut f = FiltroStop::nuevo(vec!["FIN".into()]);
        assert_eq!(f.empujar("F"), (String::new(), false));
        assert_eq!(f.terminar(), "F");
        let mut sin = FiltroStop::nuevo(vec![]);
        assert_eq!(sin.empujar("todo"), ("todo".to_string(), false));
    }

    const APLICADO: Aplicado = Aplicado {
        max_tokens: 64,
        contexto_max: 0,
        descartados: 0,
        soporta_pensar: true,
    };

    fn hist(roles: &[&str]) -> Vec<(String, String)> {
        roles
            .iter()
            .map(|r| (r.to_string(), "x".repeat(10)))
            .collect()
    }

    #[test]
    fn el_recorte_descarta_lo_mas_viejo_y_nunca_el_ultimo() {
        // Cabe 30 caracteres = 3 mensajes de 10; queda system + el ultimo user (se van 4).
        let mut m = hist(&["system", "user", "assistant", "user", "assistant", "user"]);
        let d = recortar_historial(&mut m, |x| x.iter().map(|y| y.1.len()).sum::<usize>() <= 30);
        assert_eq!(m.first().map(|x| x.0.as_str()), Some("system"));
        assert_eq!(m.last().map(|x| x.0.as_str()), Some("user"));
        assert_eq!(m.len(), 2, "{m:?}");
        assert_eq!(d, 4);
        // Nada cabe: queda solo el ultimo mensaje (mas el system) y no se vacia.
        let mut m = hist(&["user", "assistant", "user"]);
        let d = recortar_historial(&mut m, |_| false);
        assert_eq!((m.len(), d), (1, 2));
        // Si ya cabe no toca nada.
        let mut m = hist(&["user", "assistant", "user"]);
        assert_eq!(recortar_historial(&mut m, |_| true), 0);
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn contexto_max_se_lee_y_cero_se_rechaza() {
        let p = validar(br#"{"messages":[{"role":"user","content":"x"}],"contexto_max":4096}"#)
            .unwrap();
        assert_eq!(p.contexto_max, Some(4096));
        assert!(
            validar(br#"{"messages":[{"role":"user","content":"x"}],"contexto_max":0}"#).is_err()
        );
    }

    const TIMINGS: Timings = Timings {
        prompt_ms: 12.5,
        generacion_ms: 100.0,
        tok_s: 20.0,
    };

    /// Servidor real en un puerto libre con un trabajador falso que contesta `eventos`.
    async fn levantar(eventos: Vec<Evento>) -> (std::net::SocketAddr, Arc<Semaphore>) {
        levantar_con_salud(eventos, vec![]).await
    }

    async fn levantar_con_salud(
        eventos: Vec<Evento>,
        nodos: Vec<EstadoNodo>,
    ) -> (std::net::SocketAddr, Arc<Semaphore>) {
        let (dir, libre, _) = levantar_con_calentamiento(eventos, nodos).await;
        (dir, libre)
    }

    async fn levantar_con_calentamiento(
        eventos: Vec<Evento>,
        nodos: Vec<EstadoNodo>,
    ) -> (
        std::net::SocketAddr,
        Arc<Semaphore>,
        Arc<std::sync::atomic::AtomicBool>,
    ) {
        let (tx, mut rx) = mpsc::channel::<Trabajo>(1);
        let libre = Arc::new(Semaphore::new(1));
        let calentando = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let estado = Estado {
            trabajos: tx,
            libre: libre.clone(),
            calentando: calentando.clone(),
            modelo: "olmoe".into(),
            salud: Arc::new(move || {
                let n = nodos.clone();
                Box::pin(async move { n })
            }),
        };
        tokio::spawn(async move {
            while let Some(t) = rx.recv().await {
                for e in &eventos {
                    let _ = t.eventos.send(e.clone());
                }
            }
        });
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dir = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, router(estado)).await });
        (dir, libre, calentando)
    }

    async fn http(
        dir: std::net::SocketAddr,
        metodo: &str,
        ruta: &str,
        cuerpo: &str,
    ) -> (u16, String) {
        let mut s = TcpStream::connect(dir).await.unwrap();
        let req = format!(
            "{metodo} {ruta} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{cuerpo}",
            cuerpo.len()
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut sal = Vec::new();
        s.read_to_end(&mut sal).await.unwrap();
        let t = String::from_utf8(sal).unwrap();
        let estado = t[9..12].parse().unwrap();
        let cuerpo = t.split_once("\r\n\r\n").unwrap().1.to_string();
        (estado, cuerpo)
    }

    const PIDE: &str = r#"{"messages":[{"role":"user","content":"hola"}]"#;

    #[tokio::test]
    async fn http_modelos_ruta_desconocida_y_cuerpo_invalido() {
        let (dir, _) = levantar(vec![]).await;
        let (e, c) = http(dir, "GET", "/v1/models", "").await;
        assert_eq!(e, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&c).unwrap()["data"][0]["id"],
            "olmoe"
        );
        let (e, c) = http(dir, "GET", "/otra", "").await;
        assert_eq!(e, 404);
        assert!(c.contains("\"type\":\"invalid_request_error\""), "{c}");
        let (e, c) = http(dir, "POST", "/v1/chat/completions", "{").await;
        assert_eq!(e, 400);
        assert!(c.contains("cuerpo invalido"), "{c}");
    }

    #[test]
    fn hosts_locales() {
        for h in [
            "127.0.0.1",
            "127.0.0.1:8080",
            "localhost:1",
            "[::1]:80",
            "[::1]",
        ] {
            assert!(host_local(h), "{h}");
        }
        for h in [
            "evil.com",
            "127.0.0.1.evil.com:80",
            "10.0.0.5:80",
            "localhost.evil.com",
            "",
        ] {
            assert!(!host_local(h), "{h}");
        }
    }

    #[tokio::test]
    async fn solo_local_rechaza_host_y_origen_ajenos() {
        let (dir, _) = levantar(vec![]).await;
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let d2 = l.local_addr().unwrap();
        let _ = dir;
        let (tx, _rx) = mpsc::channel::<Trabajo>(1);
        let estado = Estado {
            trabajos: tx,
            libre: Arc::new(Semaphore::new(1)),
            calentando: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            modelo: "olmoe".into(),
            salud: Arc::new(|| Box::pin(async { Vec::new() })),
        };
        tokio::spawn(async move { axum::serve(l, solo_local(router(estado))).await });
        let pedir = |host: &'static str, origen: &'static str| async move {
            let mut s = TcpStream::connect(d2).await.unwrap();
            let o = if origen.is_empty() {
                String::new()
            } else {
                format!(
                    "Origin: {origen}
"
                )
            };
            let req = format!(
                "GET /v1/models HTTP/1.1
Host: {host}
{o}Connection: close

"
            );
            s.write_all(req.as_bytes()).await.unwrap();
            let mut sal = String::new();
            s.read_to_string(&mut sal).await.unwrap();
            sal[9..12].parse::<u16>().unwrap()
        };
        assert_eq!(pedir("127.0.0.1:1", "").await, 200); // cliente local sin navegador
        assert_eq!(pedir("localhost:1", "http://localhost:3000").await, 200);
        assert_eq!(pedir("evil.com", "").await, 403); // DNS rebinding
        assert_eq!(pedir("127.0.0.1:1", "http://evil.com").await, 403); // otra pagina
        assert_eq!(pedir("127.0.0.1:1", "null").await, 403);
    }

    #[tokio::test]
    async fn clave_api_protege_v1_y_deja_health() {
        let (tx, _rx) = mpsc::channel::<Trabajo>(1);
        let estado = Estado {
            trabajos: tx,
            libre: Arc::new(Semaphore::new(1)),
            calentando: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            modelo: "olmoe".into(),
            salud: Arc::new(|| Box::pin(async { vec![] })),
        };
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dir = l.local_addr().unwrap();
        let app = proteger(router(estado), Some("secreta".into()));
        tokio::spawn(async move { axum::serve(l, app).await });
        let get = |cab: &'static str| async move {
            let mut s = TcpStream::connect(dir).await.unwrap();
            let req =
                format!("GET /v1/models HTTP/1.1\r\nHost: x\r\nConnection: close\r\n{cab}\r\n");
            s.write_all(req.as_bytes()).await.unwrap();
            let mut sal = String::new();
            s.read_to_string(&mut sal).await.unwrap();
            (sal[9..12].parse::<u16>().unwrap(), sal)
        };
        let (e, c) = get("").await;
        assert_eq!(e, 401, "{c}");
        assert!(c.contains("invalid_api_key"), "{c}");
        assert_eq!(get("Authorization: Bearer otra\r\n").await.0, 401);
        assert_eq!(get("Authorization: Bearer secreta\r\n").await.0, 200);
        assert_eq!(http(dir, "GET", "/health", "").await.0, 200);
        assert!(
            iguales_ct(b"ab", b"ab") && !iguales_ct(b"ab", b"abc") && !iguales_ct(b"ab", b"ac")
        );
    }

    #[tokio::test]
    async fn http_sin_streaming() {
        let (dir, _) = levantar(vec![
            Evento::Texto("ho".into()),
            Evento::Texto("la".into()),
            Evento::Fin {
                razon: "stop",
                n_prompt: 4,
                n_generados: 2,
                timings: TIMINGS,
                aplicado: APLICADO,
            },
        ])
        .await;
        let (e, c) = http(dir, "POST", "/v1/chat/completions", &format!("{PIDE}}}")).await;
        assert_eq!(e, 200);
        let v: Value = serde_json::from_str(&c).unwrap();
        assert_eq!(v["choices"][0]["message"]["content"], "hola");
        assert_eq!(v["choices"][0]["finish_reason"], "stop");
        assert_eq!(v["usage"]["total_tokens"], 6);
        assert_eq!(v["timings"]["prompt_ms"], 12.5);
        assert_eq!(v["timings"]["generacion_ms"], 100.0);
        assert_eq!(v["timings"]["tok_s"], 20.0);
    }

    #[tokio::test]
    async fn http_con_streaming_termina_en_done() {
        let (dir, _) = levantar(vec![
            Evento::Texto("ho".into()),
            Evento::Texto("la".into()),
            Evento::Fin {
                razon: "length",
                n_prompt: 4,
                n_generados: 2,
                timings: TIMINGS,
                aplicado: APLICADO,
            },
        ])
        .await;
        let (e, c) = http(
            dir,
            "POST",
            "/v1/chat/completions",
            &format!("{PIDE},\"stream\":true}}"),
        )
        .await;
        assert_eq!(e, 200);
        let datos: Vec<&str> = c.lines().filter_map(|l| l.strip_prefix("data: ")).collect();
        assert_eq!(datos.len(), 5, "{c}");
        assert_eq!(datos[4], "[DONE]");
        let trozos: Vec<Value> = datos[..4]
            .iter()
            .map(|d| serde_json::from_str(d).unwrap())
            .collect();
        assert_eq!(trozos[0]["choices"][0]["delta"]["role"], "assistant");
        assert_eq!(trozos[1]["choices"][0]["delta"]["content"], "ho");
        assert_eq!(trozos[2]["choices"][0]["delta"]["content"], "la");
        assert_eq!(trozos[3]["choices"][0]["finish_reason"], "length");
        // Los timings van en el ultimo trozo antes de [DONE] (y en ningun otro).
        assert_eq!(trozos[3]["timings"]["tok_s"], 20.0);
        assert!(trozos[..3].iter().all(|t| t.get("timings").is_none()));
    }

    #[tokio::test]
    async fn http_nodo_caido_es_503_con_el_nombre() {
        let msg = "el nodo 1 (/ip4/1.2.3.4/tcp/4001/p2p/X, capas 8..=15) no responde";
        let (dir, _) = levantar(vec![Evento::Error(ErrorApi::nodo_caido(msg))]).await;
        for extra in ["", ",\"stream\":true"] {
            let (e, c) = http(
                dir,
                "POST",
                "/v1/chat/completions",
                &format!("{PIDE}{extra}}}"),
            )
            .await;
            assert_eq!(e, 503, "{c}");
            assert!(c.contains("capas 8..=15"), "{c}");
            assert!(c.contains("\"type\":\"server_error\""), "{c}");
        }
    }

    #[tokio::test]
    async fn health_200_si_todos_responden_y_503_con_detalle_si_alguno_no() {
        let bien = EstadoNodo {
            nodo: "A (capas 8..=15)".into(),
            rtt_ms: Some(1.5),
            error: None,
        };
        let (dir, _) = levantar_con_salud(vec![], vec![bien.clone()]).await;
        let (e, c) = http(dir, "GET", "/health", "").await;
        assert_eq!(e, 200, "{c}");
        let v: Value = serde_json::from_str(&c).unwrap();
        assert_eq!(v["estado"], "ok");
        assert_eq!(v["nodos"][0]["rtt_ms"], 1.5);
        let mal = EstadoNodo {
            nodo: "B (capas 16..=23)".into(),
            rtt_ms: None,
            error: Some("sin respuesta en 3 s".into()),
        };
        let (dir, _) = levantar_con_salud(vec![], vec![bien, mal]).await;
        let (e, c) = http(dir, "GET", "/health", "").await;
        assert_eq!(e, 503, "{c}");
        let v: Value = serde_json::from_str(&c).unwrap();
        assert_eq!(v["nodos"][0]["ok"], true);
        assert_eq!(v["nodos"][1]["ok"], false);
        assert!(
            c.contains("B (capas 16..=23)") && c.contains("sin respuesta"),
            "{c}"
        );
    }

    #[tokio::test]
    async fn health_503_calentando_y_pedidos_rechazados_mientras_calienta() {
        use std::sync::atomic::Ordering::Relaxed;
        let (dir, _, calentando) = levantar_con_calentamiento(vec![], vec![]).await;
        calentando.store(true, Relaxed);
        let (e, c) = http(dir, "GET", "/health", "").await;
        assert_eq!(e, 503, "{c}");
        let v: Value = serde_json::from_str(&c).unwrap();
        assert_eq!(v["estado"], "calentando");
        let (e, _) = http(dir, "POST", "/v1/chat/completions", &format!("{PIDE}}}")).await;
        assert_eq!(e, 503);
        calentando.store(false, Relaxed);
        let (e, _) = http(dir, "GET", "/health", "").await;
        assert_eq!(e, 200);
    }

    #[tokio::test]
    async fn http_error_del_trabajador_y_429_si_esta_ocupado() {
        let (dir, libre) = levantar(vec![Evento::Error(ErrorApi::pedido_invalido(
            "el modelo no trae plantilla de chat",
        ))])
        .await;
        for extra in ["", ",\"stream\":true"] {
            let (e, c) = http(
                dir,
                "POST",
                "/v1/chat/completions",
                &format!("{PIDE}{extra}}}"),
            )
            .await;
            assert_eq!(e, 400, "{c}");
            assert!(c.contains("plantilla"), "{c}");
        }
        // Con el permiso tomado (otro pedido generando) la respuesta es 429.
        let _ocupado = libre.clone().try_acquire_owned().unwrap();
        let (e, c) = http(dir, "POST", "/v1/chat/completions", &format!("{PIDE}}}")).await;
        assert_eq!(e, 429);
        assert!(c.contains("un pedido a la vez"), "{c}");
    }
}
