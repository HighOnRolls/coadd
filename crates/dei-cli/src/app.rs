// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei app` (T3.7): pagina local en 127.0.0.1 para ver el estado, unirse con un codigo, fijar
//! el tope de RAM y leer el log. HTML embebido; la API JSON esta en docs/ARQUITECTURA.md.
//!
//! `unirme` corre como proceso hijo (`dei unirme`, la misma logica que en la consola) porque
//! el nodo no termina nunca; su salida va a `<carpeta>/dei-nodo.log` y el hijo muere con la app.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::invitacion::{Invitacion, carpeta_datos};

mod anfitrion;
mod apariencia;
mod freedoom;
mod recepcion;
mod red;
pub mod remoto;

const PAGINA: &str = include_str!("pagina.html");
const ARCHIVO_LOG: &str = "dei-nodo.log";
const ARCHIVO_TOPE: &str = "tope.json";
const ARCHIVO_AJUSTES: &str = "ajustes.json";
/// Donde `dei-app.exe` (sin consola) deja sus avisos (T3.8).
pub const ARCHIVO_LOG_APP: &str = "dei-app.log";
const NOMBRE_ACCESO: &str = "Coadd";
/// Nombre que se ve en pantalla (D1): la pagina trae `{{NOMBRE}}` y se reemplaza al servirla.
const NOMBRE_PANTALLA: &str = "Coadd";
/// `CREATE_NO_WINDOW`: el proceso hijo no abre ventana de consola.
#[cfg(windows)]
const SIN_VENTANA: u32 = 0x0800_0000;
const LINEAS_LOG: usize = 200;
/// Cuanto del final del log se lee. shortcut: un log mas largo pierde la linea "listo" vieja; rotar el log si molesta.
const COLA_LOG: u64 = 1 << 20;
const MINIMO_TOPE_GB: f64 = 2.0;
/// La reserva en el relay espera hasta 20 s (invitacion.rs); sobra margen para el arranque.
const ESPERA_UNIRME: Duration = Duration::from_secs(30);
const MARCA_CONECTADO: &str = "listo: esperando un bloque";
/// Linea que deja `automatico::una_vuelta` cuando el coordinador no necesita a este equipo (T3.13).
const CLAVE_INICIO: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ARCHIVO_ENCUESTA: &str = "encuesta.json";
const MARCA_RESERVA: &str = "el coordinador me dejo de reserva";

pub struct OpcionesApp {
    pub puerto: u16,
    pub carpeta: Option<PathBuf>,
    pub sin_navegador: bool,
}

/// `dei.exe` que lanza `unirme`: el propio ejecutable, o el `dei.exe` vecino si somos `dei-app.exe`.
fn exe_del_nodo(propio: PathBuf) -> PathBuf {
    let es_app = propio
        .file_stem()
        .is_some_and(|n| n.eq_ignore_ascii_case("dei-app"));
    match propio.parent() {
        Some(d) if es_app => d.join(format!("dei{}", std::env::consts::EXE_SUFFIX)),
        _ => propio,
    }
}

/// Aviso a stderr y a `<carpeta>/dei-app.log` (sin consola, el log es lo unico que queda).
pub fn avisar(carpeta: &Path, mensaje: &str) {
    eprintln!("{mensaje}");
    use std::io::Write;
    let _ = std::fs::create_dir_all(carpeta);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(carpeta.join(ARCHIVO_LOG_APP))
    {
        let _ = writeln!(f, "{mensaje}");
    }
}

pub struct Interno {
    carpeta: PathBuf,
    puerto: u16,
    /// S1: token de la sesion; `/api/*` exige `X-Coadd-Token` en todo lo que cambia algo.
    token: String,
    exe: PathBuf,
    /// Ejecutable de esta app (al que apunta el acceso directo).
    exe_app: PathBuf,
    ofrecer_acceso: AtomicBool,
    ram_total_gb: Option<f64>,
    hijo: Mutex<Option<Child>>,
    /// `/api/salir` lo despierta: `ejecutar` deja de servir y termina.
    salir: tokio::sync::Notify,
    /// Clave de HKCU donde va "Iniciar con Windows" (las pruebas usan una propia).
    clave_inicio: String,
    /// Desde cuando el nodo tiene su bloque en su lugar (contador de aporte).
    desde_listo: Mutex<Option<Instant>>,
    /// El nodo lo lanzo la app sola al abrir (T3.16: `invitacion.json` ya estaba).
    reconectado_solo: AtomicBool,
    /// Por que no se pudo lanzar el nodo (si fallo el lanzamiento mismo).
    error_lanzar: Mutex<Option<String>>,
    /// T3.17: conexion con el coordinador para usar el modelo (API local `/v1/*` y la pagina).
    cliente: Arc<crate::usuario::Cliente>,
    /// K4: modelo chico local (se baja primero) y conversaciones guardadas en esta PC.
    recepcionista: Arc<crate::recepcionista::Recepcionista>,
    conversaciones: Arc<crate::conversaciones::Almacen>,
    /// K6: conversaciones que se movieron de `Documentos\Coadd` a la carpeta de datos al arrancar.
    migradas: AtomicUsize,
    /// K5: `dei red crear` lanzado desde la pagina (se mata solo por este hijo).
    anfitrion: Mutex<Option<Child>>,
    /// K5: tok/s de las respuestas que esta PC recibio de la red (ultima hora).
    tok_red: Mutex<Vec<(Instant, f64)>>,
    /// K7: bajada del modulo opcional Freedoom.
    freedoom: freedoom::Bajada,
    /// K8: JSON remoto firmado (aviso de version y catalogo de modelos).
    remoto: remoto::Cliente,
}

type Estado = Arc<Interno>;

impl Interno {
    /// Catalogo vigente: el remoto firmado si hay, si no el embebido.
    fn catalogo(&self) -> Vec<crate::catalogo::Modelo> {
        self.remoto.catalogo()
    }
}

fn bloqueo<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn error(codigo: StatusCode, mensaje: impl Into<String>) -> Response {
    (codigo, Json(json!({ "error": mensaje.into() }))).into_response()
}

// ---------------------------------------------------------------- tope de RAM

/// Tope por defecto: 60 % de la RAM total, minimo 2 GB.
fn tope_por_defecto(ram_total_gb: Option<f64>) -> f64 {
    ram_total_gb.map_or(MINIMO_TOPE_GB, |t| (t * 0.6).max(MINIMO_TOPE_GB))
}

/// Tope guardado en `<carpeta>/tope.json`, si hay.
pub fn leer_tope(carpeta: &Path) -> Option<f64> {
    let t = std::fs::read_to_string(carpeta.join(ARCHIVO_TOPE)).ok()?;
    let g = serde_json::from_str::<Value>(&t).ok()?["tope_ram_gb"].as_f64()?;
    (g.is_finite() && g > 0.0).then_some(g)
}

/// T3.5c: unico lugar que decide el tope de RAM. Prioridad: opcion explicita > `tope.json` >
/// invitacion > sin tope. Devuelve el valor y su fuente; lo escrito en el log sale de aqui.
pub fn resolver_tope(
    explicito: Option<f64>,
    archivo: Option<f64>,
    invitacion: Option<f64>,
) -> Option<(f64, &'static str)> {
    explicito
        .map(|g| (g, "opcion"))
        .or(archivo.map(|g| (g, "tope.json")))
        .or(invitacion.map(|g| (g, "invitacion")))
}

/// Resuelve el tope con `tope.json` de `carpeta` y lo deja escrito en el log.
pub fn tope_con_log(explicito: Option<f64>, carpeta: &Path) -> Option<f64> {
    let r = resolver_tope(explicito, leer_tope(carpeta), None);
    if let Some((g, fuente)) = r {
        eprintln!("tope de RAM: {g} GB ({fuente})");
    }
    r.map(|(g, _)| g)
}

fn guardar_tope(carpeta: &Path, gb: f64) -> Result<(), String> {
    std::fs::create_dir_all(carpeta).map_err(|e| format!("{}: {e}", carpeta.display()))?;
    std::fs::write(
        carpeta.join(ARCHIVO_TOPE),
        json!({ "tope_ram_gb": gb }).to_string(),
    )
    .map_err(|e| format!("no se pudo guardar el tope: {e}"))
}

// ---------------------------------------------------------------- log y proceso hijo

/// Final del archivo como texto (hasta `max` bytes); vacio si no existe.
fn cola(ruta: &Path, max: u64) -> String {
    let Ok(mut f) = std::fs::File::open(ruta) else {
        return String::new();
    };
    let largo = f.metadata().map_or(0, |m| m.len());
    if f.seek(SeekFrom::Start(largo.saturating_sub(max))).is_err() {
        return String::new();
    }
    let mut b = Vec::new();
    let _ = f.read_to_end(&mut b);
    String::from_utf8_lossy(&b).into_owned()
}

/// Ultimas `n` lineas.
fn ultimas(texto: &str, n: usize) -> Vec<&str> {
    let l: Vec<&str> = texto.lines().collect();
    l[l.len().saturating_sub(n)..].to_vec()
}

/// `(desde, hasta)` de la ultima linea "listo: bloque D..=H en su lugar".
fn bloque_del_log(texto: &str) -> Option<(u32, u32)> {
    texto.lines().rev().find_map(|l| {
        let r = l.trim().strip_prefix("listo: bloque ")?;
        let (d, h) = r.split_once("..=")?;
        let h = h.split_whitespace().next()?;
        Some((d.parse().ok()?, h.parse().ok()?))
    })
}

/// Memoria residente de un proceso, en bytes.
fn memoria_proceso(pid: u32) -> Option<u64> {
    #[cfg(windows)]
    {
        dei_ggml::sistema_windows::memoria_de_proceso(pid)
    }
    #[cfg(not(windows))]
    {
        // shortcut: asume paginas de 4 KiB.
        let t = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
        t.split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
            .map(|p| p * 4096)
    }
}

/// Pid del hijo si sigue vivo; si termino lo recoge y devuelve `None`.
fn pid_vivo(e: &Interno) -> Option<u32> {
    let mut g = bloqueo(&e.hijo);
    match g.as_mut()?.try_wait() {
        Ok(None) => g.as_ref().map(Child::id),
        _ => {
            *g = None;
            None
        }
    }
}

/// Paso del progreso en palabras llanas (T3.16): 1 conectando, 2 bajando, 3 preparando, 4 listo.
/// El log es el de este lanzamiento (`lanzar_nodo` lo trunca), asi que las marcas son actuales.
fn paso_del_log(log: &str, conectado: bool) -> u8 {
    if bloque_del_log(log).is_some() {
        4
    } else if log.contains("bytes bajados en") || log.contains("no se baja nada") {
        3
    } else if conectado {
        2
    } else {
        1
    }
}

/// Ultima linea sin sangria del log: el motivo con que murio el nodo.
fn motivo_del_log(texto: &str) -> String {
    texto
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.starts_with(' '))
        .unwrap_or("el nodo termino sin decir por que")
        .chars()
        .take(300)
        .collect()
}

/// Codigo `dei1.` armado con lo que `dei unirme` dejo en la carpeta (`invitacion.json` + `red.psk`).
/// `Ok(None)` si nunca se unio; `Err` si los archivos estan rotos.
fn invitacion_guardada(carpeta: &Path) -> Result<Option<String>, String> {
    let Ok(t) = std::fs::read_to_string(carpeta.join("invitacion.json")) else {
        return Ok(None);
    };
    let mut j: Value =
        serde_json::from_str(&t).map_err(|e| format!("invitacion.json roto: {e}"))?;
    let psk = std::fs::read_to_string(carpeta.join("red.psk"))
        .map_err(|e| format!("falta red.psk: {e}"))?;
    let clave = psk
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string();
    j["v"] = json!(1);
    j["clave_red"] = json!(clave);
    let inv: Invitacion =
        serde_json::from_value(j).map_err(|e| format!("invitacion.json incompleto: {e}"))?;
    inv.codificar().map(Some)
}

