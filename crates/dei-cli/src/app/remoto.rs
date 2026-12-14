// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K8: `coadd-remoto.json`, el JSON firmado que publica la pagina intermedia: version nueva
//! (aviso + boton Actualizar) y catalogo de modelos con sus huellas. La app lo baja al arrancar y
//! cada 6 h desde una URL configurable (vacia = apagado) y lo **descarta** si la firma ed25519 no
//! es valida. Nunca ejecuta nada: "Actualizar" solo baja el archivo, lo verifica y abre la carpeta.
//!
//! Firma: ed25519 sobre el JSON sin el campo `firma`, serializado canonico (claves ordenadas,
//! sin espacios, `serde_json`); la firma va en base64 dentro del mismo JSON. La privada vive fuera
//! del repo (`dei firmar-remoto`); aca solo esta la publica.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Estado, Interno, avisar, bloqueo, error};
use crate::catalogo::{Modelo, ModeloRemoto};

/// Clave publica ed25519 del proyecto (base64). La privada NO esta en el repo.
const CLAVE_PUBLICA_B64: &str = "yJwwp5CFiMwVHp+UOqpt/FgDsvueXhNRL+uMbN4qZEM=";
/// Cada cuanto se vuelve a revisar el JSON remoto.
pub const CADA: Duration = Duration::from_secs(6 * 3600);
const ARCHIVO_URL: &str = "remoto.json";
const ARCHIVO_CACHE: &str = "remoto-cache.json";
const VARIABLE_URL: &str = "COADD_REMOTO_URL";
/// R1: URL del JSON remoto cuando no hay variable ni `remoto.json` (un `remoto.json` con url vacia lo apaga).
const URL_POR_DEFECTO: &str = "https://highonrolls.github.io/coadd/coadd-remoto.json";
/// El JSON remoto no pasa de esto (el real pesa unos KB).
const MAX_JSON: u64 = 1 << 20;
/// Tope del instalador si el JSON no dice cuantos bytes mide.
const MAX_INSTALADOR: u64 = 4 << 30;
/// Marca de la primera linea de un archivo de clave privada (ver `dei firmar-remoto`).
const MARCA_PRIVADA: &str = "DEI-FIRMA-PRIVADA ";

// ---------------------------------------------------------------- firma

pub fn clave_publica() -> Result<VerifyingKey, String> {
    let b = B64
        .decode(CLAVE_PUBLICA_B64)
        .map_err(|x| format!("clave publica: {x}"))?;
    let b: [u8; 32] = b
        .try_into()
        .map_err(|_| "clave publica: largo".to_string())?;
    VerifyingKey::from_bytes(&b).map_err(|x| format!("clave publica: {x}"))
}

/// Mismo valor con las claves de cada objeto en orden (no depende de la configuracion de serde_json).
fn ordenar(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut ks: Vec<&String> = m.keys().collect();
            ks.sort();
            Value::Object(
                ks.into_iter()
                    .map(|k| (k.clone(), ordenar(&m[k])))
                    .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.iter().map(ordenar).collect()),
        otro => otro.clone(),
    }
}

/// Bytes que se firman: el objeto sin `firma`, canonico.
fn canonico(v: &Value) -> Result<Vec<u8>, String> {
    let Value::Object(m) = v else {
        return Err("el JSON remoto tiene que ser un objeto".into());
    };
    let mut m: Map<String, Value> = m.clone();
    m.remove("firma");
    serde_json::to_vec(&ordenar(&Value::Object(m))).map_err(|x| x.to_string())
}

/// Agrega (o reemplaza) el campo `firma`.
pub fn firmar(v: &Value, clave: &SigningKey) -> Result<Value, String> {
    let firma: Signature = clave.sign(&canonico(v)?);
    let mut v = v.clone();
    v["firma"] = json!(B64.encode(firma.to_bytes()));
    Ok(v)
}

