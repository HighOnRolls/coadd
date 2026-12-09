// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K5: API local de la UI nueva: catalogo de modelos, estado de la red del anfitrion
//! (`/api/red`), crear/detener el anfitrion, record del minijuego y muestras de tok/s.
//! No cambia el protocolo: lee el registro del coordinador y su `/health` en loopback.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{COLA_LOG, Estado, Interno, bloqueo, cola, error, leer_tope, memoria_proceso};
use crate::catalogo::{CATALOGO, buscar};

const ARCHIVO_RECORD: &str = "record-suma10.json";
const MAX_RECORD: u64 = 1_000_000;
const ARCHIVO_LOG_ANFITRION: &str = "dei-anfitrion.log";
const HORA: Duration = Duration::from_secs(3600);
/// Tope de muestras de tok/s guardadas (una por pedido): evita crecer sin limite.
const MAX_MUESTRAS: usize = 10_000;

pub(super) fn rutas() -> Router<Estado> {
    Router::new()
        .route("/api/catalogo", get(api_catalogo))
        .route("/api/red", get(api_red))
        .route("/api/red/crear", post(api_crear))
        .route("/api/red/detener", post(api_detener))
        .route("/api/record", get(api_record_leer).post(api_record_fijar))
        .route("/api/tok", post(api_tok))
}

// ---------------------------------------------------------------- catalogo

async fn api_catalogo(State(e): State<Estado>) -> Response {
    let filas: Vec<Value> = CATALOGO
        .iter()
        .map(|m| {
            let mut j = json!(m);
            j["local"] = json!(!m.archivo.is_empty() && m.ruta_local(&e.carpeta).is_file());
            j["ruta_local"] = json!(m.ruta_local(&e.carpeta).display().to_string());
            j
        })
        .collect();
    Json(filas).into_response()
}

// ---------------------------------------------------------------- estado de la red

/// Codigo de invitacion con el medio tapado (`dei1.abcd…wxyz`): se ve que existe sin mostrarlo entero.
pub(super) fn enmascarar(codigo: &str) -> String {
    let c: Vec<char> = codigo.chars().collect();
    if c.len() <= 16 {
        return "•".repeat(c.len());
    }
    let (ini, fin): (String, String) = (c[..8].iter().collect(), c[c.len() - 4..].iter().collect());
    format!("{ini}…••••••••…{fin}")
}

/// `(a, b)` de "... (capas a..=b)" o de "capas a..=b".
fn capas_de(texto: &str) -> Option<(u32, u32)> {
    let r = &texto[texto.rfind("capas ")? + 6..];
    let (a, b) = r.split_once("..=")?;
    let b: String = b.chars().take_while(char::is_ascii_digit).collect();
    Some((a.trim().parse().ok()?, b.parse().ok()?))
}

/// Ultimos 8 caracteres del peer (`.../p2p/<id>`), o el texto tal cual si no es una direccion.
fn nombre_corto(nodo: &str) -> String {
    let id = nodo
        .split_whitespace()
        .next()
        .and_then(|d| d.rsplit("/p2p/").next())
        .unwrap_or(nodo);
    let c: Vec<char> = id.chars().collect();
    c[c.len().saturating_sub(8)..].iter().collect()
}

/// Miembros segun `/health` (un elemento de `nodos`).
fn miembro_de_salud(n: &Value) -> Value {
    let nodo = n["nodo"].as_str().unwrap_or("");
    let via = if nodo.contains("p2p-circuit") {
        json!("relay")
    } else if nodo.starts_with('/') {
        json!("directo")
    } else {
        Value::Null
    };
    json!({
        "pc": nombre_corto(nodo),
        "capas": capas_de(nodo).map(|(a, b)| json!([a, b])),
        "estado": if n["ok"].as_bool() == Some(true) { "sirviendo" } else { "caido" },
        "via": via,
        "rtt_ms": n["rtt_ms"],
        "error": n["error"],
    })
}

