// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K7: Freedoom para la espera. Modulo opcional: la app NO lo trae; el usuario lo baja una vez a
//! `<datos>/juegos/freedoom/` (el WAD de Freedoom y el motor Doom compilado a wasm, dos programas
//! aparte con su propia licencia). Aca: la bajada verificada (sha256 fijado), servir esos archivos
//! a la pagina, las partidas guardadas en `<datos>/juegos/freedoom/guardadas/` y los textos de
//! licencia de la pantalla "Licencias". El motor corre en el WebView, nunca enlazado a Coadd.

use std::io::Read;
use std::path::{Path as Ruta, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Value, json};

use super::{Estado, bloqueo, error};

/// Motor: doom.wasm v0.1.0 (jacobenget/doom.wasm, GPL-2.0), commit del tag v0.1.0.
const URL_MOTOR: &str =
    "https://github.com/jacobenget/doom.wasm/releases/download/v0.1.0/doom-v0.1.0.wasm";
const SHA_MOTOR: &str = "8edfe49a7583fd975199969302d8e9adcf8e714d0af72bf3e672f991fd810faa";
const BYTES_MOTOR: u64 = 4_559_928;
/// Freedoom 0.13.0 (BSD-3): el zip oficial del release, y el WAD de la fase 1 que va adentro.
const URL_FREEDOOM: &str =
    "https://github.com/freedoom/freedoom/releases/download/v0.13.0/freedoom-0.13.0.zip";
const SHA_ZIP: &str = "3f9b264f3e3ce503b4fb7f6bdcb1f419d93c7b546f4df3e874dd878db9688f59";
const BYTES_ZIP: u64 = 24_143_781;
const SHA_WAD: &str = "7323bcc168c5a45ff10749b339960e98314740a734c30d4b9f3337001f9e703d";
const NOMBRE_WAD: &str = "freedoom1.wad";
const NOMBRE_MOTOR: &str = "doom.wasm";
/// Un WAD descomprimido no pasa de esto (el real mide 28,8 MB): corta un zip bomba.
const MAX_WAD: usize = 64 << 20;
/// Doom tiene 6 espacios de partida (0 a 5); un archivo de partida real pesa ~180 KB.
const MAX_ID: u32 = 9;
const MAX_PARTIDA: usize = 2 << 20;

const LIC_FREEDOOM: &str = include_str!("../licencias/freedoom-BSD-3.txt");
const LIC_MOTOR: &str = include_str!("../licencias/doom-wasm-GPL-2.0.txt");