/// Lanza `dei unirme` como hijo y deja su salida en `dei-nodo.log` (se trunca en cada lanzamiento).
fn lanzar_nodo(e: &Interno, codigo: &str) -> Result<Child, String> {
    std::fs::create_dir_all(&e.carpeta).map_err(|x| x.to_string())?;
    let log = std::fs::File::create(e.carpeta.join(ARCHIVO_LOG)).map_err(|x| x.to_string())?;
    let tope = leer_tope(&e.carpeta).unwrap_or_else(|| tope_por_defecto(e.ram_total_gb));
    let mut c = Command::new(&e.exe);
    c.args(["unirme", codigo.trim(), "--carpeta"])
        .arg(&e.carpeta)
        .args(["--tope-ram-gb", &tope.to_string()])
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|x| x.to_string())?)
        .stderr(log);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, SIN_VENTANA);
    c.spawn()
        .map_err(|x| format!("no se pudo lanzar el nodo: {x}"))
}

/// T3.16: si la carpeta ya tiene `invitacion.json`, vuelve a unirse sin esperar nada de nadie.
/// `Ok(true)` si lanzo el nodo; no espera a que conecte (la pagina muestra el progreso).
fn reconectar(e: &Interno) -> Result<bool, String> {
    if pid_vivo(e).is_some() {
        return Ok(false);
    }
    let Some(codigo) = invitacion_guardada(&e.carpeta)? else {
        return Ok(false);
    };
    let h = lanzar_nodo(e, &codigo)?;
    *bloqueo(&e.hijo) = Some(h);
    e.reconectado_solo.store(true, Ordering::Relaxed);
    Ok(true)
}

// ---------------------------------------------------------------- API

/// La pagina con la apariencia guardada ya puesta (sin parpadeo del tema claro al abrir).
/// CSP de la pagina (S1): todo es del mismo origen; el unico script es el inline de la pagina
/// (shortcut: `unsafe-inline` en vez de nonce; la pagina no inserta HTML de fuera, sin innerHTML).
const CSP: &str = "default-src 'none'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

async fn pagina(State(e): State<Estado>) -> Response {
    let ap = serde_json::to_string(&leer_ajustes(&e.carpeta).apariencia)
        .unwrap_or_else(|_| "null".into())
        .replace("</", r"<\/");
    let cuerpo = PAGINA
        .replace("/*__AP__*/null", &ap)
        .replace("/*__TOKEN__*/", &e.token)
        .replace("{{NOMBRE}}", NOMBRE_PANTALLA);
    (
        [
            (header::CONTENT_SECURITY_POLICY, CSP),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Html(cuerpo),
    )
        .into_response()
}

fn estado_json(e: &Interno) -> Value {
    let pid = pid_vivo(e);
    let log = cola(&e.carpeta.join(ARCHIVO_LOG), COLA_LOG);
    let conectado = pid.is_some() && log.contains(MARCA_CONECTADO);
    let bloque = pid
        .and_then(|_| bloque_del_log(&log))
        .map(|(desde, hasta)| {
            let gb = std::fs::read_to_string(e.carpeta.join("manifiesto.toml"))
                .ok()
                .and_then(|t| crate::manifiesto::Manifiesto::desde_texto(&t).ok())
                .and_then(|m| {
                    m.bloques
                        .iter()
                        .find(|b| (b.desde, b.hasta) == (desde, hasta))
                        .map(|b| b.bytes as f64 / 1e9)
                });
            json!({ "desde": desde, "hasta": hasta, "gb": gb })
        });
    let tope = leer_tope(&e.carpeta).unwrap_or_else(|| tope_por_defecto(e.ram_total_gb));
    // T3.12: si en esta carpeta de datos hay una red creada, la pagina muestra "anfitrion".
    let anfitrion = crate::crear::red_creada(&e.carpeta).map(|(nombre, invitacion, dir)| {
        let log = cola(&dir.join(crate::automatico::ARCHIVO_ESTADO), COLA_LOG);
        let (presentados, asignados, listos) = crate::crear::contar_estado(&log);
        json!({ "red": nombre, "invitacion": invitacion,
                "presentados": presentados, "asignados": asignados, "listos": listos,
                "esperando": crate::crear::esperando_nodos(&log) })
    });
    // T3.13: GB bajados / GB totales del bloque mientras se baja.
    let bajados = pid.map_or(0, |_| crate::espacio::bajado_en_curso(&e.carpeta));
    let bajada = (bajados > 0).then(|| {
        json!({ "bajados_gb": bajados as f64 / 1e9,
                "total_gb": bloque.as_ref().and_then(|b| b["gb"].as_f64()) })
    });
    // T3.16: progreso en 4 pasos, motivo de una caida y contador de aporte.
    let paso = if pid.is_some() {
        paso_del_log(&log, conectado)
    } else {
        0
    };
    let aporte_s = {
        let mut d = bloqueo(&e.desde_listo);
        if paso == 4 {
            Some(d.get_or_insert_with(Instant::now).elapsed().as_secs())
        } else {
            *d = None;
            None
        }
    };
    let unido = e.carpeta.join("invitacion.json").is_file();
    let fallo = bloqueo(&e.error_lanzar).clone().or_else(|| {
        let t = cola(&e.carpeta.join(ARCHIVO_LOG), COLA_LOG);
        (pid.is_none() && unido && !t.trim().is_empty()).then(|| motivo_del_log(&t))
    });
    let encuesta_pendiente = paso == 4 && !e.carpeta.join(ARCHIVO_ENCUESTA).exists();
    json!({
        "paso": paso,
        "asignado": log.contains("asignacion: capas"),
        "fallo": fallo,
        "reconectado_solo": e.reconectado_solo.load(Ordering::Relaxed),
        "aporte_s": aporte_s,
        "encuesta_pendiente": encuesta_pendiente,
        "bajada": bajada,
        "en_reserva": pid.is_some() && log.contains(MARCA_RESERVA),
        "anfitrion": anfitrion,
        "rol": if pid.is_some() { "nodo" } else { "usuario" },
        "unido": unido,
        "conectado": conectado,
        "bloque": bloque,
        // Esta app no coordina: no hay "ultimo pedido" que medir.
        "tok_s": Value::Null,
        "memoria_gb": pid.and_then(memoria_proceso).map(|b| b as f64 / 1e9),
        "tope_gb": tope,
        "tope_guardado": leer_tope(&e.carpeta).is_some(),
        "ram_total_gb": e.ram_total_gb,
        "ruta_conversaciones": e.conversaciones.carpeta().display().to_string(),
        "conversaciones_migradas": e.migradas.load(Ordering::Relaxed),
        "anfitrion_chat": anfitrion::puerto_del_anfitrion(e).is_some(),
        "ofrecer_acceso": e.ofrecer_acceso.load(Ordering::Relaxed),
    })
}

async fn api_estado(State(e): State<Estado>) -> Response {
    match tokio::task::spawn_blocking(move || estado_json(&e)).await {
        Ok(j) => Json(j).into_response(),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

#[derive(Deserialize)]
struct PedidoUnirme {
    codigo: String,
}

/// Disco que puede necesitar el bloque con la invitacion `inv` y el libre en la carpeta de datos.
fn espacio_json(e: &Interno, inv: &Invitacion) -> Value {
    let man = std::fs::read_to_string(e.carpeta.join("manifiesto.toml"))
        .ok()
        .and_then(|t| crate::manifiesto::Manifiesto::desde_texto(&t).ok());
    let tope = leer_tope(&e.carpeta).unwrap_or_else(|| tope_por_defecto(e.ram_total_gb));
    let n = crate::espacio::bloque_peor_caso(inv.modelo.bytes, man.as_ref(), tope);
    // Lo ya bajado no hace falta bajarlo otra vez.
    let falta = n
        .bytes
        .saturating_sub(crate::espacio::ya_bajado(&e.carpeta));
    let libre = crate::espacio::espacio_libre(&e.carpeta);
    let alcanza = crate::espacio::alcanza(falta, libre);
    let aviso = (!alcanza).then(|| {
        format!(
            "No alcanza el disco: el bloque puede ocupar hasta {:.1} GB y hay {:.1} GB libres en {}. Liberá espacio o elegí otra carpeta antes de unirte.",
            falta as f64 / 1e9,
            libre.unwrap_or(0) as f64 / 1e9,
            e.carpeta.display()
        )
    });
    json!({ "necesario_gb": n.bytes as f64 / 1e9, "origen": n.origen,
            "libre_gb": libre.map(|l| l as f64 / 1e9), "alcanza": alcanza, "aviso": aviso })
}

async fn api_espacio(State(e): State<Estado>, Json(p): Json<PedidoUnirme>) -> Response {
    let inv = match Invitacion::decodificar(&p.codigo) {
        Ok(i) => i,
        Err(m) => return error(StatusCode::BAD_REQUEST, m),
    };
    match tokio::task::spawn_blocking(move || espacio_json(&e, &inv)).await {
        Ok(j) => Json(j).into_response(),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

/// Termina el nodo hijo y despues la app. El protocolo no tiene mensaje de despedida: el
/// coordinador se entera por la conexion cortada.
async fn api_salir(State(e): State<Estado>) -> Response {
    if let Some(mut h) = bloqueo(&e.hijo).take() {
        let _ = h.kill();
        let _ = h.wait();
    }
    if let Some(mut h) = bloqueo(&e.anfitrion).take() {
        let _ = h.kill();
        let _ = h.wait();
    }
    // Da tiempo a que la respuesta llegue a la pagina antes de cerrar el servidor.
    let e2 = e.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        e2.salir.notify_one();
    });
    Json(json!({ "ok": true })).into_response()
}

async fn api_unirme(State(e): State<Estado>, Json(p): Json<PedidoUnirme>) -> Response {
    // Codigo mal copiado: error claro sin tocar nada.
    let inv = match Invitacion::decodificar(&p.codigo) {
        Ok(i) => i,
        Err(m) => return error(StatusCode::BAD_REQUEST, m),
    };
    if pid_vivo(&e).is_some() {
        return error(
            StatusCode::CONFLICT,
            "ya hay un nodo corriendo en este equipo",
        );
    }
    // K4: la recepcionista se baja primero (si falla, se avisa en la pagina y no traba).
    if e.recepcionista.bloquea_unirme() {
        let pct = e.recepcionista.bajados() * 100 / crate::recepcionista::TAMANO;
        return error(
            StatusCode::CONFLICT,
            format!(
                "Todavía se está bajando la recepcionista ({pct} %). Cuando termine, volvé a apretar Unirme."
            ),
        );
    }
    // Antes de bajar nada: si el disco no alcanza, error claro.
    {
        let (e2, inv) = (e.clone(), inv);
        if let Ok(j) = tokio::task::spawn_blocking(move || espacio_json(&e2, &inv)).await
            && let Some(a) = j["aviso"].as_str()
        {
            return error(StatusCode::INSUFFICIENT_STORAGE, a);
        }
    }
    let ruta_log = e.carpeta.join(ARCHIVO_LOG);
    *bloqueo(&e.error_lanzar) = None;
    match lanzar_nodo(&e, &p.codigo) {
        Ok(h) => *bloqueo(&e.hijo) = Some(h),
        Err(m) => return error(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
    // Espera a que el hijo diga "listo" o muera: asi la pagina muestra el motivo real.
    let t0 = std::time::Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let texto = cola(&ruta_log, COLA_LOG);
        if pid_vivo(&e).is_none() {
            // El error de main puede seguir en lineas con sangria (" - ..."): vale la ultima sin sangria.
            return error(StatusCode::BAD_GATEWAY, motivo_del_log(&texto));
        }
        if texto.contains(MARCA_CONECTADO) {
            return Json(json!({ "ok": true })).into_response();
        }
        if t0.elapsed() > ESPERA_UNIRME {
            if let Some(mut h) = bloqueo(&e.hijo).take() {
                let _ = h.kill();
                let _ = h.wait();
            }
            return error(
                StatusCode::GATEWAY_TIMEOUT,
                format!("sin respuesta del relay en {} s", ESPERA_UNIRME.as_secs()),
            );
        }
    }
}

#[derive(Deserialize)]
struct PedidoTope {
    gb: f64,
}

async fn api_tope(State(e): State<Estado>, Json(p): Json<PedidoTope>) -> Response {
    let max = e.ram_total_gb;
    if !p.gb.is_finite() || p.gb < MINIMO_TOPE_GB || max.is_some_and(|m| p.gb > m) {
        return error(
            StatusCode::BAD_REQUEST,
            match max {
                Some(m) => format!("el tope tiene que estar entre {MINIMO_TOPE_GB} y {m:.1} GB"),
                None => format!("el tope tiene que ser de al menos {MINIMO_TOPE_GB} GB"),
            },
        );
    }
    if let Err(m) = guardar_tope(&e.carpeta, p.gb) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, m);
    }
    Json(json!({ "tope_gb": p.gb, "aviso": "Guardado: se aplica al proximo arranque del nodo." }))
        .into_response()
}

/// K3a: ajustes del chat de la pagina, en `<carpeta>/ajustes.json`. La red los acota a sus
/// propios topes y la pagina muestra cuales aplico.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Ajustes {
    /// Tokens de entrada (historial incluido).
    contexto_max: u32,
    /// Tokens de respuesta.
    max_tokens: u32,
    pensar: bool,
    /// K5: usar el resumen de la recepcionista cuando la conversacion no entra en el contexto.
    resumen: bool,
    /// K6: tema, colores, fuente e imagen de fondo (se cambia por `/api/apariencia`).
    apariencia: apariencia::Apariencia,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            contexto_max: 8192,
            max_tokens: 2048,
            pensar: false,
            resumen: true,
            apariencia: apariencia::Apariencia::default(),
        }
    }
}

