// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K4: API de la pagina para la recepcionista y las conversaciones guardadas (solo loopback,
//! detras del mismo filtro `solo_propio` que el resto de `/api/*`).

use axum::Json;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Estado, error, memoria_proceso};
use crate::conversaciones::{
    Conversacion, ORIGEN_RECEPCIONISTA, ORIGEN_RED, Turno, armar_pedido, id_valido,
};
use crate::recepcionista::{Fase, PRESENTACION, TAMANO};

const MAX_TEXTO: usize = 20_000;
/// Tope del Markdown que se importa de una vez (todas las conversaciones juntas).
const MAX_IMPORTAR: usize = 64 << 20;

pub(super) fn rutas() -> Router<Estado> {
    Router::new()
        .route("/api/recepcionista", get(api_estado))
        .route("/api/recepcionista/reintentar", post(api_reintentar))
        .route("/api/recepcionista/chat", post(api_chat))
        .route("/api/conversaciones", get(api_listar))
        .route("/api/conversaciones/borrar-todas", post(api_borrar_todas))
        .route("/api/conversaciones/preparar", post(api_preparar))
        .route("/api/conversaciones/turno", post(api_turno))
        .route("/api/conversaciones/markdown", get(api_markdown_todas))
        .route("/api/conversaciones/{id}/markdown", get(api_markdown))
        .route(
            "/api/conversaciones/importar",
            post(api_importar).layer(DefaultBodyLimit::max(MAX_IMPORTAR)),
        )
        .route("/api/conversaciones/{id}", get(api_leer))
}

async fn api_estado(State(e): State<Estado>) -> Response {
    let (fase, fallo) = match e.recepcionista.fase() {
        Fase::Pendiente => ("pendiente", None),
        Fase::Bajando => ("bajando", None),
        Fase::Lista => ("lista", None),
        Fase::Fallo(m) => ("fallo", Some(m)),
    };
    Json(json!({
        "fase": fase,
        "error": fallo,
        "bajados": e.recepcionista.bajados(),
        "total": TAMANO,
        "presentacion": PRESENTACION,
        "memoria_app_mb": memoria_proceso(std::process::id()).map(|b| b / 1_000_000),
        "medidas": e.recepcionista.medidas(),
    }))
    .into_response()
}

async fn api_reintentar(State(e): State<Estado>) -> Response {
    e.recepcionista.reintentar();
    Json(json!({})).into_response()
}

#[derive(Deserialize)]
struct PedidoChat {
    id: Option<String>,
    texto: String,
}

#[allow(clippy::result_large_err)] // la respuesta HTTP de error se devuelve tal cual
fn texto_valido(t: &str) -> Result<&str, Response> {
    let t = t.trim();
    if t.is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "el mensaje está vacío"));
    }
    if t.chars().count() > MAX_TEXTO {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "el mensaje es demasiado largo",
        ));
    }
    Ok(t)
}

#[allow(clippy::result_large_err)]
fn id_opcional(id: &Option<String>) -> Result<Option<&str>, Response> {
    match id.as_deref() {
        None | Some("") => Ok(None),
        Some(i) if id_valido(i) => Ok(Some(i)),
        Some(_) => Err(error(
            StatusCode::BAD_REQUEST,
            "id de conversación inválido",
        )),
    }
}

