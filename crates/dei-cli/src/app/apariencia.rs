// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K6: apariencia de la pagina (tema, colores, fuente, tamano e imagen de fondo propia). Se guarda
//! dentro de `ajustes.json` (clave `apariencia`); la imagen se copia a la carpeta de datos y la
//! sirve `/api/apariencia/imagen`.

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Estado, error, guardar_ajustes, leer_ajustes};

/// Una imagen de fondo pesa decenas de KB a pocos MB; mas que esto no es un fondo.
const MAX_IMAGEN: usize = 10 << 20;
const MAX_OSCURECER: u8 = 90;
const TEMAS: [&str; 3] = ["claro", "oscuro", "personalizado"];
const FUENTES: [&str; 4] = ["sistema", "inter", "space-grotesk", "mono"];
const TAMANOS: [&str; 3] = ["normal", "grande", "muy-grande"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Apariencia {
    /// `claro`, `oscuro` o `personalizado`.
    pub tema: String,
    /// Color de fondo y de acento del tema personalizado (`#rrggbb`).
    pub fondo: String,
    pub acento: String,
    /// Extension de la imagen de fondo guardada (`png`, `jpg`, `webp`, `gif`); vacio = sin imagen.
    pub imagen: String,
    /// Cambia en cada subida: la pagina lo usa para no mostrar la imagen vieja del cache.
    pub imagen_v: u64,
    /// Cuanto se oscurece la imagen (0 a 90 %) para que el texto se lea.
    pub oscurecer: u8,
    /// `sistema`, `inter`, `space-grotesk` o `mono`.
    pub fuente: String,
    /// `normal`, `grande` o `muy-grande`.
    pub tamano: String,
}

impl Default for Apariencia {
    fn default() -> Self {
        Self {
            tema: "claro".into(),
            fondo: "#D6D6D1".into(),
            acento: "#0F766E".into(),
            imagen: String::new(),
            imagen_v: 0,
            oscurecer: 40,
            fuente: "sistema".into(),
            tamano: "normal".into(),
        }
    }
}

fn color_valido(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn validar(a: &Apariencia) -> Result<(), String> {
    if !TEMAS.contains(&a.tema.as_str()) {
        return Err("el tema tiene que ser claro, oscuro o personalizado".into());
    }
    if !color_valido(&a.fondo) || !color_valido(&a.acento) {
        return Err("los colores tienen que ser del estilo #1c1d21".into());
    }
    if !FUENTES.contains(&a.fuente.as_str()) {
        return Err("fuente desconocida".into());
    }
    if !TAMANOS.contains(&a.tamano.as_str()) {
        return Err("tamaño de texto desconocido".into());
    }
    if a.oscurecer > MAX_OSCURECER {
        return Err(format!("oscurecer va de 0 a {MAX_OSCURECER} %"));
    }
    if !["", "png", "jpg", "webp", "gif"].contains(&a.imagen.as_str()) {
        return Err("tipo de imagen desconocido".into());
    }
    Ok(())
}

/// Extension segun los primeros bytes (no se confia en el nombre ni en el `Content-Type`).
/// SVG no se acepta: puede llevar scripts.
fn extension_de(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("gif")
    } else {
        None
    }
}

fn tipo_de(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/gif",
    }
}

fn archivo_imagen(ext: &str) -> String {
    format!("fondo-personal.{ext}")
}

pub(super) fn rutas() -> Router<Estado> {
    Router::new()
        .route("/api/apariencia", get(api_leer).post(api_fijar))
        .route(
            "/api/apariencia/imagen",
            get(api_imagen)
                .post(api_subir)
                .layer(DefaultBodyLimit::max(MAX_IMAGEN + 1024)),
        )
        .route("/api/apariencia/imagen/quitar", post(api_quitar))
}

async fn api_leer(State(e): State<Estado>) -> Response {
    Json(leer_ajustes(&e.carpeta).apariencia).into_response()
}