/// Miembros segun el registro (antes de que el coordinador sirva): "preparando" o "listo".
fn miembros_del_log(log: &str) -> Vec<Value> {
    let lineas: Vec<&str> = log
        .rsplit_once("--- crear arrancado ---")
        .map_or(log, |(_, r)| r)
        .lines()
        .collect();
    lineas
        .iter()
        .filter(|l| l.starts_with("nodo ") && l.contains(": capas "))
        .filter_map(|l| {
            let peer = l.strip_prefix("nodo ")?.split(':').next()?;
            let listo = lineas
                .iter()
                .any(|x| x.starts_with(&format!("nodo {peer}: listo")));
            Some(json!({
                "pc": nombre_corto(peer),
                "capas": capas_de(l).map(|(a, b)| json!([a, b])),
                "estado": if listo { "listo" } else { "preparando" },
                "via": Value::Null, "rtt_ms": Value::Null, "error": Value::Null,
            }))
        })
        .collect()
}

/// `GET /health` del coordinador: `(codigo, cuerpo)`; `None` si no contesta.
fn salud_coordinador(puerto: u16) -> Option<(u16, Value)> {
    let ag: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .into();
    let mut r = ag
        .get(format!("http://127.0.0.1:{puerto}/health"))
        .call()
        .ok()?;
    let codigo = r.status().as_u16();
    let cuerpo = serde_json::from_str(&r.body_mut().read_to_string().ok()?).ok()?;
    Some((codigo, cuerpo))
}

/// Promedio de tok/s de la ultima hora y cuantas muestras lo forman (descarta las viejas).
fn tok_ultima_hora(e: &Interno) -> (Option<f64>, usize) {
    let mut m = bloqueo(&e.tok_red);
    m.retain(|(t, _)| t.elapsed() <= HORA);
    let n = m.len();
    (
        (n > 0).then(|| m.iter().map(|(_, v)| v).sum::<f64>() / n as f64),
        n,
    )
}

fn gb_de_capas(dir: &std::path::Path, capas: (u32, u32)) -> Option<f64> {
    let man = std::fs::read_to_string(dir.join(crate::crear::ARCHIVO_MANIFIESTO)).ok()?;
    let man = crate::manifiesto::Manifiesto::desde_texto(&man).ok()?;
    man.bloques
        .iter()
        .find(|b| (b.desde, b.hasta) == capas)
        .map(|b| b.bytes as f64 / 1e9)
}