/// Contenido del JSON remoto, ya con la firma verificada.
#[derive(Debug, Clone, Deserialize)]
pub struct Remoto {
    pub version: String,
    pub url: String,
    pub actualizar: bool,
    #[serde(default)]
    pub notas: String,
    /// S1: segundos Unix en que se firmo el aviso (va dentro de lo firmado). Un aviso con `emitido`
    /// menor que el ultimo aceptado se descarta (anti-reenvio de avisos viejos); sin el campo vale 0.
    #[serde(default)]
    pub emitido: u64,
    /// Del archivo de `url`, si el JSON los trae (se verifican al bajar).
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub bytes: Option<u64>,
    #[serde(default)]
    pub catalogo: Vec<ModeloRemoto>,
    /// R1: relays abiertos (multiaddr con /p2p/<id>, sin clave de red) que se suman a los compilados.
    #[serde(default)]
    pub relays: Vec<String>,
}

/// Verifica la firma y recien despues interpreta el contenido.
pub fn verificar(texto: &str, clave: &VerifyingKey) -> Result<Remoto, String> {
    let v: Value = serde_json::from_str(texto).map_err(|x| format!("no es JSON: {x}"))?;
    let firma = v.get("firma").and_then(Value::as_str).ok_or("sin firma")?;
    let firma = B64
        .decode(firma)
        .map_err(|x| format!("firma ilegible: {x}"))?;
    let firma = Signature::from_slice(&firma).map_err(|x| format!("firma ilegible: {x}"))?;
    clave
        .verify_strict(&canonico(&v)?, &firma)
        .map_err(|_| "firma invalida".to_string())?;
    serde_json::from_value(v).map_err(|x| format!("formato: {x}"))
}

/// `dei firmar-remoto --generar <ruta>`: par nuevo; la privada se guarda (sin pisar nada) y se
/// devuelve la publica en base64.
pub fn generar_clave(ruta: &Path) -> Result<String, String> {
    let semilla: [u8; 32] = rand::random();
    let clave = SigningKey::from_bytes(&semilla);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(ruta)
        .map_err(|x| format!("no se pudo crear {}: {x}", ruta.display()))?;
    writeln!(f, "{MARCA_PRIVADA}{}", B64.encode(semilla)).map_err(|x| x.to_string())?;
    Ok(B64.encode(clave.verifying_key().to_bytes()))
}

fn leer_clave_privada(ruta: &Path) -> Result<SigningKey, String> {
    let t = std::fs::read_to_string(ruta)
        .map_err(|x| format!("no se pudo leer {}: {x}", ruta.display()))?;
    let b = B64
        .decode(
            t.trim()
                .strip_prefix(MARCA_PRIVADA)
                .ok_or("no es una clave de firma")?,
        )
        .map_err(|x| format!("clave ilegible: {x}"))?;
    let b: [u8; 32] = b.try_into().map_err(|_| "clave: largo".to_string())?;
    Ok(SigningKey::from_bytes(&b))
}

/// `dei firmar-remoto --clave <k> --entrada <json> [--salida <json>]`: firma y escribe (o imprime).
pub fn firmar_archivo(clave: &Path, entrada: &Path, salida: Option<&Path>) -> Result<(), String> {
    let t = std::fs::read_to_string(entrada)
        .map_err(|x| format!("no se pudo leer {}: {x}", entrada.display()))?;
    let v: Value = serde_json::from_str(&t).map_err(|x| format!("no es JSON: {x}"))?;
    let k = leer_clave_privada(clave)?;
    let firmado = serde_json::to_string_pretty(&firmar(&v, &k)?).map_err(|x| x.to_string())?;
    match salida {
        Some(s) => std::fs::write(s, firmado).map_err(|x| format!("{}: {x}", s.display())),
        None => {
            println!("{firmado}");
            Ok(())
        }
    }
}

// ---------------------------------------------------------------- estado del cliente

/// Avance de una bajada (lo lee la pagina cada segundo).
pub struct Progreso {
    /// `libre`, `bajando` o `error`.
    fase: Mutex<(&'static str, String)>,
    bajados: AtomicU64,
    total: AtomicU64,
}

impl Progreso {
    fn nuevo() -> Self {
        Self {
            fase: Mutex::new(("libre", String::new())),
            bajados: AtomicU64::new(0),
            total: AtomicU64::new(0),
        }
    }

    /// Pasa a `bajando`; `false` si ya habia una en curso.
    fn empezar(&self, total: u64) -> bool {
        let mut f = bloqueo(&self.fase);
        if f.0 == "bajando" {
            return false;
        }
        *f = ("bajando", String::new());
        self.bajados.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        true
    }

    fn terminar(&self, r: Result<(), String>) {
        *bloqueo(&self.fase) = match r {
            Ok(()) => ("libre", String::new()),
            Err(x) => ("error", x),
        };
    }