/// Progreso de la bajada (lo lee `/api/freedoom` cada segundo).
pub struct Bajada {
    estado: std::sync::Mutex<(&'static str, String)>,
    bajados: AtomicU64,
    total: AtomicU64,
}

impl Bajada {
    pub fn nueva() -> Self {
        Self {
            estado: std::sync::Mutex::new(("libre", String::new())),
            bajados: AtomicU64::new(0),
            total: AtomicU64::new(0),
        }
    }
}

pub(super) fn rutas() -> Router<Estado> {
    Router::new()
        .route("/api/freedoom", get(api_estado))
        .route("/api/freedoom/bajar", axum::routing::post(api_bajar))
        .route("/api/freedoom/doom.wasm", get(api_motor))
        .route("/api/freedoom/freedoom1.wad", get(api_wad))
        .route("/api/freedoom/guardadas", get(api_listar))
        .route(
            "/api/freedoom/guardadas/{id}",
            get(api_leer)
                .put(api_guardar)
                .layer(DefaultBodyLimit::max(MAX_PARTIDA + 1024)),
        )
        .route("/api/licencias", get(api_licencias))
}

fn dir_juego(carpeta: &Ruta) -> PathBuf {
    carpeta.join("juegos").join("freedoom")
}

fn instalado(carpeta: &Ruta) -> bool {
    let d = dir_juego(carpeta);
    d.join(NOMBRE_WAD).is_file() && d.join(NOMBRE_MOTOR).is_file()
}

async fn api_estado(State(e): State<Estado>) -> Response {
    let (fase, motivo) = bloqueo(&e.freedoom.estado).clone();
    Json(json!({
        "instalado": instalado(&e.carpeta),
        "estado": fase,
        "error": motivo,
        "bajados": e.freedoom.bajados.load(Ordering::Relaxed),
        "total": e.freedoom.total.load(Ordering::Relaxed),
        "tamano_mb": (BYTES_MOTOR + BYTES_ZIP) / 1_000_000,
    }))
    .into_response()
}

async fn api_bajar(State(e): State<Estado>) -> Response {
    {
        let mut est = bloqueo(&e.freedoom.estado);
        if est.0 == "bajando" {
            return Json(json!({ "ok": true })).into_response();
        }
        *est = ("bajando", String::new());
    }
    e.freedoom.bajados.store(0, Ordering::Relaxed);
    e.freedoom
        .total
        .store(BYTES_MOTOR + BYTES_ZIP, Ordering::Relaxed);
    let e2 = e.clone();
    std::thread::spawn(move || {
        let r = bajar_todo(&e2);
        *bloqueo(&e2.freedoom.estado) = match r {
            Ok(()) => ("libre", String::new()),
            Err(x) => ("error", x),
        };
    });
    Json(json!({ "ok": true })).into_response()
}

fn bajar_todo(e: &Estado) -> Result<(), String> {
    let dir = dir_juego(&e.carpeta);
    std::fs::create_dir_all(&dir)
        .map_err(|x| format!("no se pudo crear {}: {x}", dir.display()))?;
    let motor = bajar_verificado(URL_MOTOR, SHA_MOTOR, BYTES_MOTOR, &e.freedoom.bajados)?;
    let zip = bajar_verificado(URL_FREEDOOM, SHA_ZIP, BYTES_ZIP, &e.freedoom.bajados)?;
    let wad = extraer_wad(&zip)?;
    verificar(&wad, SHA_WAD, "freedoom1.wad")?;
    // El WAD primero: `instalado` pide los dos archivos, asi nunca queda "instalado" a medias.
    escribir_atomico(&dir.join(NOMBRE_WAD), &wad)?;
    escribir_atomico(&dir.join(NOMBRE_MOTOR), &motor)
}

fn verificar(datos: &[u8], sha: &str, que: &str) -> Result<(), String> {
    let real = dei_carga::sha256_bytes(datos);
    if real.eq_ignore_ascii_case(sha) {
        Ok(())
    } else {
        Err(format!(
            "{que} no coincide con lo esperado (sha256 {real}, esperado {sha}): no se instala"
        ))
    }
}

fn bajar_verificado(
    url: &str,
    sha: &str,
    bytes_esperados: u64,
    contador: &AtomicU64,
) -> Result<Vec<u8>, String> {
    let ag: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(900)))
        .build()
        .into();
    let mut r = ag
        .get(url)
        .call()
        .map_err(|x| format!("no se pudo bajar {url}: {x}"))?;
    let mut cuerpo = Vec::with_capacity(usize::try_from(bytes_esperados).unwrap_or(0));
    let mut lector = r
        .body_mut()
        .with_config()
        .limit(bytes_esperados + 1)
        .reader();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = lector
            .read(&mut buf)
            .map_err(|x| format!("se cortó la bajada de {url}: {x}"))?;
        if n == 0 {
            break;
        }
        cuerpo.extend_from_slice(&buf[..n]);
        contador.fetch_add(n as u64, Ordering::Relaxed);
    }
    verificar(&cuerpo, sha, url)?;
    Ok(cuerpo)
}

fn escribir_atomico(destino: &Ruta, datos: &[u8]) -> Result<(), String> {
    let tmp = destino.with_extension("parte");
    std::fs::write(&tmp, datos)
        .and_then(|()| std::fs::rename(&tmp, destino))
        .map_err(|x| format!("no se pudo guardar {}: {x}", destino.display()))
}

fn u16_le(b: &[u8], i: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes(
        b.get(i..i + 2)?.try_into().ok()?,
    )))
}

fn u32_le(b: &[u8], i: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?)).ok()
}

