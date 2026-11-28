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

/// Tokens de respuesta por defecto si el pedido no trae `max_tokens`.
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

    pub fn json(&self) -> Value {
        json!({"error": {"message": self.mensaje, "type": self.tipo}})
    }
}

impl IntoResponse for ErrorApi {
    fn into_response(self) -> Response {
        let estado = StatusCode::from_u16(self.estado).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut r = (estado, axum::Json(self.json())).into_response();
        if self.estado == 429 {
            r.headers_mut()
                .insert(header::RETRY_AFTER, header::HeaderValue::from_static("5"));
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
}

/// Pedido validado.
#[derive(Debug, Clone, PartialEq)]
pub struct Pedido {
    /// Pares (rol, texto).
    pub mensajes: Vec<(String, String)>,
    pub max_tokens: u32,
    pub temperatura: f32,
    pub top_p: f32,
    pub semilla: Option<u64>,
    pub stop: Vec<String>,
    pub stream: bool,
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
        max_tokens: e.max_tokens.unwrap_or(MAX_TOKENS_POR_DEFECTO),
        temperatura,
        top_p,
        semilla: e.seed,
        stop,
        stream: e.stream,
    })
}

// ---------- salida ----------

pub fn respuesta_json(
    id: &str,
    creado: u64,
    modelo: &str,
    texto: &str,
    razon: &str,
    n_prompt: u32,
    n_generados: u32,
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
    },
    Error(ErrorApi),
}

pub struct Trabajo {
    pub pedido: Pedido,
    pub id: String,
    pub eventos: mpsc::UnboundedSender<Evento>,
}

#[derive(Clone)]
pub struct Estado {
    pub trabajos: mpsc::Sender<Trabajo>,
    pub libre: Arc<Semaphore>,
    pub modelo: Arc<str>,
}

fn ahora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn router(estado: Estado) -> Router {
    Router::new()
        .route("/v1/models", get(modelos))
        .route("/v1/chat/completions", post(chat))
        .fallback(|| async {
            ErrorApi {
                estado: 404,
                tipo: "invalid_request_error",
                mensaje: "ruta desconocida: DEI atiende /v1/models y /v1/chat/completions".into(),
            }
        })
        .with_state(estado)
}

async fn modelos(State(e): State<Estado>) -> axum::Json<Value> {
    axum::Json(modelos_json(&e.modelo, ahora()))
}

async fn chat(State(e): State<Estado>, cuerpo: Bytes) -> Result<Response, ErrorApi> {
    let pedido = validar(&cuerpo)?;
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
                }) => {
                    drop(permiso);
                    let v =
                        respuesta_json(&id, creado, &modelo, &texto, razon, n_prompt, n_generados);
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
                Evento::Fin { razon, .. } => {
                    salida.extend(sse(&trozo_json(
                        &id,
                        creado,
                        &modelo,
                        json!({}),
                        Some(razon),
                    )));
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
        assert_eq!(p.max_tokens, MAX_TOKENS_POR_DEFECTO);
        assert!((p.temperatura - 1.0).abs() < 1e-6);
        assert!(!p.stream && p.stop.is_empty() && p.semilla.is_none());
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
        let v = respuesta_json("id1", 5, "m", "hola", "length", 10, 3);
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

    /// Servidor real en un puerto libre con un trabajador falso que contesta `eventos`.
    async fn levantar(eventos: Vec<Evento>) -> (std::net::SocketAddr, Arc<Semaphore>) {
        let (tx, mut rx) = mpsc::channel::<Trabajo>(1);
        let libre = Arc::new(Semaphore::new(1));
        let estado = Estado {
            trabajos: tx,
            libre: libre.clone(),
            modelo: "olmoe".into(),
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
        (dir, libre)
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

    #[tokio::test]
    async fn http_sin_streaming() {
        let (dir, _) = levantar(vec![
            Evento::Texto("ho".into()),
            Evento::Texto("la".into()),
            Evento::Fin {
                razon: "stop",
                n_prompt: 4,
                n_generados: 2,
            },
        ])
        .await;
        let (e, c) = http(dir, "POST", "/v1/chat/completions", &format!("{PIDE}}}")).await;
        assert_eq!(e, 200);
        let v: Value = serde_json::from_str(&c).unwrap();
        assert_eq!(v["choices"][0]["message"]["content"], "hola");
        assert_eq!(v["choices"][0]["finish_reason"], "stop");
        assert_eq!(v["usage"]["total_tokens"], 6);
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