    fn json(&self) -> Value {
        let (fase, motivo) = bloqueo(&self.fase).clone();
        json!({ "fase": fase, "error": motivo,
                "bajados": self.bajados.load(Ordering::Relaxed),
                "total": self.total.load(Ordering::Relaxed) })
    }
}

#[derive(Default)]
struct Ultimo {
    remoto: Option<Remoto>,
    catalogo: Vec<Modelo>,
    error: Option<String>,
    /// Archivo del instalador ya bajado y verificado.
    bajado: Option<PathBuf>,
}

pub struct Cliente {
    clave: VerifyingKey,
    ultimo: Mutex<Ultimo>,
    actualizacion: Progreso,
    modelo: Progreso,
    /// Id del modelo que se esta bajando.
    modelo_id: Mutex<String>,
}

impl Cliente {
    pub fn nuevo(clave: VerifyingKey) -> Self {
        Self {
            clave,
            ultimo: Mutex::new(Ultimo::default()),
            actualizacion: Progreso::nuevo(),
            modelo: Progreso::nuevo(),
            modelo_id: Mutex::new(String::new()),
        }
    }

    /// Catalogo remoto si hay uno valido; si no, el embebido.
    pub fn catalogo(&self) -> Vec<Modelo> {
        let u = bloqueo(&self.ultimo);
        if u.catalogo.is_empty() {
            crate::catalogo::embebido()
        } else {
            u.catalogo.clone()
        }
    }

    fn aceptar(&self, r: Remoto) {
        let mut u = bloqueo(&self.ultimo);
        let mut cat = Vec::new();
        for m in &r.catalogo {
            match m.a_modelo() {
                Ok(m) => cat.push(m),
                Err(x) => u.error = Some(format!("entrada del catalogo ignorada: {x}")),
            }
        }
        u.catalogo = cat;
        // R1: una direccion mal escrita se ignora y se anota; no tumba el resto del aviso.
        let mut relays = Vec::new();
        for t in &r.relays {
            match crate::invitacion::parsear_relay(t.trim()) {
                Ok(d) => relays.push(d),
                Err(x) => u.error = Some(format!("relay del aviso ignorado: {x}")),
            }
        }
        dei_red::transporte::fijar_relays_abiertos(&relays);
        u.remoto = Some(r);
    }
}

fn archivo_url(carpeta: &Path) -> PathBuf {
    carpeta.join(ARCHIVO_URL)
}

/// URL del JSON remoto: la variable de entorno manda; si no, la guardada. Vacia = apagado.
pub fn url_configurada(carpeta: &Path) -> String {
    if let Ok(u) = std::env::var(VARIABLE_URL)
        && !u.trim().is_empty()
    {
        return u.trim().into();
    }
    std::fs::read_to_string(archivo_url(carpeta))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["url"].as_str().map(|s| s.trim().to_string()))
        .unwrap_or_else(|| URL_POR_DEFECTO.to_string())
}

fn descargar_texto(url: &str) -> Result<String, String> {
    if !crate::catalogo::url_permitida(url) {
        return Err("la dirección tiene que ser https://".into());
    }
    let ag: ureq::Agent = ureq::Agent::config_builder()
        .https_only(!crate::catalogo::es_loopback(url))
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut r = ag
        .get(url)
        .call()
        .map_err(|x| format!("no se pudo bajar: {x}"))?;
    r.body_mut()
        .with_config()
        .limit(MAX_JSON)
        .read_to_string()
        .map_err(|x| format!("respuesta ilegible: {x}"))
}