fn red_json(e: &Interno) -> Value {
    let anfitrion_vivo = {
        let mut g = bloqueo(&e.anfitrion);
        match g.as_mut().map(std::process::Child::try_wait) {
            Some(Ok(None)) => g.as_ref().map(std::process::Child::id),
            Some(_) => {
                *g = None;
                None
            }
            None => None,
        }
    };
    let (tok_s, muestras) = tok_ultima_hora(e);
    let Some((nombre, invitacion, dir)) = crate::crear::red_creada(&e.carpeta) else {
        return json!({ "estado": "sin_red", "propia": anfitrion_vivo.is_some(),
                       "tok_s": tok_s, "muestras": muestras });
    };
    let log = cola(&dir.join(crate::automatico::ARCHIVO_ESTADO), COLA_LOG);
    let (presentados, asignados, listos) = crate::crear::contar_estado(&log);
    let esperando = crate::crear::esperando_nodos(&log);
    let puerto_api = std::fs::read_to_string(dir.join(crate::crear::ARCHIVO_PUERTO_API))
        .ok()
        .and_then(|t| t.trim().parse::<u16>().ok())
        .unwrap_or(8080);
    let salud = salud_coordinador(puerto_api);
    let (estado, mut miembros) = match &salud {
        Some((200, c)) if c["estado"] == "ok" => {
            ("lista", c["nodos"].as_array().cloned().unwrap_or_default())
        }
        Some((_, c)) if c["estado"] == "calentando" => ("calentando", vec![]),
        Some((_, c)) if c["estado"] == "degradado" => (
            "degradada",
            c["nodos"].as_array().cloned().unwrap_or_default(),
        ),
        _ if presentados == 0 || esperando.is_some() => ("esperando", vec![]),
        _ => ("preparando", vec![]),
    };
    let hay_salud = !miembros.is_empty();
    miembros = if hay_salud {
        miembros.iter().map(miembro_de_salud).collect()
    } else {
        miembros_del_log(&log)
    };
    for m in &mut miembros {
        let capas = m["capas"].as_array().and_then(|c| {
            Some((
                u32::try_from(c.first()?.as_u64()?).ok()?,
                u32::try_from(c.get(1)?.as_u64()?).ok()?,
            ))
        });
        m["gb"] = json!(capas.and_then(|c| gb_de_capas(&dir, c)));
    }
    // El bloque del anfitrion es el que no tiene ningun miembro: de la capa 0 a la anterior a la primera ajena.
    let propias = miembros
        .iter()
        .filter_map(|m| m["capas"][0].as_u64())
        .min()
        .and_then(|d| u32::try_from(d).ok())
        .and_then(|d| d.checked_sub(1))
        .map(|h| (0u32, h));
    let paso = match estado {
        "esperando" => 1,
        "preparando" => 2,
        "calentando" => 3,
        _ => 4,
    };
    json!({
        "estado": estado,
        "propia": anfitrion_vivo.is_some(),
        "nombre": nombre,
        "invitacion": invitacion,
        "invitacion_oculta": enmascarar(&invitacion),
        "presentados": presentados, "asignados": asignados, "listos": listos,
        "esperando": esperando,
        "miembros": miembros,
        "tok_s": tok_s,
        "muestras": muestras,
        "tu_parte": {
            "paso": paso,
            "capas": propias.map(|(a, b)| json!([a, b])),
            "gb": propias.and_then(|c| gb_de_capas(&dir, c)),
            "memoria_gb": anfitrion_vivo.and_then(memoria_proceso).map(|b| b as f64 / 1e9),
        },
    })
}