/// Saca `freedoom1.wad` de un zip (lee el directorio central; metodos 0 y 8). Sin dependencia de zip:
/// el release es un zip comun y miniz_oxide ya esta en el arbol.
fn extraer_wad(zip: &[u8]) -> Result<Vec<u8>, String> {
    let malo = || "el zip de Freedoom está roto".to_string();
    let fin = zip
        .windows(4)
        .rposition(|w| w == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(malo)?;
    let n = u16_le(zip, fin + 10).ok_or_else(malo)?;
    let mut p = u32_le(zip, fin + 16).ok_or_else(malo)?;
    for _ in 0..n {
        if zip.get(p..p + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err(malo());
        }
        let metodo = u16_le(zip, p + 10).ok_or_else(malo)?;
        let comprimido = u32_le(zip, p + 20).ok_or_else(malo)?;
        let largo_nombre = u16_le(zip, p + 28).ok_or_else(malo)?;
        let largo_extra = u16_le(zip, p + 30).ok_or_else(malo)?;
        let largo_coment = u16_le(zip, p + 32).ok_or_else(malo)?;
        let local = u32_le(zip, p + 42).ok_or_else(malo)?;
        let nombre = zip.get(p + 46..p + 46 + largo_nombre).ok_or_else(malo)?;
        p += 46 + largo_nombre + largo_extra + largo_coment;
        let nombre = String::from_utf8_lossy(nombre);
        if nombre.rsplit('/').next() != Some(NOMBRE_WAD) {
            continue;
        }
        if zip.get(local..local + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
            return Err(malo());
        }
        let ini = local
            + 30
            + u16_le(zip, local + 26).ok_or_else(malo)?
            + u16_le(zip, local + 28).ok_or_else(malo)?;
        let datos = zip.get(ini..ini + comprimido).ok_or_else(malo)?;
        // El nombre del zip solo se usa para elegir la entrada: nunca arma una ruta (el WAD se
        // guarda siempre como `NOMBRE_WAD` en la carpeta del juego), asi que `../` no escribe fuera.
        return match metodo {
            0 if datos.len() > MAX_WAD => {
                Err(format!("{NOMBRE_WAD} pasa del tope de {MAX_WAD} bytes"))
            }
            0 => Ok(datos.to_vec()),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(datos, MAX_WAD)
                .map_err(|x| format!("no se pudo descomprimir {NOMBRE_WAD}: {x:?}")),
            m => Err(format!(
                "el zip usa un método de compresión no soportado ({m})"
            )),
        };
    }
    Err(format!("el zip de Freedoom no trae {NOMBRE_WAD}"))
}

fn servir(carpeta: &Ruta, nombre: &str, tipo: &'static str) -> Response {
    match std::fs::read(dir_juego(carpeta).join(nombre)) {
        Ok(b) => (
            [
                (header::CONTENT_TYPE, tipo),
                (header::CACHE_CONTROL, "no-store"),
            ],
            b,
        )
            .into_response(),
        Err(_) => error(StatusCode::NOT_FOUND, "Freedoom todavía no está bajado"),
    }
}

async fn api_motor(State(e): State<Estado>) -> Response {
    servir(&e.carpeta, NOMBRE_MOTOR, "application/wasm")
}

async fn api_wad(State(e): State<Estado>) -> Response {
    servir(&e.carpeta, NOMBRE_WAD, "application/octet-stream")
}

// ---------------------------------------------------------------- partidas guardadas

fn archivo_partida(carpeta: &Ruta, id: u32) -> Option<PathBuf> {
    (id <= MAX_ID).then(|| {
        dir_juego(carpeta)
            .join("guardadas")
            .join(format!("partida-{id}.bin"))
    })
}

async fn api_listar(State(e): State<Estado>) -> Response {
    let filas: Vec<Value> = (0..=MAX_ID)
        .filter_map(|id| {
            let m = std::fs::metadata(archivo_partida(&e.carpeta, id)?).ok()?;
            let hace = m
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs();
            Some(json!({ "id": id, "bytes": m.len(), "modificada": hace }))
        })
        .collect();
    Json(filas).into_response()
}

async fn api_leer(State(e): State<Estado>, Path(id): Path<u32>) -> Response {
    match archivo_partida(&e.carpeta, id).map(std::fs::read) {
        Some(Ok(b)) => ([(header::CONTENT_TYPE, "application/octet-stream")], b).into_response(),
        Some(Err(_)) => error(StatusCode::NOT_FOUND, "no hay partida en ese espacio"),
        None => error(StatusCode::BAD_REQUEST, "espacio de partida fuera de rango"),
    }
}

async fn api_guardar(State(e): State<Estado>, Path(id): Path<u32>, cuerpo: Bytes) -> Response {
    let Some(ruta) = archivo_partida(&e.carpeta, id) else {
        return error(StatusCode::BAD_REQUEST, "espacio de partida fuera de rango");
    };
    if cuerpo.is_empty() || cuerpo.len() > MAX_PARTIDA {
        return error(StatusCode::BAD_REQUEST, "tamaño de partida fuera de rango");
    }
    let r = ruta
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .map_err(|x| x.to_string())
        .and_then(|()| escribir_atomico(&ruta, &cuerpo));
    match r {
        Ok(()) => Json(json!({ "ok": true, "bytes": cuerpo.len() })).into_response(),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x),
    }
}