/// Una revision: baja, verifica y guarda. Sin URL no hace nada. Una firma rota se ignora y se
/// anota en el log de la app; lo ultimo bueno se conserva.
pub fn revisar(e: &Interno) -> Result<(), String> {
    let url = url_configurada(&e.carpeta);
    if url.is_empty() {
        return Ok(());
    }
    let r = descargar_texto(&url)
        .and_then(|t| verificar(&t, &e.remoto.clave).map(|r| (t, r)))
        .and_then(|(t, r)| {
            let guardado = bloqueo(&e.remoto.ultimo)
                .remoto
                .as_ref()
                .map_or(0, |g| g.emitido);
            if r.emitido < guardado {
                return Err(format!(
                    "aviso más viejo que el guardado (emitido {} < {guardado})",
                    r.emitido
                ));
            }
            Ok((t, r))
        });
    match r {
        Ok((texto, r)) => {
            // Cache firmado: sin red, el proximo arranque conserva el catalogo (se re-verifica al leerlo).
            let _ = std::fs::write(e.carpeta.join(ARCHIVO_CACHE), texto);
            e.remoto.aceptar(r);
            bloqueo(&e.remoto.ultimo).error = None;
            Ok(())
        }
        Err(x) => {
            avisar(&e.carpeta, &format!("remoto ignorado ({url}): {x}"));
            bloqueo(&e.remoto.ultimo).error = Some(x.clone());
            Err(x)
        }
    }
}

#[cfg(test)]
pub(super) fn bloqueo_emitido(e: &Interno) -> u64 {
    bloqueo(&e.remoto.ultimo)
        .remoto
        .as_ref()
        .map_or(0, |g| g.emitido)
}

/// Al arrancar: lo ultimo que se bajo bien, re-verificado.
pub fn cargar_cache(e: &Interno) {
    if let Ok(t) = std::fs::read_to_string(e.carpeta.join(ARCHIVO_CACHE))
        && let Ok(r) = verificar(&t, &e.remoto.clave)
    {
        e.remoto.aceptar(r);
    }
}

/// Revisa al arrancar y cada `cada` (la primera vuelta es inmediata).
pub fn lanzar_bucle(e: Estado, cada: Duration) {
    tokio::spawn(async move {
        loop {
            let e2 = e.clone();
            let _ = tokio::task::spawn_blocking(move || revisar(&e2)).await;
            tokio::time::sleep(cada).await;
        }
    });
}

// ---------------------------------------------------------------- bajadas

/// Baja `url` a `destino` por un `.parte`, controla tamano y sha256 y recien ahi lo deja en su lugar.
fn bajar_archivo(
    url: &str,
    destino: &Path,
    bytes: Option<u64>,
    sha256: Option<&str>,
    p: &Progreso,
) -> Result<(), String> {
    let nombre = destino
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let parte = destino.with_file_name(format!("{nombre}.parte"));
    let r = (|| {
        if !crate::catalogo::url_permitida(url) {
            return Err("la dirección de bajada tiene que ser https://".to_string());
        }
        if let Some(d) = destino.parent() {
            std::fs::create_dir_all(d)
                .map_err(|x| format!("no se pudo crear {}: {x}", d.display()))?;
        }
        let ag: ureq::Agent = ureq::Agent::config_builder()
            .https_only(!crate::catalogo::es_loopback(url))
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .build()
            .into();
        let mut resp = ag
            .get(url)
            .call()
            .map_err(|x| format!("no se pudo bajar {url}: {x}"))?;
        let tope = bytes.map_or(MAX_INSTALADOR, |b| b + 1);
        let mut lector = resp.body_mut().with_config().limit(tope).reader();
        let mut f = std::fs::File::create(&parte)
            .map_err(|x| format!("no se pudo crear {}: {x}", parte.display()))?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut total = 0u64;
        loop {
            let n = lector
                .read(&mut buf)
                .map_err(|x| format!("se cortó la bajada: {x}"))?;
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n])
                .map_err(|x| format!("no se pudo escribir {}: {x}", parte.display()))?;
            total += n as u64;
            p.bajados.store(total, Ordering::Relaxed);
        }
        f.flush().map_err(|x| x.to_string())?;
        drop(f);
        if let Some(b) = bytes
            && total != b
        {
            return Err(format!(
                "tamaño distinto del esperado ({total} bytes, esperado {b})"
            ));
        }
        if let Some(sha) = sha256 {
            let real = dei_carga::sha256_archivo(&parte).map_err(|x| x.to_string())?;
            if !real.eq_ignore_ascii_case(sha) {
                return Err(format!(
                    "sha256 distinto del esperado ({real}, esperado {sha}): no se usa"
                ));
            }
        }
        std::fs::rename(&parte, destino)
            .map_err(|x| format!("no se pudo guardar {}: {x}", destino.display()))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&parte);
    }
    r
}

