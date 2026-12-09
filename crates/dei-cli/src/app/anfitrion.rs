// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K6: el anfitrion chatea con su propia red desde la app. Si en esta carpeta de datos hay una red
//! creada y la app no se unio a ninguna como miembro (`invitacion.json`), `/v1/*` se reenvia tal
//! cual a la API del coordinador local (el puerto de `puerto-api.txt`). Sin unirse, sin tocar el
//! protocolo; el resto (ajustes, guardado, resumen de la recepcionista) es el mismo chat.

use std::io::Read;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tokio_stream::wrappers::ReceiverStream;

use super::Estado;
use crate::api::ErrorApi;

/// Un pedido de chat con contexto largo pesa unos cientos de KB; mas que esto no es un chat.
const MAX_PEDIDO: usize = 16 << 20;
/// shortcut: tope de una hora por respuesta; subirlo si algun modelo tarda mas.
const MAX_ESPERA: Duration = Duration::from_secs(3600);

/// Puerto del coordinador de la red que creo esta app, si esta app no es miembro de otra.
pub(super) fn puerto_del_anfitrion(e: &super::Interno) -> Option<u16> {
    if e.carpeta.join("invitacion.json").is_file() {
        return None;
    }
    let (_, _, dir) = crate::crear::red_creada(&e.carpeta)?;
    Some(
        std::fs::read_to_string(dir.join(crate::crear::ARCHIVO_PUERTO_API))
            .ok()
            .and_then(|t| t.trim().parse::<u16>().ok())
            .unwrap_or(8080),
    )
}

/// Capa sobre las rutas `/v1/*` de la app: si hay red propia, van al coordinador local.
pub(super) async fn desvio(State(e): State<Estado>, req: Request, next: Next) -> Response {
    if !req.uri().path().starts_with("/v1/") {
        return next.run(req).await;
    }
    match puerto_del_anfitrion(&e) {
        Some(puerto) => reenviar(puerto, req).await,
        None => next.run(req).await,
    }
}

fn falla(mensaje: impl Into<String>) -> Response {
    ErrorApi {
        estado: StatusCode::BAD_GATEWAY.as_u16(),
        tipo: "server_error",
        mensaje: mensaje.into(),
    }
    .into_response()
}

type Cabecera = Result<(u16, Option<String>), String>;

/// Hace el pedido (bloqueante) y va pasando el cuerpo por `tx` a medida que llega, para que el
/// streaming (SSE) del coordinador llegue trozo a trozo y no al final.
fn pedir(
    puerto: u16,
    ruta: &str,
    cuerpo: Option<(&str, &[u8])>,
    cab: tokio::sync::oneshot::Sender<Cabecera>,
    tx: &tokio::sync::mpsc::Sender<Result<Bytes, std::io::Error>>,
) {
    let ag: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(MAX_ESPERA))
        .build()
        .into();
    let url = format!("http://127.0.0.1:{puerto}{ruta}");
    let r = match cuerpo {
        Some((tipo, b)) => ag.post(url).header("Content-Type", tipo).send(b),
        None => ag.get(url).call(),
    };
    let mut r = match r {
        Ok(r) => r,
        Err(x) => {
            let _ = cab.send(Err(format!(
                "no se pudo hablar con el coordinador de tu red (puerto {puerto}): {x}"
            )));
            return;
        }
    };
    let tipo = r
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if cab.send(Ok((r.status().as_u16(), tipo))).is_err() {
        return;
    }
    let mut lector = r.body_mut().as_reader();
    let mut buf = [0u8; 4096];
    loop {
        match lector.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                // Si la pagina se fue, el canal se cerro: se deja de leer.
                if tx
                    .blocking_send(Ok(Bytes::copy_from_slice(&buf[..n])))
                    .is_err()
                {
                    break;
                }
            }
            Err(x) => {
                let _ = tx.blocking_send(Err(x));
                break;
            }
        }
    }
}

async fn reenviar(puerto: u16, req: Request) -> Response {
    let (partes, cuerpo) = req.into_parts();
    let bytes = match axum::body::to_bytes(cuerpo, MAX_PEDIDO).await {
        Ok(b) => b,
        Err(_) => {
            return ErrorApi::pedido_invalido("el pedido es demasiado grande").into_response();
        }
    };
    let ruta = partes
        .uri
        .path_and_query()
        .map_or("/", |p| p.as_str())
        .to_string();
    let tipo = partes
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_string();
    let es_post = partes.method == axum::http::Method::POST;
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    let (cab_tx, cab_rx) = tokio::sync::oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let c = es_post.then_some((tipo.as_str(), &bytes[..]));
        pedir(puerto, &ruta, c, cab_tx, &tx);
    });
    match cab_rx.await {
        Ok(Ok((estado, tipo))) => {
            let mut r = Response::new(Body::from_stream(ReceiverStream::new(rx)));
            *r.status_mut() = StatusCode::from_u16(estado).unwrap_or(StatusCode::BAD_GATEWAY);
            if let Some(t) = tipo.and_then(|t| header::HeaderValue::from_str(&t).ok()) {
                r.headers_mut().insert(header::CONTENT_TYPE, t);
            }
            r.headers_mut().insert(
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("no-cache"),
            );
            r
        }
        Ok(Err(m)) => falla(m),
        Err(_) => falla("el reenvío al coordinador se cortó"),
    }
}