// ---------------------------------------------------------------- licencias

async fn api_licencias() -> Response {
    Json(json!([
        {
            "nombre": "Freedoom 0.13.0 (el juego: niveles, imágenes y sonidos)",
            "licencia": "BSD-3-Clause",
            "codigo": "https://github.com/freedoom/freedoom/releases/tag/v0.13.0",
            "texto": LIC_FREEDOOM,
        },
        {
            "nombre": "doom.wasm v0.1.0 (el motor Doom compilado a WebAssembly)",
            "licencia": "GPL-2.0",
            "codigo": "https://github.com/jacobenget/doom.wasm/tree/v0.1.0 (commit 24bb772900cc16f4c62e28ff16ea2d80f99389e6)",
            "texto": LIC_MOTOR,
        },
    ]))
    .into_response()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Zip minimo de un solo archivo guardado sin comprimir (metodo 0), armado a mano.
    fn zip_de(nombre: &str, datos: &[u8]) -> Vec<u8> {
        let mut z = Vec::new();
        let n = u16::try_from(nombre.len()).unwrap().to_le_bytes();
        let largo = u32::try_from(datos.len()).unwrap().to_le_bytes();
        z.extend([0x50, 0x4b, 3, 4, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend(largo);
        z.extend(largo);
        z.extend(n);
        z.extend([0, 0]);
        z.extend(nombre.as_bytes());
        z.extend(datos);
        let cd = z.len();
        z.extend([
            0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]);
        z.extend(largo);
        z.extend(largo);
        z.extend(n);
        z.extend([0; 16]);
        z.extend(nombre.as_bytes());
        let tam_cd = z.len() - cd;
        z.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0]);
        z.extend(u32::try_from(tam_cd).unwrap().to_le_bytes());
        z.extend(u32::try_from(cd).unwrap().to_le_bytes());
        z.extend([0, 0]);
        z
    }

    #[test]
    fn extrae_el_wad_del_zip_y_rechaza_lo_roto() {
        let z = zip_de("freedoom-0.13.0/freedoom1.wad", b"IWADxyz");
        assert_eq!(extraer_wad(&z).unwrap(), b"IWADxyz");
        assert!(extraer_wad(&zip_de("freedoom-0.13.0/otro.wad", b"x")).is_err());
        assert!(extraer_wad(&z[..z.len() - 10]).is_err());
        assert!(extraer_wad(b"no es un zip").is_err());
    }

    /// S1: un nombre con `../` solo elige la entrada (en memoria); y una entrada que se expande de
    /// mas (zip bomba) se corta en `MAX_WAD`.
    #[test]
    fn zip_con_ruta_peligrosa_y_zip_bomba() {
        let z = zip_de("../../../Windows/freedoom1.wad", b"IWAD");
        assert_eq!(extraer_wad(&z).unwrap(), b"IWAD");
        let mut z = zip_de(
            "a/freedoom1.wad",
            &miniz_oxide::deflate::compress_to_vec(&vec![0u8; MAX_WAD + 1], 1),
        );
        // metodo 8 (deflate) en el directorio central; el encabezado local lo ignora `extraer_wad`
        let cd = z.windows(4).position(|w| w == [0x50, 0x4b, 1, 2]).unwrap();
        z[cd + 10] = 8;
        assert!(
            extraer_wad(&z)
                .unwrap_err()
                .contains("no se pudo descomprimir")
        );
    }

    #[test]
    fn verificar_exige_el_sha_fijado() {
        let sha = dei_carga::sha256_bytes(b"hola");
        assert!(verificar(b"hola", &sha, "x").is_ok());
        assert!(verificar(b"chau", &sha, "x").is_err());
    }

    #[test]
    fn los_espacios_de_partida_estan_acotados() {
        let c = Ruta::new("datos");
        assert!(archivo_partida(c, 0).is_some() && archivo_partida(c, MAX_ID).is_some());
        assert!(archivo_partida(c, MAX_ID + 1).is_none());
    }
}