/// Nombre de archivo del instalador, sacado de la url (solo caracteres simples).
fn nombre_instalador(url: &str) -> String {
    let u = url.split(['?', '#']).next().unwrap_or("");
    let n = u.rsplit('/').next().unwrap_or("");
    if !n.is_empty()
        && !n.starts_with('.')
        && n.len() <= 120
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        n.into()
    } else {
        "coadd-actualizacion.bin".into()
    }
}

fn dir_actualizaciones(carpeta: &Path) -> PathBuf {
    carpeta.join("actualizaciones")
}

fn hay_version_nueva(r: &Remoto) -> bool {
    r.version != env!("CARGO_PKG_VERSION")
}

// ---------------------------------------------------------------- API

pub(super) fn rutas() -> Router<Estado> {
    Router::new()
        .route("/api/remoto", get(api_estado).post(api_fijar))
        .route("/api/remoto/revisar", post(api_revisar))
        .route("/api/remoto/actualizar", post(api_actualizar))
        .route("/api/remoto/abrir", post(api_abrir))
        .route("/api/modelo/bajar", post(api_bajar_modelo))
        .route("/api/modelo/bajada", get(api_bajada_modelo))
}

fn estado_json(e: &Interno) -> Value {
    let u = bloqueo(&e.remoto.ultimo);
    let r = u.remoto.as_ref();
    json!({
        "url": url_configurada(&e.carpeta),
        "url_por_variable": std::env::var(VARIABLE_URL).is_ok_and(|v| !v.trim().is_empty()),
        "version_app": env!("CARGO_PKG_VERSION"),
        "version_remota": r.map(|r| r.version.clone()),
        "hay_version_nueva": r.is_some_and(hay_version_nueva),
        "actualizar": r.is_some_and(|r| r.actualizar && hay_version_nueva(r)),
        "notas": r.map(|r| r.notas.clone()),
        "catalogo_remoto": !u.catalogo.is_empty(),
        "error": u.error,
        "bajado": u.bajado.as_ref().map(|p| p.display().to_string()),
        "descarga": e.remoto.actualizacion.json(),
    })
}

async fn api_estado(State(e): State<Estado>) -> Response {
    Json(estado_json(&e)).into_response()
}

#[derive(Deserialize)]
struct PedidoUrl {
    url: String,
}