const MIN_CONTEXTO: u32 = 256;
const MAX_AJUSTE: u32 = 1_000_000;

/// Ajustes guardados; si no hay archivo o esta roto, los de fabrica.
fn leer_ajustes(carpeta: &Path) -> Ajustes {
    let mut a: Ajustes = std::fs::read_to_string(carpeta.join(ARCHIVO_AJUSTES))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    // Un `ajustes.json` editado a mano con un tema o color invalido no rompe la pagina.
    if apariencia::validar(&a.apariencia).is_err() {
        a.apariencia = apariencia::Apariencia::default();
    }
    a
}

fn guardar_ajustes(carpeta: &Path, a: &Ajustes) -> Result<(), String> {
    std::fs::create_dir_all(carpeta)
        .and_then(|()| std::fs::write(carpeta.join(ARCHIVO_AJUSTES), json!(a).to_string()))
        .map_err(|x| format!("no se pudieron guardar los ajustes: {x}"))
}

async fn api_ajustes_leer(State(e): State<Estado>) -> Response {
    Json(leer_ajustes(&e.carpeta)).into_response()
}

async fn api_ajustes_fijar(State(e): State<Estado>, Json(mut a): Json<Ajustes>) -> Response {
    if !(MIN_CONTEXTO..=MAX_AJUSTE).contains(&a.contexto_max) {
        return error(
            StatusCode::BAD_REQUEST,
            format!(
                "el contexto máximo tiene que estar entre {MIN_CONTEXTO} y {MAX_AJUSTE} tokens"
            ),
        );
    }
    if !(1..=MAX_AJUSTE).contains(&a.max_tokens) {
        return error(
            StatusCode::BAD_REQUEST,
            format!("la respuesta máxima tiene que estar entre 1 y {MAX_AJUSTE} tokens"),
        );
    }
    // La apariencia tiene su propio endpoint: guardar los ajustes del chat no la pisa.
    a.apariencia = leer_ajustes(&e.carpeta).apariencia;
    match guardar_ajustes(&e.carpeta, &a) {
        Ok(()) => Json(a).into_response(),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x),
    }
}

async fn api_log(State(e): State<Estado>) -> Response {
    let t = cola(&e.carpeta.join(ARCHIVO_LOG), COLA_LOG);
    Json(json!({ "lineas": ultimas(&t, LINEAS_LOG) })).into_response()
}

async fn api_abrir_carpeta(State(e): State<Estado>) -> Response {
    let _ = std::fs::create_dir_all(&e.carpeta);
    let orden = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    match Command::new(orden).arg(&e.carpeta).spawn() {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(x) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("no se pudo abrir la carpeta: {x}"),
        ),
    }
}

// ---------------------------------------------------------------- acceso directo

/// Script de PowerShell que crea `<nombre>.lnk` en cada carpeta de `destinos` apuntando a `exe`.
/// Las rutas van entre comillas simples (se duplican las comillas simples internas).
fn script_acceso(exe: &Path, destinos: &[PathBuf], nombre: &str) -> String {
    let q = |t: &str| t.replace('\'', "''");
    let mut s =
        String::from("$ErrorActionPreference='Stop';$w=New-Object -ComObject WScript.Shell;");
    for d in destinos {
        let lnk = d.join(format!("{nombre}.lnk"));
        s += &format!(
            "$a=$w.CreateShortcut('{}');$a.TargetPath='{}';$a.WorkingDirectory='{}';$a.Save();",
            q(&lnk.to_string_lossy()),
            q(&exe.to_string_lossy()),
            q(&exe.parent().unwrap_or(Path::new(".")).to_string_lossy()),
        );
    }
    s
}

/// Escritorio y menu Inicio del usuario actual (`%USERPROFILE%\Desktop` puede estar redirigido a OneDrive:
/// se le pregunta a Windows).
fn carpetas_acceso() -> Result<Vec<PathBuf>, String> {
    let mut s = Command::new("powershell");
    s.args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg("[Environment]::GetFolderPath('Desktop');[Environment]::GetFolderPath('Programs')")
        .stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut s, SIN_VENTANA);
    let o = s
        .output()
        .map_err(|e| format!("no se pudo correr powershell: {e}"))?;
    let v: Vec<PathBuf> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect();
    if v.len() == 2 {
        Ok(v)
    } else {
        Err("no se encontro el Escritorio ni el menu Inicio".into())
    }
}

/// Crea "Coadd" apuntando a `exe` en `destinos` (o en el Escritorio y el menu Inicio si es `None`).
pub fn crear_acceso(exe: &Path, destinos: Option<&[PathBuf]>) -> Result<(), String> {
    let destinos = match destinos {
        Some(d) => d.to_vec(),
        None => carpetas_acceso()?,
    };
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(script_acceso(exe, &destinos, NOMBRE_ACCESO))
        .stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, SIN_VENTANA);
    let o = c
        .output()
        .map_err(|e| format!("no se pudo correr powershell: {e}"))?;
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "no se pudo crear el acceso directo: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

/// Hay un `Coadd.lnk` en el Escritorio o en el menu Inicio.
fn hay_acceso() -> bool {
    carpetas_acceso()
        .map(|v| {
            v.iter()
                .any(|d| d.join(format!("{NOMBRE_ACCESO}.lnk")).is_file())
        })
        .unwrap_or(true) // sin saber, no molestar con la oferta
}