async fn api_chat(State(e): State<Estado>, Json(p): Json<PedidoChat>) -> Response {
    let texto = match texto_valido(&p.texto) {
        Ok(t) => t.to_string(),
        Err(r) => return r,
    };
    let id = match id_opcional(&p.id) {
        Ok(i) => i.map(String::from),
        Err(r) => return r,
    };
    if e.recepcionista.fase() != Fase::Lista {
        return error(
            StatusCode::CONFLICT,
            "la recepcionista todavía se está bajando: esperá a que termine",
        );
    }
    let r = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let mut turnos = match &id {
            Some(i) => e.conversaciones.leer(i)?.turnos,
            None => vec![Turno::nuevo("assistant", PRESENTACION)],
        };
        turnos.push(Turno::nuevo("user", &texto));
        let s = e.recepcionista.responder(&turnos)?;
        if s.texto.is_empty() {
            return Err("la recepcionista no escribió nada; probá de nuevo".into());
        }
        let previos = [Turno::nuevo("assistant", PRESENTACION)];
        let c = e.conversaciones.agregar_turno(
            id.as_deref(),
            ORIGEN_RECEPCIONISTA,
            &previos,
            &texto,
            &s.texto,
        )?;
        Ok(json!({"id": c.id, "respuesta": s.texto, "tok_s": s.tok_s(), "ms_prompt": s.ms_prompt}))
    })
    .await;
    match r {
        Ok(Ok(j)) => Json(j).into_response(),
        Ok(Err(m)) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

async fn api_listar(State(e): State<Estado>) -> Response {
    let l = tokio::task::spawn_blocking(move || e.conversaciones.listar())
        .await
        .unwrap_or_default();
    let v: Vec<Value> = l
        .iter()
        .map(|c| {
            json!({"id": c.id, "titulo": c.titulo, "origen": c.origen, "actualizada": c.actualizada,
                "turnos": c.turnos.len(), "con_resumen": !c.resumen.is_empty()})
        })
        .collect();
    Json(v).into_response()
}

async fn api_leer(State(e): State<Estado>, Path(id): Path<String>) -> Response {
    match tokio::task::spawn_blocking(move || e.conversaciones.leer(&id)).await {
        Ok(Ok(c)) => Json(c).into_response(),
        Ok(Err(m)) => error(StatusCode::NOT_FOUND, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

async fn api_borrar_todas(State(e): State<Estado>) -> Response {
    match tokio::task::spawn_blocking(move || e.conversaciones.borrar_todas()).await {
        Ok(Ok(n)) => Json(json!({"borradas": n})).into_response(),
        Ok(Err(m)) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

#[derive(Deserialize)]
struct PedidoPreparar {
    id: Option<String>,
    texto: String,
    contexto_max: usize,
    /// K5: `false` ignora el resumen guardado (ajuste de la pagina).
    #[serde(default = "si")]
    usar_resumen: bool,
}

fn si() -> bool {
    true
}

/// Los mensajes que la pagina manda a la red: la conversacion entera, o resumen + ultimos turnos.
async fn api_preparar(State(e): State<Estado>, Json(p): Json<PedidoPreparar>) -> Response {
    let texto = match texto_valido(&p.texto) {
        Ok(t) => t.to_string(),
        Err(r) => return r,
    };
    let id = match id_opcional(&p.id) {
        Ok(i) => i.map(String::from),
        Err(r) => return r,
    };
    let r = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let c = match &id {
            Some(i) => e.conversaciones.leer(i)?,
            None => Conversacion::vacia(ORIGEN_RED),
        };
        let mut c = c;
        if !p.usar_resumen {
            c.resumen.clear();
        }
        // 10 % de margen: la estimacion de tokens no es la del tokenizador de la red.
        let pedido = armar_pedido(&c, &texto, p.contexto_max / 10 * 9);
        let mensajes: Vec<Value> = pedido
            .mensajes
            .iter()
            .map(|t| json!({"role": t.rol, "content": t.contenido}))
            .collect();
        Ok(json!({"mensajes": mensajes, "usando_resumen": pedido.usando_resumen}))
    })
    .await;
    match r {
        Ok(Ok(j)) => Json(j).into_response(),
        Ok(Err(m)) => error(StatusCode::NOT_FOUND, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

#[derive(Deserialize)]
struct PedidoTurno {
    id: Option<String>,
    usuario: String,
    asistente: String,
}

/// Guarda un turno del chat de la red y pide a la recepcionista que actualice el resumen.
async fn api_turno(State(e): State<Estado>, Json(p): Json<PedidoTurno>) -> Response {
    let id = match id_opcional(&p.id) {
        Ok(i) => i.map(String::from),
        Err(r) => return r,
    };
    let r = tokio::task::spawn_blocking(move || {
        let c = e.conversaciones.agregar_turno(
            id.as_deref(),
            ORIGEN_RED,
            &[],
            p.usuario.trim(),
            p.asistente.trim(),
        )?;
        e.recepcionista
            .resumir_en_segundo_plano(e.conversaciones.clone(), c.id.clone());
        Ok::<_, String>(c.id)
    })
    .await;
    match r {
        Ok(Ok(id)) => Json(json!({"id": id})).into_response(),
        Ok(Err(m)) => error(StatusCode::INTERNAL_SERVER_ERROR, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

fn markdown_respuesta(texto: String) -> Response {
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "text/markdown; charset=utf-8",
        )],
        texto,
    )
        .into_response()
}

/// K6: una conversacion como Markdown (titulo, fecha, turnos `## Vos` / `## Coadd`).
async fn api_markdown(State(e): State<Estado>, Path(id): Path<String>) -> Response {
    match tokio::task::spawn_blocking(move || e.conversaciones.leer(&id)).await {
        Ok(Ok(c)) => markdown_respuesta(crate::conversaciones::a_markdown(&c)),
        Ok(Err(m)) => error(StatusCode::NOT_FOUND, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}

/// K6: todas, una detras de otra en un solo archivo (la importacion las separa por titulo).
async fn api_markdown_todas(State(e): State<Estado>) -> Response {
    let todas = tokio::task::spawn_blocking(move || e.conversaciones.listar())
        .await
        .unwrap_or_default();
    markdown_respuesta(
        todas
            .iter()
            .map(crate::conversaciones::a_markdown)
            .collect::<Vec<_>>()
            .join(
                "
",
            ),
    )
}

#[derive(Deserialize)]
struct PedidoImportar {
    texto: String,
}

/// K6: importa el Markdown de `a_markdown` (o uno editado a mano); siempre como conversaciones
/// nuevas, nunca pisa una existente.
async fn api_importar(State(e): State<Estado>, Json(p): Json<PedidoImportar>) -> Response {
    let r = tokio::task::spawn_blocking(move || {
        let convs = crate::conversaciones::desde_markdown(&p.texto);
        if convs.is_empty() {
            return Err("no encontré conversaciones en el archivo: busco un título (# …) y turnos                         con `## Vos` y `## Coadd`"
                .to_string());
        }
        e.conversaciones.importar(convs)
    })
    .await;
    match r {
        Ok(Ok(ids)) => Json(json!({"importadas": ids.len(), "ids": ids})).into_response(),
        Ok(Err(m)) => error(StatusCode::BAD_REQUEST, m),
        Err(x) => error(StatusCode::INTERNAL_SERVER_ERROR, x.to_string()),
    }
}