/// Cambia tema, colores, fuente, tamano y oscurecimiento; la imagen solo la tocan sus endpoints.
async fn api_fijar(State(e): State<Estado>, Json(nueva): Json<Apariencia>) -> Response {
    if let Err(m) = validar(&nueva) {
        return error(StatusCode::BAD_REQUEST, m);
    }
    let mut aj = leer_ajustes(&e.carpeta);
    aj.apariencia = Apariencia {
        imagen: aj.apariencia.imagen,
        imagen_v: aj.apariencia.imagen_v,
        ..nueva
    };
    match guardar_ajustes(&e.carpeta, &aj) {
        Ok(()) => Json(aj.apariencia).into_response(),
        Err(m) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

async fn api_subir(State(e): State<Estado>, cuerpo: Bytes) -> Response {
    let Some(ext) = extension_de(&cuerpo) else {
        return error(
            StatusCode::BAD_REQUEST,
            "la imagen tiene que ser PNG, JPG, WEBP o GIF",
        );
    };
    let r = (|| -> Result<Apariencia, String> {
        let mut aj = leer_ajustes(&e.carpeta);
        std::fs::create_dir_all(&e.carpeta).map_err(|x| x.to_string())?;
        let tmp = e.carpeta.join("fondo-personal.tmp");
        std::fs::write(&tmp, &cuerpo).map_err(|x| x.to_string())?;
        std::fs::rename(&tmp, e.carpeta.join(archivo_imagen(ext))).map_err(|x| x.to_string())?;
        if !aj.apariencia.imagen.is_empty() && aj.apariencia.imagen != ext {
            let _ = std::fs::remove_file(e.carpeta.join(archivo_imagen(&aj.apariencia.imagen)));
        }
        aj.apariencia.imagen = ext.into();
        aj.apariencia.imagen_v = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| u64::try_from(d.as_millis()).unwrap_or(1));
        guardar_ajustes(&e.carpeta, &aj)?;
        Ok(aj.apariencia)
    })();
    match r {
        Ok(a) => Json(a).into_response(),
        Err(m) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

async fn api_quitar(State(e): State<Estado>) -> Response {
    let mut aj = leer_ajustes(&e.carpeta);
    if !aj.apariencia.imagen.is_empty() {
        let _ = std::fs::remove_file(e.carpeta.join(archivo_imagen(&aj.apariencia.imagen)));
    }
    aj.apariencia.imagen.clear();
    match guardar_ajustes(&e.carpeta, &aj) {
        Ok(()) => Json(json!({"imagen": ""})).into_response(),
        Err(m) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

async fn api_imagen(State(e): State<Estado>) -> Response {
    let ext = leer_ajustes(&e.carpeta).apariencia.imagen;
    // `ext` sale de la lista validada: no hay forma de pedir otra ruta.
    match (
        ext.is_empty(),
        std::fs::read(e.carpeta.join(archivo_imagen(&ext))),
    ) {
        (false, Ok(b)) => (
            [
                (header::CONTENT_TYPE, tipo_de(&ext)),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            b,
        )
            .into_response(),
        _ => error(StatusCode::NOT_FOUND, "no hay imagen de fondo"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colores_y_listas_se_validan() {
        assert!(validar(&Apariencia::default()).is_ok());
        for c in ["#fff", "D6D6D1", "#GGGGGG", "#D6D6D1 ", "url(x)"] {
            assert!(!color_valido(c), "{c}");
        }
        let malo = |f: fn(&mut Apariencia)| {
            let mut a = Apariencia::default();
            f(&mut a);
            assert!(validar(&a).is_err());
        };
        malo(|a| a.tema = "neon".into());
        malo(|a| a.fondo = "rojo".into());
        malo(|a| a.fuente = "Comic Sans".into());
        malo(|a| a.tamano = "gigante".into());
        malo(|a| a.oscurecer = 91);
        malo(|a| a.imagen = "svg".into());
    }

    #[test]
    fn el_tipo_sale_de_los_bytes() {
        assert_eq!(extension_de(b"\x89PNG\r\n\x1a\nxxxx"), Some("png"));
        assert_eq!(extension_de(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(extension_de(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(extension_de(b"GIF89a.."), Some("gif"));
        assert_eq!(extension_de(b"<svg onload=alert(1)>"), None);
        assert_eq!(extension_de(b""), None);
    }
}