async fn api_red(State(e): State<Estado>) -> Response {
    match tokio::task::spawn_blocking(move || red_json(&e)).await {
        Ok(j) => Json(j).into_response(),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

// ---------------------------------------------------------------- crear / detener

#[derive(Deserialize)]
struct PedidoCrear {
    modelo: String,
    #[serde(default)]
    nombre: Option<String>,
    /// `host:puerto` publico del relay propio (sin esto `dei red crear` detecta la IP publica).
    #[serde(default)]
    relay_publico: Option<String>,
    #[serde(default)]
    puerto_api: Option<u16>,
    #[serde(default)]
    puerto_directo: Option<u16>,
    #[serde(default)]
    puerto_relay: Option<u16>,
    #[serde(default)]
    nodos: Option<u32>,
}

fn nombre_red_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 40
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Argumentos de `dei red crear` para este pedido (puro: se prueba sin lanzar nada).
fn args_crear(
    carpeta: &std::path::Path,
    tope: Option<f64>,
    p: &PedidoCrear,
    ruta: &std::path::Path,
    url: &str,
) -> Vec<String> {
    let mut v: Vec<String> = vec![
        "red".into(),
        "crear".into(),
        "--modelo".into(),
        ruta.display().to_string(),
        "--url-modelo".into(),
        url.into(),
        "--nombre".into(),
        p.nombre.clone().unwrap_or_else(|| "suma".into()),
        "--carpeta".into(),
        carpeta.display().to_string(),
    ];
    let mut opcion = |k: &str, x: Option<String>| {
        if let Some(x) = x {
            v.extend([k.into(), x]);
        }
    };
    opcion("--relay-publico", p.relay_publico.clone());
    opcion("--puerto-api", p.puerto_api.map(|x| x.to_string()));
    opcion("--puerto-directo", p.puerto_directo.map(|x| x.to_string()));
    opcion("--puerto-relay", p.puerto_relay.map(|x| x.to_string()));
    opcion("--nodos", p.nodos.map(|x| x.to_string()));
    opcion("--tope-ram-gb", tope.map(|g| g.to_string()));
    v
}

async fn api_crear(State(e): State<Estado>, Json(p): Json<PedidoCrear>) -> Response {
    let Some(m) = buscar(&p.modelo) else {
        return error(StatusCode::BAD_REQUEST, "modelo desconocido");
    };
    if !m.disponible {
        return error(
            StatusCode::CONFLICT,
            format!(
                "{} todavía no corre repartido en Suma (próximamente)",
                m.nombre
            ),
        );
    }
    if p.nombre.as_deref().is_some_and(|n| !nombre_red_valido(n)) {
        return error(
            StatusCode::BAD_REQUEST,
            "el nombre de la red solo puede tener letras, números, guion y guion bajo (hasta 40)",
        );
    }
    if bloqueo(&e.anfitrion)
        .as_mut()
        .is_some_and(|h| matches!(h.try_wait(), Ok(None)))
        || super::pid_vivo(&e).is_some()
    {
        return error(
            StatusCode::CONFLICT,
            "ya hay una red o un nodo corriendo en esta PC: detenela antes de crear otra",
        );
    }
    let ruta = m.ruta_local(&e.carpeta);
    if !ruta.is_file() || m.url.is_empty() {
        // shortcut: no se baja el GGUF desde la app (sin sha256 en el catalogo no se puede verificar); se pide a mano.
        return error(
            StatusCode::CONFLICT,
            format!(
                "Falta el archivo del modelo: ponelo en {}{}",
                ruta.display(),
                if m.url.is_empty() {
                    String::new()
                } else {
                    format!(" (bajalo de {})", m.url)
                }
            ),
        );
    }
    let args = args_crear(&e.carpeta, leer_tope(&e.carpeta), &p, &ruta, m.url);
    let hijo = (|| -> Result<std::process::Child, String> {
        std::fs::create_dir_all(&e.carpeta).map_err(|x| x.to_string())?;
        let log = std::fs::File::create(e.carpeta.join(ARCHIVO_LOG_ANFITRION))
            .map_err(|x| x.to_string())?;
        let mut c = Command::new(&e.exe);
        c.args(&args)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(|x| x.to_string())?)
            .stderr(log);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, super::SIN_VENTANA);
        c.spawn()
            .map_err(|x| format!("no se pudo lanzar el anfitrión: {x}"))
    })();
    match hijo {
        Ok(h) => {
            *bloqueo(&e.anfitrion) = Some(h);
            Json(json!({ "ok": true })).into_response()
        }
        Err(m) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

async fn api_detener(State(e): State<Estado>) -> Response {
    let Some(mut h) = bloqueo(&e.anfitrion).take() else {
        return error(
            StatusCode::CONFLICT,
            "no hay una red lanzada desde esta app (si la lanzaste por consola, cerrala ahí)",
        );
    };
    let _ = h.kill();
    let _ = h.wait();
    Json(json!({ "ok": true })).into_response()
}

// ---------------------------------------------------------------- record y tok/s

fn leer_record(carpeta: &std::path::Path) -> u64 {
    std::fs::read_to_string(carpeta.join(ARCHIVO_RECORD))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|j| j["record"].as_u64())
        .unwrap_or(0)
        .min(MAX_RECORD)
}

async fn api_record_leer(State(e): State<Estado>) -> Response {
    Json(json!({ "record": leer_record(&e.carpeta) })).into_response()
}

#[derive(Deserialize)]
struct PedidoRecord {
    puntos: u64,
}

/// Guarda `puntos` solo si superan el record guardado; devuelve el record vigente.
async fn api_record_fijar(State(e): State<Estado>, Json(p): Json<PedidoRecord>) -> Response {
    if p.puntos > MAX_RECORD {
        return error(StatusCode::BAD_REQUEST, "puntaje fuera de rango");
    }
    let actual = leer_record(&e.carpeta);
    if p.puntos <= actual {
        return Json(json!({ "record": actual, "nuevo": false })).into_response();
    }
    let guardado = std::fs::create_dir_all(&e.carpeta).and_then(|()| {
        std::fs::write(
            e.carpeta.join(ARCHIVO_RECORD),
            json!({ "record": p.puntos }).to_string(),
        )
    });
    match guardado {
        Ok(()) => Json(json!({ "record": p.puntos, "nuevo": true })).into_response(),
        Err(x) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("no se pudo guardar el récord: {x}"),
        ),
    }
}