async fn api_fijar(State(e): State<Estado>, Json(p): Json<PedidoUrl>) -> Response {
    let url = p.url.trim();
    if !url.is_empty() && !crate::catalogo::url_permitida(url) {
        return error(
            StatusCode::BAD_REQUEST,
            "la dirección tiene que empezar con https://",
        );
    }
    let r = std::fs::create_dir_all(&e.carpeta)
        .and_then(|()| std::fs::write(archivo_url(&e.carpeta), json!({ "url": url }).to_string()));
    match r {
        Ok(()) => Json(estado_json(&e)).into_response(),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

async fn api_revisar(State(e): State<Estado>) -> Response {
    let e2 = e.clone();
    match tokio::task::spawn_blocking(move || revisar(&e2)).await {
        Ok(Ok(())) => Json(estado_json(&e)).into_response(),
        Ok(Err(x)) => error(
            StatusCode::BAD_GATEWAY,
            format!("se ignoró lo que llegó: {x}"),
        ),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

async fn api_actualizar(State(e): State<Estado>) -> Response {
    let Some(r) = bloqueo(&e.remoto.ultimo)
        .remoto
        .clone()
        .filter(|r| r.actualizar && hay_version_nueva(r))
    else {
        return error(StatusCode::CONFLICT, "no hay una actualización para bajar");
    };
    // S1: sin huella no se baja nada (el instalador no se ejecuta, pero tampoco se baja sin verificar).
    if !r
        .sha256
        .as_ref()
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return error(StatusCode::CONFLICT, "el aviso no trae un sha256 válido");
    }
    if !crate::catalogo::url_permitida(&r.url) {
        return error(StatusCode::CONFLICT, "el enlace del aviso no es https");
    }
    if !e.remoto.actualizacion.empezar(r.bytes.unwrap_or(0)) {
        return Json(json!({ "ok": true })).into_response();
    }
    let destino = dir_actualizaciones(&e.carpeta).join(nombre_instalador(&r.url));
    std::thread::spawn(move || {
        let res = bajar_archivo(
            &r.url,
            &destino,
            r.bytes,
            r.sha256.as_deref(),
            &e.remoto.actualizacion,
        );
        if res.is_ok() {
            bloqueo(&e.remoto.ultimo).bajado = Some(destino);
        }
        e.remoto.actualizacion.terminar(res);
    });
    Json(json!({ "ok": true })).into_response()
}

/// Abre la carpeta de las actualizaciones bajadas (el usuario decide que hacer con el archivo).
async fn api_abrir(State(e): State<Estado>) -> Response {
    let dir = dir_actualizaciones(&e.carpeta);
    let _ = std::fs::create_dir_all(&dir);
    let orden = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    match std::process::Command::new(orden).arg(&dir).spawn() {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(x) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("no se pudo abrir la carpeta: {x}"),
        ),
    }
}

#[derive(Deserialize)]
struct PedidoModelo {
    id: String,
}

async fn api_bajar_modelo(State(e): State<Estado>, Json(p): Json<PedidoModelo>) -> Response {
    let Some(m) = e.catalogo().into_iter().find(|m| m.id == p.id) else {
        return error(StatusCode::BAD_REQUEST, "modelo desconocido");
    };
    let (Some(bytes), Some(sha)) = (m.bytes, m.sha256.clone()) else {
        return error(
            StatusCode::CONFLICT,
            "este modelo no trae huella (sha256): hay que ponerlo a mano",
        );
    };
    let destino = m.ruta_local(&e.carpeta);
    if destino.is_file() {
        return Json(json!({ "ok": true, "ya_estaba": true })).into_response();
    }
    if let Some(libre) = destino
        .parent()
        .map(|d| {
            let _ = std::fs::create_dir_all(d);
            d.to_path_buf()
        })
        .and_then(|d| crate::espacio::espacio_libre(&d))
        && libre < bytes + bytes / 20
    {
        return error(
            StatusCode::CONFLICT,
            format!(
                "no alcanza el disco: el modelo pesa {:.1} GB y quedan {:.1} GB libres",
                bytes as f64 / 1e9,
                libre as f64 / 1e9
            ),
        );
    }
    if !e.remoto.modelo.empezar(bytes) {
        return Json(json!({ "ok": true })).into_response();
    }
    *bloqueo(&e.remoto.modelo_id) = m.id.clone();
    std::thread::spawn(move || {
        let r = bajar_archivo(&m.url, &destino, Some(bytes), Some(&sha), &e.remoto.modelo);
        e.remoto.modelo.terminar(r);
    });
    Json(json!({ "ok": true })).into_response()
}

async fn api_bajada_modelo(State(e): State<Estado>) -> Response {
    let mut j = e.remoto.modelo.json();
    j["id"] = json!(*bloqueo(&e.remoto.modelo_id));
    Json(j).into_response()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn clave_de_prueba() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn doc() -> Value {
        json!({ "version": "9.9.9", "url": "https://x/s.zip", "actualizar": true, "notas": "n",
                "catalogo": [{ "id": "m", "nombre": "M", "url": "https://x/m.gguf", "bytes": 4,
                    "sha256": "a".repeat(64), "pcs_16gb": "2", "toks_estimado": "5",
                    "nota": "", "licencia": "MIT" }] })
    }

    #[test]
    fn url_por_defecto_y_remoto_json_vacio_la_apaga() {
        if std::env::var(VARIABLE_URL).is_ok_and(|v| !v.trim().is_empty()) {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        assert_eq!(url_configurada(t.path()), URL_POR_DEFECTO);
        std::fs::write(archivo_url(t.path()), r#"{"url":""}"#).unwrap();
        assert_eq!(url_configurada(t.path()), "");
    }

    #[test]
    fn firma_valida_rota_y_ausente() {
        let k = clave_de_prueba();
        let pk = k.verifying_key();
        let firmado = firmar(&doc(), &k).unwrap();
        let r = verificar(&firmado.to_string(), &pk).unwrap();
        assert_eq!((r.version.as_str(), r.catalogo.len()), ("9.9.9", 1));
        assert!(r.relays.is_empty());
        // R1: `relays` va dentro de lo firmado.
        let mut con = doc();
        con["relays"] = json!([
            "/ip4/127.0.0.1/tcp/4001/p2p/12D3KooWD5dLnotw5yvVUSNgsBQ6kkDmdcbrudEiiJ3ziE2LBrpW"
        ]);
        let c = firmar(&con, &k).unwrap();
        assert_eq!(verificar(&c.to_string(), &pk).unwrap().relays.len(), 1);
        let mut manipulado = c.clone();
        manipulado["relays"] = json!([
            "/ip4/6.6.6.6/tcp/4001/p2p/12D3KooWD5dLnotw5yvVUSNgsBQ6kkDmdcbrudEiiJ3ziE2LBrpW"
        ]);
        assert!(verificar(&manipulado.to_string(), &pk).is_err());
        // el orden de las claves y los espacios no cambian la firma
        let pretty = serde_json::to_string_pretty(&firmado).unwrap();
        assert!(verificar(&pretty, &pk).is_ok());
        // cualquier cambio de contenido la rompe
        let mut roto = firmado.clone();
        roto["url"] = json!("http://malo/s.zip");
        assert_eq!(
            verificar(&roto.to_string(), &pk).unwrap_err(),
            "firma invalida"
        );
        let mut roto = firmado.clone();
        roto["catalogo"][0]["sha256"] = json!("b".repeat(64));
        assert!(verificar(&roto.to_string(), &pk).is_err());
        // sin firma, firma basura, firma de otra clave
        assert_eq!(verificar(&doc().to_string(), &pk).unwrap_err(), "sin firma");
        let mut basura = firmado.clone();
        basura["firma"] = json!("no-es-base64!");
        assert!(verificar(&basura.to_string(), &pk).is_err());
        let otra = SigningKey::from_bytes(&[8u8; 32]);
        let ajena = firmar(&doc(), &otra).unwrap();
        assert!(verificar(&ajena.to_string(), &pk).is_err());
        assert!(verificar("[1]", &pk).is_err());
    }

    #[test]
    fn la_clave_publica_del_programa_es_valida() {
        assert!(clave_publica().is_ok());
    }

    #[test]
    fn generar_y_firmar_por_archivo() {
        let d = tempfile::tempdir().unwrap();
        let (k, ent, sal) = (
            d.path().join("k.key"),
            d.path().join("e.json"),
            d.path().join("s.json"),
        );
        let publica = generar_clave(&k).unwrap();
        assert!(generar_clave(&k).is_err(), "no pisa una clave existente");
        std::fs::write(&ent, doc().to_string()).unwrap();
        firmar_archivo(&k, &ent, Some(&sal)).unwrap();
        let pk =
            VerifyingKey::from_bytes(&B64.decode(publica).unwrap().try_into().unwrap()).unwrap();
        assert!(verificar(&std::fs::read_to_string(&sal).unwrap(), &pk).is_ok());
    }

    /// La privada vive en `D:\dev\dei-resultados\claves`, nunca en el repo. Mira todo el arbol
    /// (salvo `.git`, `target` y `vendor`, que trae un `.key` de Keynote de llama.cpp): archivos `.key`/`.pem` o cualquier archivo chico con la marca.
    #[test]
    fn no_hay_claves_privadas_en_el_arbol() {
        fn recorrer(d: &Path, malos: &mut Vec<PathBuf>) {
            let Ok(it) = std::fs::read_dir(d) else { return };
            for x in it.flatten() {
                let p = x.path();
                let n = x.file_name().to_string_lossy().to_lowercase();
                if p.is_dir() {
                    if !matches!(n.as_str(), ".git" | "target" | "node_modules" | "vendor") {
                        recorrer(&p, malos);
                    }
                } else if n.ends_with(".key")
                    || n.ends_with(".pem")
                    || n.ends_with(".p12")
                    || (x.metadata().is_ok_and(|m| m.len() < 512)
                        && std::fs::read_to_string(&p)
                            .is_ok_and(|t| t.trim_start().starts_with(MARCA_PRIVADA)))
                {
                    malos.push(p);
                }
            }
        }
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut malos = Vec::new();
        recorrer(&raiz, &mut malos);
        assert!(malos.is_empty(), "clave privada en el arbol: {malos:?}");
    }

    #[test]
    fn nombre_del_instalador() {
        assert_eq!(
            nombre_instalador("https://h/d/Coadd-1.2.zip?x=1"),
            "Coadd-1.2.zip"
        );
        assert_eq!(nombre_instalador("https://h/"), "coadd-actualizacion.bin");
        assert_eq!(
            nombre_instalador("https://h/..%2Fx"),
            "coadd-actualizacion.bin"
        );
    }
}