async fn api_acceso_directo(State(e): State<Estado>) -> Response {
    let exe = e.exe_app.clone();
    match tokio::task::spawn_blocking(move || crear_acceso(&exe, None)).await {
        Ok(Ok(())) => {
            e.ofrecer_acceso.store(false, Ordering::Relaxed);
            Json(json!({ "ok": true })).into_response()
        }
        Ok(Err(m)) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

// ---------------------------------------------------------------- encuesta e inicio con Windows

#[derive(Deserialize)]
struct PedidoEncuesta {
    #[serde(default)]
    omitir: bool,
    #[serde(default)]
    que_es: String,
    #[serde(default)]
    que_hace: String,
    #[serde(default)]
    que_haria: String,
}

/// Guarda `<carpeta>/encuesta.json` una sola vez (`create_new`: la segunda vez falla). No se manda a ningun lado.
async fn api_encuesta(State(e): State<Estado>, Json(p): Json<PedidoEncuesta>) -> Response {
    use std::io::Write;
    let segundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let cuerpo = json!({
        "fecha": crate::bench::fecha_iso(segundos),
        "omitida": p.omitir,
        "preguntas": [
            { "pregunta": "¿Qué es este programa, en tus palabras?", "respuesta": p.que_es },
            { "pregunta": "¿Qué está haciendo tu computadora ahora?", "respuesta": p.que_hace },
            { "pregunta": "¿Qué tendrías que hacer mañana para seguir aportando?", "respuesta": p.que_haria },
        ],
    });
    let _ = std::fs::create_dir_all(&e.carpeta);
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(e.carpeta.join(ARCHIVO_ENCUESTA))
    {
        Ok(mut f) => match f.write_all(cuerpo.to_string().as_bytes()) {
            Ok(()) => Json(json!({ "ok": true })).into_response(),
            Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
        },
        Err(x) if x.kind() == std::io::ErrorKind::AlreadyExists => error(
            StatusCode::CONFLICT,
            "la encuesta ya se respondió o se salteó",
        ),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

/// `reg.exe` sin ventana. shortcut: lanza un proceso por llamada; pasar a la API de registro si molesta.
fn reg(args: &[&str]) -> Result<std::process::Output, String> {
    if !cfg!(windows) {
        return Err("Iniciar con Windows solo existe en Windows".into());
    }
    let mut c = Command::new("reg");
    c.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, SIN_VENTANA);
    c.output()
        .map_err(|x| format!("no se pudo correr reg: {x}"))
}

fn inicio_activo(clave: &str) -> bool {
    reg(&["query", &format!(r"HKCU\{clave}"), "/v", NOMBRE_ACCESO])
        .is_ok_and(|o| o.status.success())
}

/// Agrega o quita `dei-app.exe` del inicio. Arranca con `--sin-navegador`: al prender la PC no se
/// abre una pagina sola; el nodo se vuelve a unir solo y el acceso "Coadd" abre la pagina cuando se quiera.
fn fijar_inicio(e: &Interno, activo: bool) -> Result<(), String> {
    let k = format!(r"HKCU\{}", e.clave_inicio);
    let o = if activo {
        let orden = format!(
            "\"{}\" --carpeta \"{}\" --puerto {} --sin-navegador",
            // T4.1: dei-escritorio lanza `dei app` y avisa su propio exe para que el inicio lo abra a el.
            std::env::var_os("DEI_EXE_INICIO")
                .map_or_else(|| e.exe_app.clone(), PathBuf::from)
                .display(),
            e.carpeta.display(),
            e.puerto
        );
        reg(&[
            "add",
            &k,
            "/v",
            NOMBRE_ACCESO,
            "/t",
            "REG_SZ",
            "/d",
            &orden,
            "/f",
        ])?
    } else if inicio_activo(&e.clave_inicio) {
        reg(&["delete", &k, "/v", NOMBRE_ACCESO, "/f"])?
    } else {
        return Ok(());
    };
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "no se pudo cambiar el inicio con Windows: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

async fn api_inicio_leer(State(e): State<Estado>) -> Response {
    let activo = tokio::task::spawn_blocking(move || inicio_activo(&e.clave_inicio))
        .await
        .unwrap_or(false);
    Json(json!({ "activo": activo, "disponible": cfg!(windows) })).into_response()
}

#[derive(Deserialize)]
struct PedidoInicio {
    activo: bool,
}

async fn api_inicio_fijar(State(e): State<Estado>, Json(p): Json<PedidoInicio>) -> Response {
    match tokio::task::spawn_blocking(move || fijar_inicio(&e, p.activo)).await {
        Ok(Ok(())) => Json(json!({ "activo": p.activo })).into_response(),
        Ok(Err(m)) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

/// `Host` y `Origin` (si viene) son los de esta misma pagina.
fn es_propio(h: &axum::http::HeaderMap, puerto: u16) -> bool {
    let hosts = [format!("127.0.0.1:{puerto}"), format!("localhost:{puerto}")];
    let texto = |k| h.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let host_ok = texto(header::HOST).is_some_and(|x| hosts.contains(&x));
    let origen_ok =
        texto(header::ORIGIN).is_none_or(|o| hosts.iter().any(|x| o == format!("http://{x}")));
    host_ok && origen_ok
}

/// 256 bits del generador del sistema (ChaCha sembrado por el SO), en hexadecimal.
fn token_nuevo() -> String {
    let b: [u8; 32] = rand::random();
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// El pedido cambia algo de `/api/*` y por eso necesita el token (`/v1` es para clientes locales
/// sin pagina: lo cubren `Host` y `Origin`).
fn exige_token(req: &Request) -> bool {
    req.uri().path().starts_with("/api/")
        && !matches!(
            *req.method(),
            axum::http::Method::GET | axum::http::Method::HEAD
        )
}

/// Corta CSRF desde otras webs y DNS rebinding.
async fn solo_propio(State(e): State<Estado>, req: Request, next: Next) -> Response {
    if !es_propio(req.headers(), e.puerto) {
        return error(
            StatusCode::FORBIDDEN,
            "pedido rechazado: origen distinto de la pagina local",
        );
    }
    if exige_token(&req) {
        let ok = req
            .headers()
            .get("x-coadd-token")
            .is_some_and(|v| crate::api::iguales_ct(v.as_bytes(), e.token.as_bytes()));
        if !ok {
            return error(
                StatusCode::FORBIDDEN,
                "pedido rechazado: falta el token de sesion",
            );
        }
    }
    next.run(req).await
}

/// T3.17: la API compatible con OpenAI de este equipo; reenvia al coordinador de la red.
fn api_modelo(e: &Interno) -> Router {
    // El coordinador es quien serializa los pedidos y avisa "ya tenés un pedido en curso": el
    // semaforo local no limita (shortcut: 64 pedidos simultaneos de esta PC, mas no se esperan).
    let estado = crate::api::Estado {
        trabajos: crate::usuario::reenviador(e.cliente.clone()),
        libre: Arc::new(tokio::sync::Semaphore::new(64)),
        calentando: Arc::new(AtomicBool::new(false)),
        modelo: "dei".into(),
        salud: Arc::new(|| Box::pin(async { Vec::new() })),
    };
    crate::api::rutas(estado)
}

pub fn router(estado: Estado) -> Router {
    Router::new()
        .route("/", get(pagina))
        .route("/api/estado", get(api_estado))
        .route("/api/unirme", post(api_unirme))
        .route("/api/espacio", post(api_espacio))
        .route("/api/salir", post(api_salir))
        .route("/api/tope", post(api_tope))
        .route(
            "/api/ajustes",
            get(api_ajustes_leer).post(api_ajustes_fijar),
        )
        .route("/api/log", get(api_log))
        .merge(recepcion::rutas())
        .merge(red::rutas())
        .merge(apariencia::rutas())
        .merge(freedoom::rutas())
        .merge(remoto::rutas())
        .route("/api/abrir-carpeta", post(api_abrir_carpeta))
        .route("/api/acceso-directo", post(api_acceso_directo))
        .route("/api/encuesta", post(api_encuesta))
        .route("/api/inicio", get(api_inicio_leer).post(api_inicio_fijar))
        .with_state(estado.clone())
        .merge(
            api_modelo(&estado).layer(axum::middleware::from_fn_with_state(
                estado.clone(),
                anfitrion::desvio,
            )),
        )
        .layer(axum::middleware::from_fn_with_state(estado, solo_propio))
}

// ---------------------------------------------------------------- arranque

fn abrir_navegador(url: &str, carpeta: &Path) {
    let r = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/c", "start", "", url]);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, SIN_VENTANA);
        c.spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = r {
        avisar(
            carpeta,
            &format!("no se pudo abrir el navegador ({e}); abri {url} a mano"),
        );
    }
}

/// La pagina de `puerto` es la de esta app (una instancia ya corre ahi).
fn es_nuestra(puerto: u16) -> bool {
    ureq::get(format!("http://127.0.0.1:{puerto}/api/estado"))
        .call()
        .ok()
        .and_then(|mut r| r.body_mut().read_to_string().ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|j| j.get("tope_gb").is_some())
}

/// `dei app` / `dei-app.exe`: sirve la pagina hasta Ctrl-C. Una sola instancia: si el puerto ya
/// es de esta app, solo abre el navegador en esa pagina.
pub fn ejecutar(o: OpcionesApp) -> Result<(), String> {
    let carpeta = carpeta_datos(o.carpeta.as_deref())?;
    let ram_total_gb = crate::equipo::ram().0.map(|b| b as f64 / 1e9);
    let exe_app = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe_del_nodo(exe_app.clone());
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        // Solo loopback: la pagina no escucha en ninguna otra interfaz.
        let l = tokio::net::TcpListener::bind(("127.0.0.1", o.puerto))
            .await
            .map_err(|e| e.to_string());
        let l = match l {
            Ok(l) => l,
            Err(_) if es_nuestra(o.puerto) => {
                let url = format!("http://127.0.0.1:{}/", o.puerto);
                avisar(
                    &carpeta,
                    &format!("ya hay una instancia en {url}; solo abro el navegador"),
                );
                if !o.sin_navegador {
                    abrir_navegador(&url, &carpeta);
                }
                return Ok(());
            }
            Err(e) => return Err(format!("no se pudo abrir 127.0.0.1:{}: {e}", o.puerto)),
        };
        let ofrecer_acceso = cfg!(windows) && !hay_acceso();
        let estado = Arc::new(Interno {
            cliente: Arc::new(crate::usuario::Cliente::nuevo(carpeta.clone())),
            recepcionista: Arc::new(crate::recepcionista::Recepcionista::nueva(carpeta.clone())),
            conversaciones: Arc::new(crate::conversaciones::Almacen::nuevo(
                crate::conversaciones::carpeta_conversaciones(&carpeta),
            )),
            migradas: AtomicUsize::new(0),
            carpeta,
            puerto: o.puerto,
            token: token_nuevo(),
            exe,
            exe_app,
            ofrecer_acceso: AtomicBool::new(ofrecer_acceso),
            ram_total_gb,
            hijo: Mutex::new(None),
            salir: tokio::sync::Notify::new(),
            clave_inicio: CLAVE_INICIO.into(),
            desde_listo: Mutex::new(None),
            reconectado_solo: AtomicBool::new(false),
            error_lanzar: Mutex::new(None),
            anfitrion: Mutex::new(None),
            tok_red: Mutex::new(Vec::new()),
            freedoom: freedoom::Bajada::nueva(),
            remoto: remoto::Cliente::nuevo(remoto::clave_publica()?),
        });
        estado.recepcionista.arrancar();
        remoto::cargar_cache(&estado);
        remoto::lanzar_bucle(estado.clone(), remoto::CADA);
        // K6: las conversaciones de K4 (Documentos\Coadd) pasan solas a la carpeta de datos.
        if let Some(vieja) = crate::conversaciones::carpeta_antigua() {
            match estado.conversaciones.migrar_desde(&vieja) {
                Ok(0) => {}
                Ok(n) => {
                    estado.migradas.store(n, Ordering::Relaxed);
                    avisar(
                        &estado.carpeta,
                        &format!(
                            "moví {n} conversaciones de {} a {}",
                            vieja.display(),
                            estado.conversaciones.carpeta().display()
                        ),
                    );
                }
                Err(m) => avisar(
                    &estado.carpeta,
                    &format!("no pude migrar conversaciones: {m}"),
                ),
            }
        }
        match reconectar(&estado) {
            Ok(true) => avisar(
                &estado.carpeta,
                "invitacion.json encontrada: me vuelvo a unir a la red",
            ),
            Ok(false) => {}
            Err(m) => {
                avisar(
                    &estado.carpeta,
                    &format!("no pude volver a unirme solo: {m}"),
                );
                *bloqueo(&estado.error_lanzar) = Some(m);
            }
        }
        let url = format!("http://127.0.0.1:{}/", o.puerto);
        avisar(
            &estado.carpeta,
            &format!("pagina local en {url} (Ctrl-C para salir)"),
        );
        if !o.sin_navegador {
            abrir_navegador(&url, &estado.carpeta);
        }
        let servidor = axum::serve(l, router(estado.clone()));
        let r = tokio::select! {
            r = servidor.into_future() => r.map_err(|e| e.to_string()),
            _ = tokio::signal::ctrl_c() => Ok(()),
            _ = estado.salir.notified() => Ok(()),
        };
        for hijo in [&estado.hijo, &estado.anfitrion] {
            if let Some(mut h) = bloqueo(hijo).take() {
                let _ = h.kill();
                let _ = h.wait();
            }
        }
        r
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Levanta la app en un puerto libre con una carpeta temporal; devuelve la base de la URL.
    fn clave_de_prueba() -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[7u8; 32])
    }

    const TOKEN_PRUEBA: &str = "token-de-prueba";

    async fn levantar(carpeta: &Path, ram: Option<f64>) -> (String, u16) {
        let (base, puerto, _) = levantar_con_estado(carpeta, ram).await;
        (base, puerto)
    }

    async fn levantar_con_estado(carpeta: &Path, ram: Option<f64>) -> (String, u16, Estado) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let puerto = l.local_addr().unwrap().port();
        let e = Arc::new(Interno {
            cliente: Arc::new(crate::usuario::Cliente::nuevo(carpeta.to_path_buf())),
            recepcionista: {
                let r = crate::recepcionista::Recepcionista::nueva(carpeta.to_path_buf());
                r.marcar_lista(); // las pruebas no bajan el modelo
                Arc::new(r)
            },
            conversaciones: Arc::new(crate::conversaciones::Almacen::nuevo(
                carpeta.join("conversaciones"),
            )),
            migradas: AtomicUsize::new(0),
            carpeta: carpeta.to_path_buf(),
            puerto,
            token: TOKEN_PRUEBA.into(),
            exe: PathBuf::from("no-existe"),
            exe_app: PathBuf::from("no-existe"),
            ofrecer_acceso: AtomicBool::new(false),
            ram_total_gb: ram,
            hijo: Mutex::new(None),
            salir: tokio::sync::Notify::new(),
            clave_inicio: format!(r"Software\DEI-prueba-{}-{puerto}", std::process::id()),
            desde_listo: Mutex::new(None),
            reconectado_solo: AtomicBool::new(false),
            error_lanzar: Mutex::new(None),
            anfitrion: Mutex::new(None),
            tok_red: Mutex::new(Vec::new()),
            freedoom: freedoom::Bajada::nueva(),
            remoto: remoto::Cliente::nuevo(clave_de_prueba().verifying_key()),
        });
        let r = router(e.clone());
        tokio::spawn(async move { axum::serve(l, r).await });
        (format!("http://127.0.0.1:{puerto}"), puerto, e)
    }

    /// (codigo HTTP, cuerpo) de un pedido; `origen` opcional.
    async fn pedir(
        url: String,
        cuerpo: Option<Value>,
        origen: Option<&'static str>,
    ) -> (u16, String) {
        pedir_con(url, cuerpo, origen, Some(TOKEN_PRUEBA)).await
    }

    async fn pedir_con(
        url: String,
        cuerpo: Option<Value>,
        origen: Option<&'static str>,
        token: Option<&'static str>,
    ) -> (u16, String) {
        tokio::task::spawn_blocking(move || {
            let ag: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();
            // El 403 de `solo_propio` sale sin leer el cuerpo del POST y cierra la conexion: con
            // la PC cargada el cliente ve el reset (WSAECONNABORTED) antes que la respuesta. Se
            // reintenta ante un error de E/S; un 403 de verdad sigue llegando como 403.
            let mut intento = 0;
            let mut r = loop {
                let res = match &cuerpo {
                    Some(c) => {
                        let mut p = ag.post(&url);
                        if let Some(o) = origen {
                            p = p.header("Origin", o);
                        }
                        if let Some(k) = token {
                            p = p.header("X-Coadd-Token", k);
                        }
                        p.header("Content-Type", "application/json")
                            .send(c.to_string())
                    }
                    None => {
                        let mut g = ag.get(&url);
                        if let Some(o) = origen {
                            g = g.header("Origin", o);
                        }
                        g.call()
                    }
                };
                match res {
                    Err(ureq::Error::Io(_)) if intento < 5 => intento += 1,
                    otro => break otro.unwrap(),
                }
            };
            (r.status().as_u16(), r.body_mut().read_to_string().unwrap())
        })
        .await
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn estado_de_anfitrion() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let (_, t) = pedir(format!("{base}/api/estado"), None, None).await;
        assert!(serde_json::from_str::<Value>(&t).unwrap()["anfitrion"].is_null());
        let red = d.path().join("redes").join("mi-red");
        std::fs::create_dir_all(&red).unwrap();
        std::fs::write(
            red.join("invitacion.txt"),
            "dei1.abc
",
        )
        .unwrap();
        std::fs::write(
            red.join("estado-red.log"),
            "nodo A presentado (1 de ?)
nodo A: capas 4..=9
",
        )
        .unwrap();
        let (_, t) = pedir(format!("{base}/api/estado"), None, None).await;
        let a = &serde_json::from_str::<Value>(&t).unwrap()["anfitrion"];
        assert_eq!(a["red"], "mi-red");
        assert_eq!(a["invitacion"], "dei1.abc");
        assert_eq!(
            (
                a["presentados"].as_u64(),
                a["asignados"].as_u64(),
                a["listos"].as_u64()
            ),
            (Some(1), Some(1), Some(0))
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sin_token_o_con_origen_ajeno_se_rechaza() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let url = format!("{base}/api/tope");
        let c = Some(json!({"gb": 7.5}));
        // sin token, con token malo y con origen ajeno: 403 y no se guarda nada
        for (o, k) in [
            (None, None),
            (None, Some("otro")),
            (Some("http://malo.example"), Some(TOKEN_PRUEBA)),
        ] {
            let (cod, t) = pedir_con(url.clone(), c.clone(), o, k).await;
            assert_eq!(cod, 403, "{t}");
        }
        assert_eq!(leer_tope(d.path()), None);
        // con token y sin Origin (cliente local) pasa; la lectura no necesita token
        let (cod, _) = pedir_con(url, c, None, Some(TOKEN_PRUEBA)).await;
        assert_eq!(cod, 200);
        let (cod, _) = pedir_con(format!("{base}/api/estado"), None, None, None).await;
        assert_eq!(cod, 200);
        // la pagina lleva el token de la sesion y la CSP
        let (_, t) = pedir(format!("{base}/"), None, None).await;
        assert!(t.contains(&format!("window.__TOKEN = \"{TOKEN_PRUEBA}\"")));
    }

    /// S1: un aviso firmado pero mas viejo que el ultimo aceptado se descarta.
    #[tokio::test(flavor = "multi_thread")]
    async fn aviso_viejo_se_rechaza() {
        let k = clave_de_prueba();
        let doc = |emitido: u64| {
            remoto::firmar(
                &json!({ "version": "99.0.0", "url": "https://x/s.zip", "actualizar": false,
                    "emitido": emitido }),
                &k,
            )
            .unwrap()
            .to_string()
        };
        let (nuevo, viejo) = (doc(200), doc(100));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let srv = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let r = Router::new()
            .route("/n", get(move || async move { nuevo }))
            .route("/v", get(move || async move { viejo }));
        tokio::spawn(async move { axum::serve(l, r).await });
        let d = tempfile::tempdir().unwrap();
        let (base, _, e) = levantar_con_estado(d.path(), Some(16.0)).await;
        let revisar = |ruta: &'static str| {
            let (base, srv) = (base.clone(), srv.clone());
            async move {
                pedir(
                    format!("{base}/api/remoto"),
                    Some(json!({"url": format!("{srv}{ruta}")})),
                    None,
                )
                .await;
                pedir(format!("{base}/api/remoto/revisar"), Some(json!({})), None)
                    .await
                    .0
            }
        };
        assert_eq!(revisar("/n").await, 200);
        assert_eq!(revisar("/v").await, 502);
        assert_eq!(remoto::bloqueo_emitido(&e), 200);
        assert_eq!(revisar("/n").await, 200); // el mismo (no mas viejo) pasa
    }

    #[test]
    fn token_de_sesion_es_largo_y_distinto() {
        let (a, b) = (token_nuevo(), token_nuevo());
        assert!(a.len() == 64 && a != b);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn estado_inicial() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let (c, t) = pedir(format!("{base}/api/estado"), None, None).await;
        assert_eq!(c, 200, "{t}");
        let j: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(j["rol"], "usuario");
        assert_eq!(j["conectado"], false);
        assert!(j["bloque"].is_null() && j["tok_s"].is_null());
        assert!((j["tope_gb"].as_f64().unwrap() - 9.6).abs() < 1e-9);
        let (c, t) = pedir(format!("{base}/"), None, None).await;
        assert!(c == 200 && t.contains("<html lang=\"es\">"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tope_guardado_y_leido() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let (c, t) = pedir(format!("{base}/api/tope"), Some(json!({"gb": 7.5})), None).await;
        assert_eq!(c, 200, "{t}");
        assert_eq!(leer_tope(d.path()), Some(7.5));
        let (_, t) = pedir(format!("{base}/api/estado"), None, None).await;
        let j: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(j["tope_gb"], 7.5);
        // fuera de rango
        for gb in [1.0, 17.0] {
            let (c, _) = pedir(format!("{base}/api/tope"), Some(json!({"gb": gb})), None).await;
            assert_eq!(c, 400, "{gb}");
        }
        assert_eq!(leer_tope(d.path()), Some(7.5));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ajustes_de_fabrica_se_guardan_y_se_validan() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), None).await;
        let ruta = format!("{base}/api/ajustes");
        let (c, t) = pedir(ruta.clone(), None, None).await;
        let j: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(c, 200, "{t}");
        assert_eq!(
            (
                j["contexto_max"].as_u64(),
                j["max_tokens"].as_u64(),
                j["pensar"].as_bool()
            ),
            (Some(8192), Some(2048), Some(false))
        );
        let nuevo = json!({"contexto_max": 4096, "max_tokens": 100, "pensar": true});
        let (c, t) = pedir(ruta.clone(), Some(nuevo), None).await;
        assert_eq!(c, 200, "{t}");
        // Persisten: se leen del archivo, como tras reiniciar la app.
        assert_eq!(
            leer_ajustes(d.path()),
            Ajustes {
                contexto_max: 4096,
                max_tokens: 100,
                pensar: true,
                resumen: true,
                apariencia: apariencia::Apariencia::default(),
            }
        );
        for malo in [
            json!({"contexto_max": 10, "max_tokens": 100, "pensar": false}),
            json!({"contexto_max": 4096, "max_tokens": 0, "pensar": false}),
        ] {
            let (c, _) = pedir(ruta.clone(), Some(malo), None).await;
            assert_eq!(c, 400);
        }
        assert_eq!(leer_ajustes(d.path()).contexto_max, 4096);
        // Archivo roto: vuelven los de fabrica.
        std::fs::write(d.path().join(ARCHIVO_AJUSTES), "no es json").unwrap();
        assert_eq!(leer_ajustes(d.path()), Ajustes::default());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn unirme_con_codigo_invalido() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), None).await;
        let (c, t) = pedir(
            format!("{base}/api/unirme"),
            Some(json!({"codigo": "hola"})),
            None,
        )
        .await;
        assert_eq!(c, 400);
        assert!(t.contains("dei1."), "{t}");
        assert!(!d.path().join("invitacion.json").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn origen_ajeno_da_403() {
        let d = tempfile::tempdir().unwrap();
        let (base, puerto) = levantar(d.path(), None).await;
        let (c, _) = pedir(
            format!("{base}/api/estado"),
            None,
            Some("http://evil.example"),
        )
        .await;
        assert_eq!(c, 403);
        let (c, _) = pedir(
            format!("{base}/api/tope"),
            Some(json!({"gb": 4})),
            Some("http://evil.example"),
        )
        .await;
        assert_eq!(c, 403);
        assert_eq!(leer_tope(d.path()), None);
        // el propio origen pasa
        let propio: &'static str = Box::leak(format!("http://127.0.0.1:{puerto}").into_boxed_str());
        let (c, _) = pedir(format!("{base}/api/estado"), None, Some(propio)).await;
        assert_eq!(c, 200);
    }

    fn codigo_de_modelo(bytes: u64) -> String {
        use crate::invitacion::ModeloInvitacion;
        Invitacion {
            v: 1,
            red: "prueba".into(),
            relay: format!(
                "/dns4/relay.ejemplo.org/tcp/4001/p2p/{}",
                dei_red::PeerId::random()
            ),
            relays: Vec::new(),
            abiertos: Vec::new(),
            coordinador: dei_red::PeerId::random().to_string(),
            modelo: ModeloInvitacion {
                url: "https://ejemplo.org/m.gguf".into(),
                sha256: "a".repeat(64),
                bytes,
            },
            manifiesto: "b".repeat(64),
            clave_red: "c".repeat(64),
        }
        .codificar()
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn espacio_alcanza_con_un_modelo_chico() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let c = codigo_de_modelo(2_000);
        let (cod, t) = pedir(
            format!("{base}/api/espacio"),
            Some(json!({ "codigo": c })),
            None,
        )
        .await;
        assert_eq!(cod, 200, "{t}");
        let j: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(j["alcanza"], true, "{j}");
        assert_eq!(j["origen"], "estimado");
        assert!((j["necesario_gb"].as_f64().unwrap() - 1e-6).abs() < 1e-9);
        assert!(j["aviso"].is_null());
        let (cod, _) = pedir(
            format!("{base}/api/espacio"),
            Some(json!({ "codigo": "dei1.mal" })),
            None,
        )
        .await;
        assert_eq!(cod, 400);
    }

    /// Un modelo imposible de alojar en cualquier disco: aviso claro y `unirme` no lanza nada.
    #[tokio::test(flavor = "multi_thread")]
    async fn espacio_insuficiente_avisa_y_no_deja_unirse() {
        let d = tempfile::tempdir().unwrap();
        guardar_tope(d.path(), 1e9).unwrap();
        let (base, _) = levantar(d.path(), None).await;
        let c = codigo_de_modelo(u64::MAX / 4);
        let (cod, t) = pedir(
            format!("{base}/api/espacio"),
            Some(json!({ "codigo": c })),
            None,
        )
        .await;
        assert_eq!(cod, 200, "{t}");
        let j: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(j["alcanza"], false, "{j}");
        assert!(
            j["aviso"]
                .as_str()
                .unwrap()
                .starts_with("No alcanza el disco"),
            "{j}"
        );
        let (cod, t) = pedir(
            format!("{base}/api/unirme"),
            Some(json!({ "codigo": c })),
            None,
        )
        .await;
        assert_eq!(cod, 507, "{t}");
        assert!(t.contains("No alcanza el disco"), "{t}");
        assert!(
            !d.path().join(ARCHIVO_LOG).exists(),
            "no debio lanzar el nodo"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn salir_solo_por_post_propio_y_cierra_la_app() {
        let d = tempfile::tempdir().unwrap();
        let (base, puerto, e) = levantar_con_estado(d.path(), None).await;
        // GET no existe; otro origen, rechazado.
        let (c, _) = pedir(format!("{base}/api/salir"), None, None).await;
        assert_eq!(c, 405);
        let (c, _) = pedir(
            format!("{base}/api/salir"),
            Some(json!({})),
            Some("http://evil.example"),
        )
        .await;
        assert_eq!(c, 403);
        assert!(
            tokio::time::timeout(Duration::from_millis(500), e.salir.notified())
                .await
                .is_err()
        );
        let propio: &'static str = Box::leak(format!("http://127.0.0.1:{puerto}").into_boxed_str());
        let (c, _) = pedir(format!("{base}/api/salir"), Some(json!({})), Some(propio)).await;
        assert_eq!(c, 200);
        tokio::time::timeout(Duration::from_secs(3), e.salir.notified())
            .await
            .unwrap();
    }

    #[test]
    fn prioridad_del_tope() {
        let r = |a, b, c| resolver_tope(a, b, c);
        assert_eq!(r(Some(1.0), Some(2.0), Some(3.0)), Some((1.0, "opcion")));
        assert_eq!(r(None, Some(2.0), Some(3.0)), Some((2.0, "tope.json")));
        assert_eq!(r(None, None, Some(3.0)), Some((3.0, "invitacion")));
        assert_eq!(r(None, None, None), None);
    }

    #[test]
    fn log_y_bloque() {
        let t = "a\nlisto: esperando un bloque\nlisto: bloque 4..=9 en su lugar; sirviendo\nz\n";
        assert_eq!(bloque_del_log(t), Some((4, 9)));
        assert_eq!(bloque_del_log("nada"), None);
        assert_eq!(ultimas("1\n2\n3", 2), ["2", "3"]);
        assert_eq!(ultimas("", 5).len(), 0);
        assert!((tope_por_defecto(Some(1.0)) - 2.0).abs() < 1e-9);
        assert!((tope_por_defecto(Some(32.0)) - 19.2).abs() < 1e-9);
    }

    #[test]
    fn exe_vecino_para_dei_app() {
        let d = Path::new("C:/x");
        assert_eq!(
            exe_del_nodo(d.join(format!("dei-app{}", std::env::consts::EXE_SUFFIX))),
            d.join(format!("dei{}", std::env::consts::EXE_SUFFIX))
        );
        assert_eq!(
            exe_del_nodo(PathBuf::from("/a/dei")),
            PathBuf::from("/a/dei")
        );
    }

    #[test]
    fn script_de_acceso_cita_rutas() {
        let s = script_acceso(
            Path::new("C:/it's/dei-app.exe"),
            &[PathBuf::from("C:/tmp")],
            "Coadd",
        );
        assert!(s.contains("it''s"), "{s}");
        assert!(s.contains("Coadd.lnk"), "{s}");
        assert!(s.contains("TargetPath"), "{s}");
    }

    #[test]
    fn una_sola_instancia() {
        let c = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let puerto = rt.block_on(async {
            let (_, p) = levantar(c.path(), Some(16.0)).await;
            p
        });
        // El puerto ya es de una pagina nuestra: la segunda instancia sale sin error.
        let r = ejecutar(OpcionesApp {
            puerto,
            carpeta: Some(c.path().to_path_buf()),
            sin_navegador: true,
        });
        assert_eq!(r, Ok(()));
        assert!(
            std::fs::read_to_string(c.path().join(ARCHIVO_LOG_APP))
                .unwrap()
                .contains("ya hay una instancia")
        );
    }

    #[test]
    fn pasos_del_progreso() {
        assert_eq!(paso_del_log("", false), 1);
        assert_eq!(paso_del_log("listo: esperando un bloque\n", true), 2);
        let bajando =
            "listo: esperando un bloque\nasignacion: capas 4..=9\nbajando el bloque 4..=9 de u\n";
        assert_eq!(paso_del_log(bajando, true), 2);
        let bajado =
            format!("{bajando}bloque 4..=9 listo: 10 bytes bajados en 1 pedidos (sha256 x)\n");
        assert_eq!(paso_del_log(&bajado, true), 3);
        let listo = format!("{bajado}listo: bloque 4..=9 en su lugar; sirviendo\n");
        assert_eq!(paso_del_log(&listo, true), 4);
        assert_eq!(
            motivo_del_log("a\nrelay inalcanzable\n - x\n"),
            "relay inalcanzable"
        );
    }

    /// Carpeta como la deja `dei unirme`: `invitacion.json` + `red.psk`.
    fn carpeta_unida(d: &Path) -> String {
        let codigo = codigo_de_modelo(2_000);
        let inv = Invitacion::decodificar(&codigo).unwrap();
        std::fs::write(
            d.join("invitacion.json"),
            json!({ "red": inv.red, "relay": inv.relay, "coordinador": inv.coordinador,
                    "modelo": inv.modelo, "manifiesto": inv.manifiesto, "tope_ram_gb": null })
            .to_string(),
        )
        .unwrap();
        dei_red::transporte::guardar_clave_red(&d.join("red.psk"), [0xcc; 32]).unwrap();
        codigo
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reconexion_sola_con_invitacion_guardada() {
        let d = tempfile::tempdir().unwrap();
        let (_, _, e) = levantar_con_estado(d.path(), None).await;
        // Sin invitacion.json no hace nada.
        assert_eq!(reconectar(&e), Ok(false));
        assert!(!e.reconectado_solo.load(Ordering::Relaxed));
        // Con invitacion.json arma el mismo codigo y trata de lanzar el nodo (el exe de la prueba no existe).
        let codigo = carpeta_unida(d.path());
        assert_eq!(invitacion_guardada(d.path()).unwrap(), Some(codigo));
        let err = reconectar(&e).unwrap_err();
        assert!(err.contains("no se pudo lanzar el nodo"), "{err}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn encuesta_se_guarda_una_sola_vez() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), None).await;
        let u = format!("{base}/api/encuesta");
        let (c, t) = pedir(
            u.clone(),
            Some(json!({"que_es": "algo", "que_hace": "x", "que_haria": "y"})),
            None,
        )
        .await;
        assert_eq!(c, 200, "{t}");
        let g: Value = serde_json::from_str(
            &std::fs::read_to_string(d.path().join(ARCHIVO_ENCUESTA)).unwrap(),
        )
        .unwrap();
        assert_eq!(g["preguntas"][0]["respuesta"], "algo");
        assert!(g["fecha"].as_str().unwrap().ends_with('Z'));
        let antes = std::fs::read_to_string(d.path().join(ARCHIVO_ENCUESTA)).unwrap();
        let (c, _) = pedir(u, Some(json!({"que_es": "otra"})), None).await;
        assert_eq!(c, 409);
        assert_eq!(
            std::fs::read_to_string(d.path().join(ARCHIVO_ENCUESTA)).unwrap(),
            antes
        );
    }

    /// Usa una clave de prueba bajo HKCU\Software, nunca la de Run.
    #[cfg(windows)]
    #[tokio::test(flavor = "multi_thread")]
    async fn inicio_con_windows_agrega_y_quita() {
        let d = tempfile::tempdir().unwrap();
        let (base, _, e) = levantar_con_estado(d.path(), None).await;
        assert_ne!(e.clave_inicio, CLAVE_INICIO);
        let u = format!("{base}/api/inicio");
        let activo = |t: &str| {
            serde_json::from_str::<Value>(t).unwrap()["activo"]
                .as_bool()
                .unwrap()
        };
        assert!(!activo(&pedir(u.clone(), None, None).await.1));
        let (c, t) = pedir(u.clone(), Some(json!({"activo": true})), None).await;
        assert_eq!(c, 200, "{t}");
        assert!(activo(&pedir(u.clone(), None, None).await.1));
        let o = reg(&[
            "query",
            &format!(r"HKCU\{}", e.clave_inicio),
            "/v",
            NOMBRE_ACCESO,
        ])
        .unwrap();
        let v = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(
            v.contains("--sin-navegador") && v.contains("--carpeta"),
            "{v}"
        );
        let (c, _) = pedir(u.clone(), Some(json!({"activo": false})), None).await;
        assert_eq!(c, 200);
        assert!(!activo(&pedir(u.clone(), None, None).await.1));
        // Limpia la clave de prueba.
        let _ = reg(&["delete", &format!(r"HKCU\{}", e.clave_inicio), "/f"]);
    }

    #[cfg(windows)]
    #[test]
    fn crea_acceso_en_carpeta_temporal() {
        let c = tempfile::tempdir().unwrap();
        let exe = c.path().join("dei-app.exe");
        crear_acceso(&exe, Some(&[c.path().to_path_buf()])).unwrap();
        let lnk = c.path().join("Coadd.lnk");
        assert!(lnk.is_file());
        let o = Command::new("powershell")
            .args(["-NoProfile", "-Command"])
            .arg(format!(
                "(New-Object -ComObject WScript.Shell).CreateShortcut('{}').TargetPath",
                lnk.display()
            ))
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&o.stdout).trim(),
            exe.to_string_lossy()
        );
    }

    // ---- K5: UI nueva

    #[tokio::test(flavor = "multi_thread")]
    async fn catalogo_y_crear_rechazan_lo_que_no_se_puede() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let (c, t) = pedir(format!("{base}/api/catalogo"), None, None).await;
        assert_eq!(c, 200, "{t}");
        let j: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(j.as_array().unwrap().len(), 3);
        assert_eq!(
            (j[0]["recomendado"].as_bool(), j[0]["local"].as_bool()),
            (Some(true), Some(false))
        );
        // Experimental: no se crea. Sin el GGUF local: error claro con la ruta. Desconocido: 400.
        let crear = |m: &'static str| {
            pedir(
                format!("{base}/api/red/crear"),
                Some(json!({"modelo": m})),
                None,
            )
        };
        let (c, t) = crear("qwen4-35b-a3b").await;
        assert!(c == 409 && t.contains("próximamente"), "{c} {t}");
        let (c, t) = crear("qwen3-30b-a3b").await;
        assert!(c == 409 && t.contains("Falta el archivo"), "{c} {t}");
        assert_eq!(crear("otro").await.0, 400);
        let (c, _) = pedir(
            format!("{base}/api/red/crear"),
            Some(json!({"modelo": "qwen3-30b-a3b", "nombre": "../x"})),
            None,
        )
        .await;
        assert_eq!(c, 400);
        // Sin anfitrion lanzado por la app no hay nada que detener.
        assert_eq!(
            pedir(format!("{base}/api/red/detener"), Some(json!({})), None)
                .await
                .0,
            409
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn red_sin_red_con_registro_y_con_salud() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let leer = || async {
            let (c, t) = pedir(format!("{base}/api/red"), None, None).await;
            assert_eq!(c, 200, "{t}");
            serde_json::from_str::<Value>(&t).unwrap()
        };
        assert_eq!(leer().await["estado"], "sin_red");
        let red = d.path().join("redes").join("mi-red");
        std::fs::create_dir_all(&red).unwrap();
        let codigo = format!("dei1.{}", "a".repeat(40));
        std::fs::write(red.join("invitacion.txt"), format!("{codigo}\n")).unwrap();
        // Puerto sin nadie escuchando: el estado sale del registro.
        let libre = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        std::fs::write(
            red.join("puerto-api.txt"),
            libre.local_addr().unwrap().port().to_string(),
        )
        .unwrap();
        drop(libre);
        let j = leer().await;
        assert_eq!(j["estado"], "esperando");
        assert!(j["invitacion_oculta"].as_str().unwrap().contains('…'));
        assert_eq!(j["invitacion"], codigo.as_str());
        std::fs::write(
            red.join("estado-red.log"),
            "nodo A presentado (1 de ?)\nnodo A: capas 4..=9\n",
        )
        .unwrap();
        let j = leer().await;
        assert_eq!(j["estado"], "preparando");
        assert_eq!(j["miembros"][0]["estado"], "preparando");
        // Coordinador sirviendo: /health manda el estado de cada miembro.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        std::fs::write(
            red.join("puerto-api.txt"),
            l.local_addr().unwrap().port().to_string(),
        )
        .unwrap();
        let r = Router::new().route("/health", get(|| async {
            Json(json!({"estado": "ok", "nodos": [
                {"nodo": "/ip4/1.2.3.4/tcp/4001/p2p/QmAAAA/p2p-circuit/p2p/QmBBBBBBBB (capas 4..=9)", "ok": true, "rtt_ms": 20.0, "error": null}
            ]}))
        }));
        tokio::spawn(async move { axum::serve(l, r).await });
        let j = leer().await;
        assert_eq!(j["estado"], "lista");
        assert_eq!(j["miembros"][0]["via"], "relay");
        assert_eq!(j["tu_parte"]["capas"], json!([0, 3]));
        assert_eq!(j["tu_parte"]["paso"], 4);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tok_se_promedia() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        // tok/s: promedio de lo informado; basura se rechaza.
        for v in [4.0, 6.0] {
            assert_eq!(
                pedir(format!("{base}/api/tok"), Some(json!({"tok_s": v})), None)
                    .await
                    .0,
                200
            );
        }
        for v in [0.0, -1.0, 1e9] {
            assert_eq!(
                pedir(format!("{base}/api/tok"), Some(json!({"tok_s": v})), None)
                    .await
                    .0,
                400
            );
        }
        // Sin red igual se informa el promedio.
        let (_, t) = pedir(format!("{base}/api/red"), None, None).await;
        let j: Value = serde_json::from_str(&t).unwrap();
        assert!((j["tok_s"].as_f64().unwrap() - 5.0).abs() < 1e-9 && j["muestras"] == 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn freedoom_guarda_partidas_en_la_carpeta_de_datos() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), Some(16.0)).await;
        let b2 = base.clone();
        let (cod_put, cod_mal, cod_gran, leido, lista, estado) =
            tokio::task::spawn_blocking(move || {
                let ag: ureq::Agent = ureq::Agent::config_builder()
                    .http_status_as_error(false)
                    .build()
                    .into();
                let put = |id: u32, n: usize| {
                    ag.put(format!("{b2}/api/freedoom/guardadas/{id}"))
                        .header("X-Coadd-Token", TOKEN_PRUEBA)
                        .send(&vec![7u8; n][..])
                        .unwrap()
                        .status()
                        .as_u16()
                };
                let cod_put = put(2, 1000);
                let cod_mal = put(10, 10);
                let cod_gran = put(3, (2 << 20) + 1);
                let leido = ag
                    .get(format!("{b2}/api/freedoom/guardadas/2"))
                    .call()
                    .unwrap()
                    .body_mut()
                    .read_to_vec()
                    .unwrap();
                let lista = ag
                    .get(format!("{b2}/api/freedoom/guardadas"))
                    .call()
                    .unwrap()
                    .body_mut()
                    .read_to_string()
                    .unwrap();
                let estado = ag
                    .get(format!("{b2}/api/freedoom"))
                    .call()
                    .unwrap()
                    .body_mut()
                    .read_to_string()
                    .unwrap();
                (cod_put, cod_mal, cod_gran, leido, lista, estado)
            })
            .await
            .unwrap();
        assert_eq!((cod_put, cod_mal), (200, 400));
        assert!(cod_gran == 400 || cod_gran == 413);
        assert_eq!(leido, vec![7u8; 1000]);
        let lista: Value = serde_json::from_str(&lista).unwrap();
        assert_eq!(
            (lista.as_array().unwrap().len(), lista[0]["id"].as_u64()),
            (1, Some(2))
        );
        assert!(
            d.path()
                .join("juegos/freedoom/guardadas/partida-2.bin")
                .is_file()
        );
        let estado: Value = serde_json::from_str(&estado).unwrap();
        assert_eq!(
            (estado["instalado"].as_bool(), estado["estado"].as_str()),
            (Some(false), Some("libre"))
        );
        // Sin bajar, el motor no se sirve.
        assert_eq!(
            pedir(format!("{base}/api/freedoom/doom.wasm"), None, None)
                .await
                .0,
            404
        );
    }

    /// (codigo, cuerpo, Content-Type) de un pedido con cuerpo crudo.
    async fn crudo(
        url: String,
        cuerpo: Option<(&'static str, Vec<u8>)>,
    ) -> (u16, Vec<u8>, Option<String>) {
        tokio::task::spawn_blocking(move || {
            let ag: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();
            let mut r = match cuerpo {
                Some((tipo, b)) => ag
                    .post(&url)
                    .header("X-Coadd-Token", TOKEN_PRUEBA)
                    .header("Content-Type", tipo)
                    .send(&b[..]),
                None => ag.get(&url).call(),
            }
            .unwrap();
            let tipo = r
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let c = r.status().as_u16();
            let b = r
                .body_mut()
                .with_config()
                .limit(1 << 28)
                .read_to_vec()
                .unwrap();
            (c, b, tipo)
        })
        .await
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn apariencia_se_guarda_se_valida_y_no_la_pisan_los_ajustes() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), None).await;
        let (_, t) = pedir(format!("{base}/api/apariencia"), None, None).await;
        assert_eq!(
            serde_json::from_str::<Value>(&t).unwrap()["tema"],
            "claro",
            "{t}"
        );
        let oscuro = json!({"tema": "oscuro", "fondo": "#1C1D21", "acento": "#0F766E",
            "oscurecer": 40, "fuente": "mono", "tamano": "grande"});
        let (c, t) = pedir(format!("{base}/api/apariencia"), Some(oscuro), None).await;
        assert_eq!(c, 200, "{t}");
        let a = leer_ajustes(d.path()).apariencia;
        assert_eq!(
            (a.tema.as_str(), a.fuente.as_str(), a.tamano.as_str()),
            ("oscuro", "mono", "grande")
        );
        // Guardar los ajustes del chat (que no mandan apariencia) no la borra.
        let chat = json!({"contexto_max": 4096, "max_tokens": 100, "pensar": false});
        assert_eq!(
            pedir(format!("{base}/api/ajustes"), Some(chat), None)
                .await
                .0,
            200
        );
        assert_eq!(leer_ajustes(d.path()).apariencia.tema, "oscuro");
        assert_eq!(leer_ajustes(d.path()).contexto_max, 4096);
        // Valores invalidos: 400 y no se guarda nada.
        for (campo, valor) in [
            ("tema", "neon"),
            ("fondo", "rojo"),
            ("acento", "#12345"),
            ("fuente", "Comic Sans"),
            ("tamano", "gigante"),
        ] {
            let mut mala = json!({"tema": "claro", "fondo": "#D6D6D1", "acento": "#0F766E",
                "oscurecer": 40, "fuente": "sistema", "tamano": "normal"});
            mala[campo] = json!(valor);
            let (c, _) = pedir(format!("{base}/api/apariencia"), Some(mala), None).await;
            assert_eq!(c, 400, "{campo}");
        }
        assert_eq!(leer_ajustes(d.path()).apariencia.tema, "oscuro");
        // La pagina sale con la apariencia guardada ya puesta (sin parpadeo).
        let (_, t) = pedir(format!("{base}/"), None, None).await;
        assert!(
            t.contains(r#"window.__AP = {"tema":"oscuro""#),
            "no se inyecto"
        );
        assert!(!t.contains("/*__AP__*/null"));
        assert!(!t.contains("{{NOMBRE}}") && t.contains("<title>Coadd</title>"));
        // Un ajustes.json editado a mano con basura vuelve al tema de fabrica.
        std::fs::write(
            d.path().join(ARCHIVO_AJUSTES),
            r##"{"apariencia":{"tema":"</script>","fondo":"#fff"}}"##,
        )
        .unwrap();
        assert_eq!(
            leer_ajustes(d.path()).apariencia,
            apariencia::Apariencia::default()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn imagen_de_fondo_se_copia_se_sirve_y_se_quita() {
        let d = tempfile::tempdir().unwrap();
        let (base, _) = levantar(d.path(), None).await;
        let url = format!("{base}/api/apariencia/imagen");
        assert_eq!(crudo(url.clone(), None).await.0, 404);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend((0..3000u32).map(|i| (i % 251) as u8));
        let (c, b, _) = crudo(url.clone(), Some(("image/png", png.clone()))).await;
        assert_eq!(c, 200, "{}", String::from_utf8_lossy(&b));
        assert_eq!(
            std::fs::read(d.path().join("fondo-personal.png")).unwrap(),
            png
        );
        let (c, b, tipo) = crudo(url.clone(), None).await;
        assert_eq!(
            (c, b, tipo.as_deref()),
            (200, png.clone(), Some("image/png"))
        );
        let j = leer_ajustes(d.path()).apariencia;
        assert_eq!(j.imagen, "png");
        assert!(j.imagen_v > 0);
        // No es una imagen (ni SVG con scripts): 400 y la anterior sigue.
        for malo in [&b"<svg onload=alert(1)></svg>"[..], b"MZ\x90\x00", b""] {
            let (c, _, _) = crudo(url.clone(), Some(("image/png", malo.to_vec()))).await;
            assert_eq!(c, 400);
        }
        assert_eq!(leer_ajustes(d.path()).apariencia.imagen, "png");
        // Otro formato reemplaza al anterior (no queda basura en la carpeta).
        let (c, _, _) = crudo(url.clone(), Some(("image/gif", b"GIF89a....".to_vec()))).await;
        assert_eq!(c, 200);
        assert!(!d.path().join("fondo-personal.png").exists());
        assert!(d.path().join("fondo-personal.gif").is_file());
        // Cambiar el tema no toca la imagen.
        let tema = json!({"tema": "personalizado", "fondo": "#203040", "acento": "#CC3366",
            "oscurecer": 55, "fuente": "inter", "tamano": "muy-grande"});
        assert_eq!(
            pedir(format!("{base}/api/apariencia"), Some(tema), None)
                .await
                .0,
            200
        );
        let a = leer_ajustes(d.path()).apariencia;
        assert_eq!(
            (a.imagen.as_str(), a.oscurecer, a.tema.as_str()),
            ("gif", 55, "personalizado")
        );
        // Quitar.
        assert_eq!(
            pedir(
                format!("{base}/api/apariencia/imagen/quitar"),
                Some(json!({})),
                None
            )
            .await
            .0,
            200
        );
        assert_eq!(crudo(url, None).await.0, 404);
        assert!(!d.path().join("fondo-personal.gif").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn conversaciones_por_markdown_y_aviso_de_migracion() {
        let d = tempfile::tempdir().unwrap();
        let (base, _, e) = levantar_con_estado(d.path(), None).await;
        let a = e
            .conversaciones
            .agregar_turno(
                None,
                "red",
                &[],
                "¿Qué es Coadd?",
                "Una red.\n\n# Detalle\n- uno",
            )
            .unwrap();
        e.conversaciones
            .agregar_turno(None, "red", &[], "otra", "cosa")
            .unwrap();
        let (c, b, tipo) =
            crudo(format!("{base}/api/conversaciones/{}/markdown", a.id), None).await;
        let md = String::from_utf8(b).unwrap();
        assert_eq!(c, 200);
        assert!(tipo.unwrap().starts_with("text/markdown"));
        assert!(
            md.starts_with("# ¿Qué es Coadd?\n") && md.contains("\n## Vos\n"),
            "{md}"
        );
        let (_, todas, _) = crudo(format!("{base}/api/conversaciones/markdown"), None).await;
        assert_eq!(
            String::from_utf8(todas)
                .unwrap()
                .matches("\n## Vos\n")
                .count(),
            2
        );
        assert_eq!(
            crudo(
                format!("{base}/api/conversaciones/no-existe/markdown"),
                None
            )
            .await
            .0,
            404
        );
        // Ida y vuelta por HTTP: se importa como una conversacion nueva igual a la original.
        let (c, t) = pedir(
            format!("{base}/api/conversaciones/importar"),
            Some(json!({"texto": md})),
            None,
        )
        .await;
        assert_eq!(c, 200, "{t}");
        let l = e.conversaciones.listar();
        assert_eq!(l.len(), 3);
        let copia = l
            .iter()
            .find(|x| x.id != a.id && x.titulo == a.titulo)
            .unwrap();
        assert_eq!(copia.turnos, a.turnos);
        for malo in ["", "hola, esto no es una conversación"] {
            let (c, t) = pedir(
                format!("{base}/api/conversaciones/importar"),
                Some(json!({ "texto": malo })),
                None,
            )
            .await;
            assert_eq!(c, 400, "{t}");
        }
        // El aviso de migracion sale en /api/estado y la ruta mostrada es la nueva.
        e.migradas.store(3, Ordering::Relaxed);
        let (_, t) = pedir(format!("{base}/api/estado"), None, None).await;
        let j: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(j["conversaciones_migradas"], 3);
        assert!(
            j["ruta_conversaciones"]
                .as_str()
                .unwrap()
                .ends_with("conversaciones")
        );
        assert!(
            !j["ruta_conversaciones"]
                .as_str()
                .unwrap()
                .contains("Documents")
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn el_anfitrion_chatea_con_su_coordinador_sin_unirse() {
        use axum::body::Body;
        // Un "coordinador" de mentira en otro puerto: models y un chat que contesta de a trozos.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let puerto_coord = l.local_addr().unwrap().port();
        let coord = Router::new()
            .route("/v1/models", get(|| async { "modelos-del-coordinador" }))
            .route(
                "/v1/chat/completions",
                post(|cuerpo: String| async move {
                    let (tx, rx) = tokio::sync::mpsc::channel::<Result<String, std::io::Error>>(4);
                    tokio::spawn(async move {
                        let _ = tx.send(Ok(format!("data: eco {}\n\n", cuerpo.len()))).await;
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        let _ = tx.send(Ok("data: [DONE]\n\n".into())).await;
                    });
                    let mut r = Response::new(Body::from_stream(
                        tokio_stream::wrappers::ReceiverStream::new(rx),
                    ));
                    r.headers_mut().insert(
                        header::CONTENT_TYPE,
                        header::HeaderValue::from_static("text/event-stream"),
                    );
                    r
                }),
            );
        tokio::spawn(async move { axum::serve(l, coord).await });

        let d = tempfile::tempdir().unwrap();
        let red = d.path().join("redes").join("mia");
        std::fs::create_dir_all(&red).unwrap();
        std::fs::write(red.join(crate::crear::ARCHIVO_INVITACION), "codigo").unwrap();
        std::fs::write(
            red.join(crate::crear::ARCHIVO_PUERTO_API),
            puerto_coord.to_string(),
        )
        .unwrap();
        let (base, _) = levantar(d.path(), None).await;
        let (_, t) = pedir(format!("{base}/api/estado"), None, None).await;
        assert_eq!(
            serde_json::from_str::<Value>(&t).unwrap()["anfitrion_chat"],
            true
        );
        let (c, b, _) = crudo(format!("{base}/v1/models"), None).await;
        assert_eq!((c, b), (200, b"modelos-del-coordinador".to_vec()));
        let pedido = br#"{"messages":[{"role":"user","content":"hola"}],"stream":true}"#.to_vec();
        let n = pedido.len();
        let (c, b, tipo) = crudo(
            format!("{base}/v1/chat/completions"),
            Some(("application/json", pedido)),
        )
        .await;
        assert_eq!(c, 200);
        assert_eq!(tipo.as_deref(), Some("text/event-stream"));
        assert_eq!(
            String::from_utf8(b).unwrap(),
            format!("data: eco {n}\n\ndata: [DONE]\n\n")
        );
        // Si el coordinador no esta, el error es un 502 con el formato de la API (no un corte).
        std::fs::write(red.join(crate::crear::ARCHIVO_PUERTO_API), "1").unwrap();
        let (c, b, _) = crudo(format!("{base}/v1/models"), None).await;
        let j: Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(c, 502, "{j}");
        assert!(
            j["error"]["message"]
                .as_str()
                .unwrap()
                .contains("coordinador")
        );
        // Una app que es miembro de otra red (invitacion.json) no desvia nada.
        std::fs::write(d.path().join("invitacion.json"), "{}").unwrap();
        let (_, t) = pedir(format!("{base}/api/estado"), None, None).await;
        assert_eq!(
            serde_json::from_str::<Value>(&t).unwrap()["anfitrion_chat"],
            false
        );
    }

    /// K8: servidor HTTP local con un JSON firmado, uno con la firma rota y uno sin firma.
    #[tokio::test(flavor = "multi_thread")]
    async fn remoto_firmado_avisa_trae_catalogo_y_descarta_lo_roto() {
        let modelo = b"gguf-de-prueba".to_vec();
        let zip = b"zip-de-prueba".to_vec();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let srv = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let doc = |sha_zip: &str, sha_modelo: &str| {
            json!({ "version": "99.0.0", "url": format!("{srv}/s.zip"), "actualizar": true,
                "notas": "Novedades de prueba", "sha256": sha_zip, "bytes": zip.len(),
                "catalogo": [{ "id": "m", "nombre": "Modelo remoto", "url": format!("{srv}/m.gguf"),
                    "bytes": modelo.len(), "sha256": sha_modelo, "pcs_16gb": "2",
                    "toks_estimado": "3-4", "nota": "remoto", "licencia": "MIT" }] })
        };
        let (sz, sm) = (
            dei_carga::sha256_bytes(&zip),
            dei_carga::sha256_bytes(&modelo),
        );
        let k = clave_de_prueba();
        let bueno = remoto::firmar(&doc(&sz, &sm), &k).unwrap().to_string();
        let mut roto: Value = serde_json::from_str(&bueno).unwrap();
        roto["notas"] = json!("cambiada en el camino");
        let sin = doc(&sz, &sm).to_string();
        let mal_sha = remoto::firmar(&doc(&"0".repeat(64), &"0".repeat(64)), &k)
            .unwrap()
            .to_string();
        let r = Router::new()
            .route(
                "/ok",
                get({
                    let t = bueno.clone();
                    move || async move { t }
                }),
            )
            .route(
                "/roto",
                get({
                    let t = roto.to_string();
                    move || async move { t }
                }),
            )
            .route("/sin", get(move || async move { sin }))
            .route("/malsha", get(move || async move { mal_sha }))
            .route(
                "/s.zip",
                get({
                    let z = zip.clone();
                    move || async move { z }
                }),
            )
            .route(
                "/m.gguf",
                get({
                    let m = modelo.clone();
                    move || async move { m }
                }),
            );
        tokio::spawn(async move { axum::serve(l, r).await });

        let d = tempfile::tempdir().unwrap();
        let (base, _, e) = levantar_con_estado(d.path(), Some(16.0)).await;
        let estado = || async {
            let (_, t) = pedir(format!("{base}/api/remoto"), None, None).await;
            serde_json::from_str::<Value>(&t).unwrap()
        };
        let revisar = |ruta: &'static str| {
            let (base, srv) = (base.clone(), srv.clone());
            async move {
                pedir(
                    format!("{base}/api/remoto"),
                    Some(json!({ "url": format!("{srv}{ruta}") })),
                    None,
                )
                .await;
                pedir(format!("{base}/api/remoto/revisar"), Some(json!({})), None)
                    .await
                    .0
            }
        };
        let esperar = |ruta: &'static str, campo: &'static str| {
            let base = base.clone();
            async move {
                for _ in 0..100 {
                    let (_, t) = pedir(format!("{base}{ruta}"), None, None).await;
                    let j: Value = serde_json::from_str(&t).unwrap();
                    let f = if campo.is_empty() {
                        &j["fase"]
                    } else {
                        &j[campo]["fase"]
                    };
                    if f != "bajando" {
                        return j;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                panic!("la bajada no termino");
            }
        };
        // R1: sin `remoto.json` rige la URL por defecto; una URL vacia guardada lo apaga y no hace nada.
        pedir(
            format!("{base}/api/remoto"),
            Some(json!({ "url": "" })),
            None,
        )
        .await;
        assert_eq!(
            pedir(format!("{base}/api/remoto/revisar"), Some(json!({})), None)
                .await
                .0,
            200
        );
        assert_eq!(estado().await["hay_version_nueva"], false);
        // Firma rota o ausente: se ignora, se anota en el log y queda el catalogo embebido.
        for ruta in ["/roto", "/sin"] {
            assert_eq!(revisar(ruta).await, 502, "{ruta}");
            let j = estado().await;
            assert_eq!(
                (
                    j["hay_version_nueva"].as_bool(),
                    j["catalogo_remoto"].as_bool()
                ),
                (Some(false), Some(false)),
                "{ruta}"
            );
            assert!(j["error"].is_string());
        }
        let log = std::fs::read_to_string(d.path().join(ARCHIVO_LOG_APP)).unwrap();
        assert!(
            log.contains("remoto ignorado")
                && log.contains("firma invalida")
                && log.contains("sin firma"),
            "{log}"
        );
        let (_, t) = pedir(format!("{base}/api/catalogo"), None, None).await;
        assert_eq!(
            serde_json::from_str::<Value>(&t)
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
        // Firma valida: aviso con notas y catalogo remoto en lugar del embebido.
        assert_eq!(revisar("/ok").await, 200);
        let j = estado().await;
        assert_eq!(
            (j["hay_version_nueva"].as_bool(), j["actualizar"].as_bool()),
            (Some(true), Some(true))
        );
        assert_eq!(j["notas"], "Novedades de prueba");
        assert!(d.path().join("remoto-cache.json").is_file());
        let (_, t) = pedir(format!("{base}/api/catalogo"), None, None).await;
        let cat: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(cat.as_array().unwrap().len(), 1);
        assert_eq!(
            (
                cat[0]["id"].as_str(),
                cat[0]["bajable"].as_bool(),
                cat[0]["local"].as_bool()
            ),
            (Some("m"), Some(true), Some(false))
        );
        // "Crear la red" sin el archivo: el error ofrece bajarlo.
        let (c, t) = pedir(
            format!("{base}/api/red/crear"),
            Some(json!({"modelo": "m"})),
            None,
        )
        .await;
        assert!(c == 409 && t.contains("bajalo con el botón"), "{c} {t}");
        // Baja el modelo y lo verifica.
        pedir(
            format!("{base}/api/modelo/bajar"),
            Some(json!({"id": "m"})),
            None,
        )
        .await;
        let b = esperar("/api/modelo/bajada", "").await;
        assert_eq!(b["fase"], "libre", "{b}");
        assert_eq!(
            std::fs::read(d.path().join("modelos/m.gguf")).unwrap(),
            b"gguf-de-prueba"
        );
        // Baja el instalador (nunca lo ejecuta) y lo verifica.
        let (c, _) = pedir(
            format!("{base}/api/remoto/actualizar"),
            Some(json!({})),
            None,
        )
        .await;
        assert_eq!(c, 200);
        let j = esperar("/api/remoto", "descarga").await;
        assert_eq!(j["descarga"]["fase"], "libre", "{j}");
        assert_eq!(
            std::fs::read(d.path().join("actualizaciones/s.zip")).unwrap(),
            b"zip-de-prueba"
        );
        assert!(j["bajado"].is_string());
        // Huella que no coincide: error y no queda ni el archivo ni el .parte.
        assert_eq!(revisar("/malsha").await, 200);
        std::fs::remove_file(d.path().join("modelos/m.gguf")).unwrap();
        std::fs::remove_file(d.path().join("actualizaciones/s.zip")).unwrap();
        pedir(
            format!("{base}/api/modelo/bajar"),
            Some(json!({"id": "m"})),
            None,
        )
        .await;
        let b = esperar("/api/modelo/bajada", "").await;
        assert!(
            b["fase"] == "error" && b["error"].as_str().unwrap().contains("sha256"),
            "{b}"
        );
        pedir(
            format!("{base}/api/remoto/actualizar"),
            Some(json!({})),
            None,
        )
        .await;
        let j = esperar("/api/remoto", "descarga").await;
        assert_eq!(j["descarga"]["fase"], "error", "{j}");
        for f in [
            "modelos/m.gguf",
            "modelos/m.gguf.parte",
            "actualizaciones/s.zip",
            "actualizaciones/s.zip.parte",
        ] {
            assert!(!d.path().join(f).exists(), "{f}");
        }
        // El cache firmado se vuelve a leer al arrancar (y se re-verifica).
        let mut malo: Value = serde_json::from_str(&bueno).unwrap();
        malo["version"] = json!("1.0.0");
        std::fs::write(d.path().join("remoto-cache.json"), malo.to_string()).unwrap();
        remoto::cargar_cache(&e);
        assert_eq!(estado().await["version_remota"], "99.0.0");
    }
}