#[derive(Deserialize)]
struct PedidoTok {
    tok_s: f64,
}

/// La pagina avisa la velocidad de cada respuesta que recibe de la red.
async fn api_tok(State(e): State<Estado>, Json(p): Json<PedidoTok>) -> Response {
    if !p.tok_s.is_finite() || p.tok_s <= 0.0 || p.tok_s > 10_000.0 {
        return error(StatusCode::BAD_REQUEST, "tok/s fuera de rango");
    }
    let mut m = bloqueo(&e.tok_red);
    m.push((Instant::now(), p.tok_s));
    if m.len() > MAX_MUESTRAS {
        m.remove(0);
    }
    Json(json!({ "ok": true })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enmascara_sin_mostrar_el_medio() {
        let c = format!("dei1.{}", "x".repeat(60));
        let m = enmascarar(&c);
        assert!(m.starts_with("dei1.xxx") && m.ends_with("xxxx") && m.len() < c.len());
        assert_eq!(enmascarar("corto"), "•••••");
    }

    #[test]
    fn capas_y_nombre_de_un_nodo() {
        let n = "/ip4/1.2.3.4/tcp/4001/p2p/12D3KooWAAAA/p2p-circuit/p2p/12D3KooWBBBBCCCC (capas 10..=20)";
        assert_eq!(capas_de(n), Some((10, 20)));
        assert_eq!(nombre_corto(n), "BBBBCCCC");
        assert_eq!(capas_de("sin capas"), None);
        let m = miembro_de_salud(&json!({"nodo": n, "ok": true, "rtt_ms": 12.5}));
        assert_eq!(
            (m["via"].as_str(), m["estado"].as_str()),
            (Some("relay"), Some("sirviendo"))
        );
    }

    #[test]
    fn args_de_crear_llevan_solo_lo_pedido() {
        let p = PedidoCrear {
            modelo: "x".into(),
            nombre: None,
            relay_publico: Some("casa.example.org:4001".into()),
            puerto_api: Some(8166),
            puerto_directo: None,
            puerto_relay: None,
            nodos: Some(2),
        };
        let v = args_crear(
            std::path::Path::new("datos"),
            Some(9.5),
            &p,
            std::path::Path::new("m.gguf"),
            "http://u/m.gguf",
        );
        assert_eq!(&v[..2], ["red", "crear"]);
        let tiene = |k: &str, x: &str| v.windows(2).any(|w| w[0] == k && w[1] == x);
        assert!(tiene("--nombre", "suma") && tiene("--relay-publico", "casa.example.org:4001"));
        assert!(
            tiene("--puerto-api", "8166") && tiene("--nodos", "2") && tiene("--tope-ram-gb", "9.5")
        );
        assert!(
            !v.iter()
                .any(|a| a == "--puerto-directo" || a == "--puerto-relay")
        );
        assert!(
            nombre_red_valido("mi-red_2") && !nombre_red_valido("../x") && !nombre_red_valido("")
        );
    }

    #[test]
    fn miembros_del_log_distingue_preparando_de_listo() {
        let log = "--- crear arrancado ---\nnodo A presentado (1 de ?)\nnodo A: capas 4..=9\nnodo B: capas 10..=15\nnodo A: listo con las capas 4..=9 (sha256 x)\n";
        let v = miembros_del_log(log);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0]["estado"], "listo");
        assert_eq!(v[1]["estado"], "preparando");
    }
}
