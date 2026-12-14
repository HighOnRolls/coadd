// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.17: un miembro usa el modelo. Protocolo `/dei/pedido-usuario/1` (PROTOCOLO.md seccion 5.7).
//!
//! * Coordinador (`servir`): acepta pedidos de chat por libp2p y los mete en la misma cola FIFO
//!   que la API local del anfitrion (el canal de `Trabajo`). Un pedido por miembro a la vez.
//! * Miembro (`dei app`): `reenviador` convierte la API local `/v1/*` de la app en pedidos al
//!   coordinador. La app usa una identidad propia (`identidad-usuario.key`), distinta de la del
//!   nodo: dos procesos con el mismo PeerId se pisarian en el relay.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use dei_red::mensajes::{ErrorMsg, FinChat, Mensaje, PedidoChat, TrozoChat};
use dei_red::transporte::{cargar_clave_red, cargar_o_crear_clave};
use dei_red::{Conexion, ErrorRed, Multiaddr, PeerId, Red};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::api::{
    Aplicado, ErrorApi, Evento, Pedido, TIPO_CALENTANDO, TIPO_PREPARANDO, Timings, Topes, Trabajo,
    validar,
};

/// Espera del primer mensaje de un stream recien abierto.
const ESPERA_PEDIDO: Duration = Duration::from_secs(30);
/// Maximo sin recibir nada del coordinador (incluye la espera en la cola de otros pedidos).
const ESPERA_TROZO: Duration = Duration::from_secs(600);
const ESPERA_CONEXION: Duration = Duration::from_secs(20);

// ---------------------------------------------------------------- errores en el cable

/// Codigo de `error` para un `ErrorApi` (la `detalle` es el mensaje).
fn codigo_de(e: &ErrorApi) -> &'static str {
    // K3a: los dos 503 "todavia no" llevan su propio codigo en el cable.
    match e.tipo {
        TIPO_PREPARANDO => return "preparando",
        TIPO_CALENTANDO => return "calentando",
        _ => {}
    }
    match e.estado {
        400 => "pedido_invalido",
        429 => "pedido_en_curso",
        503 => "no_disponible",
        _ => "interno",
    }
}

fn error_de(codigo: &str, detalle: String) -> ErrorApi {
    match codigo {
        "pedido_invalido" => ErrorApi::pedido_invalido(detalle),
        "pedido_en_curso" => ErrorApi {
            estado: 429,
            tipo: "rate_limit_error",
            mensaje: detalle,
        },
        "no_disponible" => ErrorApi::nodo_caido(detalle),
        "preparando" => ErrorApi {
            estado: 503,
            tipo: TIPO_PREPARANDO,
            mensaje: detalle,
        },
        "calentando" => ErrorApi {
            estado: 503,
            tipo: TIPO_CALENTANDO,
            mensaje: detalle,
        },
        _ => ErrorApi::interno(detalle),
    }
}

fn por_red(e: &ErrorRed) -> ErrorApi {
    ErrorApi::interno(e.to_string())
}

// ---------------------------------------------------------------- coordinador

/// Un pedido en curso por miembro: se libera al soltar la guardia (termine como termine).
struct Guardia {
    en_curso: Arc<Mutex<HashSet<PeerId>>>,
    peer: PeerId,
}

impl Guardia {
    fn tomar(en_curso: &Arc<Mutex<HashSet<PeerId>>>, peer: PeerId) -> Result<Self, ErrorApi> {
        let nuevo = en_curso
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(peer);
        if !nuevo {
            return Err(ErrorApi {
                estado: 429,
                tipo: "rate_limit_error",
                mensaje: "ya tenés un pedido en curso: esperá a que termine antes de mandar otro"
                    .into(),
            });
        }
        Ok(Self {
            en_curso: en_curso.clone(),
            peer,
        })
    }
}

impl Drop for Guardia {
    fn drop(&mut self) {
        self.en_curso
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.peer);
    }
}

/// Paso de arranque en curso (K3a); vacio = la red ya esta lista. Se acepta el protocolo desde
/// que arranca el coordinador y, mientras no esta listo, se contesta con un error tipado.
pub type Preparacion = Arc<Mutex<String>>;

pub fn fijar_paso(p: &Preparacion, paso: &str) {
    *p.lock().unwrap_or_else(PoisonError::into_inner) = paso.to_string();
}

/// Empieza a aceptar pedidos de miembros; los `Trabajo` salen por `trabajos`.
pub fn servir(
    red: &Red,
    trabajos: mpsc::Sender<Trabajo>,
    calentando: Arc<AtomicBool>,
    preparacion: Preparacion,
    topes: Topes,
) -> Result<(), String> {
    let mut entrantes = red.aceptar_usuario().map_err(|e| e.to_string())?;
    let en_curso = Arc::new(Mutex::new(HashSet::new()));
    tokio::spawn(async move {
        while let Some((peer, c)) = entrantes.recv().await {
            tokio::spawn(atender(
                peer,
                c,
                trabajos.clone(),
                calentando.clone(),
                preparacion.clone(),
                topes,
                en_curso.clone(),
            ));
        }
    });
    Ok(())
}

async fn atender(
    peer: PeerId,
    mut c: Conexion,
    trabajos: mpsc::Sender<Trabajo>,
    calentando: Arc<AtomicBool>,
    preparacion: Preparacion,
    topes: Topes,
    en_curso: Arc<Mutex<HashSet<PeerId>>>,
) {
    let cuerpo = match tokio::time::timeout(ESPERA_PEDIDO, c.recibir()).await {
        Ok(Ok(Some(Mensaje::PedidoChat(p)))) => p.cuerpo,
        Ok(Ok(Some(otro))) => {
            let e = ErrorApi::pedido_invalido(format!("se esperaba pedido_chat, llego {otro:?}"));
            let _ = c.enviar(mensaje_error(&e)).await;
            return;
        }
        _ => return,
    };
    let r = responder(
        peer,
        &mut c,
        &cuerpo,
        &trabajos,
        &calentando,
        &preparacion,
        topes,
        &en_curso,
    )
    .await;
    match r {
        Ok(()) => eprintln!("usuario {peer}: pedido atendido"),
        Err(e) => {
            eprintln!(
                "usuario {peer}: pedido rechazado o con error: {}",
                e.mensaje
            );
            let _ = c.enviar(mensaje_error(&e)).await;
        }
    }
    let _ = c.cerrar().await;
}

fn mensaje_error(e: &ErrorApi) -> Mensaje {
    Mensaje::Error(ErrorMsg {
        codigo: codigo_de(e).into(),
        detalle: e.mensaje.clone(),
    })
}

#[allow(clippy::too_many_arguments)]
async fn responder(
    peer: PeerId,
    c: &mut Conexion,
    cuerpo: &str,
    trabajos: &mpsc::Sender<Trabajo>,
    calentando: &AtomicBool,
    preparacion: &Preparacion,
    topes: Topes,
    en_curso: &Arc<Mutex<HashSet<PeerId>>>,
) -> Result<(), ErrorApi> {
    let _guardia = Guardia::tomar(en_curso, peer)?;
    estado_de_arranque(preparacion, calentando)?;
    // K3a: un `max_tokens` o `contexto_max` sobre el tope no se rechaza: `atender` los acota y
    // el fin del pedido dice que valores aplico.
    let pedido = validar(cuerpo.as_bytes())?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let id = format!("usuario-{:016x}", rand::random::<u64>());
    eprintln!("usuario {peer}: pedido {id} en cola");
    // El canal es FIFO: este `send` espera su turno detras de los pedidos anteriores.
    trabajos
        .send(Trabajo {
            pedido,
            id,
            eventos: tx,
            topes: Some(topes),
        })
        .await
        .map_err(|_| ErrorApi::interno("el trabajador de DEI ya no está"))?;
    loop {
        match rx.recv().await {
            Some(Evento::Texto(texto)) => c
                .enviar(Mensaje::TrozoChat(TrozoChat { texto }))
                .await
                .map_err(|e| por_red(&e))?,
            Some(Evento::Fin {
                razon,
                n_prompt,
                n_generados,
                timings,
                aplicado,
            }) => {
                return c
                    .enviar(Mensaje::FinChat(FinChat {
                        razon: razon.into(),
                        n_prompt,
                        n_generados,
                        prompt_ms: timings.prompt_ms,
                        generacion_ms: timings.generacion_ms,
                        tok_s: timings.tok_s,
                        max_tokens_aplicado: aplicado.max_tokens,
                        contexto_aplicado: aplicado.contexto_max,
                        descartados: aplicado.descartados,
                        soporta_pensar: aplicado.soporta_pensar,
                    }))
                    .await
                    .map_err(|e| por_red(&e));
            }
            Some(Evento::Error(e)) => return Err(e),
            None => return Err(ErrorApi::interno("la generación se cortó sin terminar")),
        }
    }
}

/// Error tipado si la red todavia no puede atender (K3a); `Ok` si esta lista.
fn estado_de_arranque(preparacion: &Preparacion, calentando: &AtomicBool) -> Result<(), ErrorApi> {
    let paso = preparacion
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if !paso.is_empty() {
        return Err(ErrorApi::preparando(&paso));
    }
    if calentando.load(Ordering::Relaxed) {
        return Err(ErrorApi::calentando());
    }
    Ok(())
}

// ---------------------------------------------------------------- miembro (dei app)

/// Conexion de la app con el coordinador; la `Red` se crea con el primer pedido.
pub struct Cliente {
    carpeta: PathBuf,
    red: tokio::sync::Mutex<Option<Arc<Red>>>,
}

impl Cliente {
    pub fn nuevo(carpeta: PathBuf) -> Self {
        Self {
            carpeta,
            red: tokio::sync::Mutex::new(None),
        }
    }

    /// (relays en orden, coordinador) de `invitacion.json`.
    fn destino(&self) -> Result<(Vec<String>, PeerId), ErrorApi> {
        let sin_red = || {
            ErrorApi::nodo_caido("todavía no te uniste a una red: pegá tu invitación en la página")
        };
        let t =
            std::fs::read_to_string(self.carpeta.join("invitacion.json")).map_err(|_| sin_red())?;
        let j: Value = serde_json::from_str(&t)
            .map_err(|e| ErrorApi::interno(format!("invitacion.json roto: {e}")))?;
        let campo = |k: &str| j[k].as_str().map(String::from).ok_or_else(sin_red);
        let coord = campo("coordinador")?
            .parse::<PeerId>()
            .map_err(|e| ErrorApi::interno(format!("coordinador inválido: {e}")))?;
        // T3.19: `relays` son los alternativos; una invitacion vieja no los trae.
        let mut relays = vec![campo("relay")?];
        relays.extend(
            j["relays"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r.as_str().map(String::from)),
        );
        Ok((relays, coord))
    }

    async fn red(&self) -> Result<Arc<Red>, ErrorApi> {
        let mut g = self.red.lock().await;
        if let Some(r) = g.as_ref() {
            return Ok(r.clone());
        }
        let falla = |m: String| ErrorApi::interno(m);
        let clave = cargar_o_crear_clave(&self.carpeta.join("identidad-usuario.key"))
            .map_err(|e| falla(e.to_string()))?;
        let psk =
            cargar_clave_red(&self.carpeta.join("red.psk")).map_err(|e| falla(e.to_string()))?;
        // R3: los relays que la invitacion marca como abiertos van sin pnet (como en `unirme`);
        // sin esto la app de un miembro no llega al coordinador por un relay abierto que no es el compilado.
        if let Some(a) = std::fs::read_to_string(self.carpeta.join("invitacion.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|j| j["abiertos"].as_array().cloned())
        {
            let abiertos: Vec<dei_red::Multiaddr> =
                a.iter().filter_map(|x| x.as_str()?.parse().ok()).collect();
            dei_red::transporte::fijar_relays_abiertos(&abiertos);
        }
        let r = Arc::new(
            Red::iniciar_con(clave, false, None, false, Some(psk))
                .map_err(|e| falla(e.to_string()))?,
        );
        *g = Some(r.clone());
        Ok(r)
    }

    async fn conectar(&self) -> Result<Conexion, ErrorApi> {
        let (relays, coord) = self.destino()?;
        let red = self.red().await?;
        let sin_red = |e: String| {
            // Un anfitrion de una version anterior (o recien arrancando) no registra el protocolo.
            if e.contains("does not support") {
                return ErrorApi::preparando(
                    "el anfitrión todavía no acepta pedidos de usuarios: está arrancando o es de una versión anterior",
                );
            }
            ErrorApi::nodo_caido(format!(
                "no se pudo hablar con el coordinador de la red ({e}): revisá internet y que el anfitrión esté prendido"
            ))
        };
        // T3.19: se prueba cada relay de la invitación, en orden.
        let mut ultimo = "sin respuesta".to_string();
        let mut conectado = false;
        for relay in &relays {
            let dir: Multiaddr =
                format!("{relay}/p2p-circuit/p2p/{coord}")
                    .parse()
                    .map_err(|e| {
                        ErrorApi::interno(format!("dirección del coordinador inválida: {e}"))
                    })?;
            match tokio::time::timeout(ESPERA_CONEXION, red.conectar(dir)).await {
                Ok(Ok(_)) => {
                    conectado = true;
                    break;
                }
                Ok(Err(e)) => ultimo = e.to_string(),
                Err(_) => ultimo = "sin respuesta".into(),
            }
        }
        if !conectado {
            return Err(sin_red(ultimo));
        }
        red.abrir_usuario(coord)
            .await
            .map_err(|e| sin_red(e.to_string()))
    }
}

/// JSON del pedido ya validado, para mandarlo por el cable.
fn cuerpo_json(p: &Pedido) -> String {
    json!({
        "messages": p.mensajes.iter().map(|(r, t)| json!({"role": r, "content": t})).collect::<Vec<_>>(),
        "max_tokens": p.max_tokens,
        "temperature": p.temperatura,
        "top_p": p.top_p,
        "seed": p.semilla,
        "stop": p.stop,
        "stream": p.stream,
        "chat_template_kwargs": {"enable_thinking": p.pensar},
        "contexto_max": p.contexto_max,
    })
    .to_string()
}

/// Canal de `Trabajo` para `api::Estado` de la app: cada trabajo va al coordinador en su propia
/// tarea (el coordinador es quien serializa y quien dice "ya tenés un pedido en curso").
pub fn reenviador(cliente: Arc<Cliente>) -> mpsc::Sender<Trabajo> {
    let (tx, mut rx) = mpsc::channel::<Trabajo>(1);
    tokio::spawn(async move {
        while let Some(t) = rx.recv().await {
            let cliente = cliente.clone();
            tokio::spawn(async move {
                if let Err(e) = pedir(&cliente, &t).await {
                    let _ = t.eventos.send(Evento::Error(e));
                }
            });
        }
    });
    tx
}

async fn pedir(cliente: &Cliente, t: &Trabajo) -> Result<(), ErrorApi> {
    let mut c = cliente.conectar().await?;
    c.enviar(Mensaje::PedidoChat(PedidoChat {
        cuerpo: cuerpo_json(&t.pedido),
    }))
    .await
    .map_err(|e| por_red(&e))?;
    loop {
        let m = tokio::time::timeout(ESPERA_TROZO, c.recibir())
            .await
            .map_err(|_| ErrorApi::nodo_caido("el coordinador no contesta"))?
            .map_err(|e| ErrorApi::nodo_caido(e.to_string()))?;
        match m {
            Some(Mensaje::TrozoChat(x)) => {
                let _ = t.eventos.send(Evento::Texto(x.texto));
            }
            Some(Mensaje::FinChat(f)) => {
                let _ = t.eventos.send(Evento::Fin {
                    razon: if f.razon == "length" {
                        "length"
                    } else {
                        "stop"
                    },
                    n_prompt: f.n_prompt,
                    n_generados: f.n_generados,
                    timings: Timings {
                        prompt_ms: f.prompt_ms,
                        generacion_ms: f.generacion_ms,
                        tok_s: f.tok_s,
                    },
                    aplicado: Aplicado {
                        max_tokens: f.max_tokens_aplicado,
                        contexto_max: f.contexto_aplicado,
                        descartados: f.descartados,
                        soporta_pensar: f.soporta_pensar,
                    },
                });
                return Ok(());
            }
            Some(Mensaje::Error(e)) => return Err(error_de(&e.codigo, e.detalle)),
            Some(otro) => {
                return Err(ErrorApi::interno(format!(
                    "el coordinador mandó algo inesperado: {otro:?}"
                )));
            }
            None => {
                return Err(ErrorApi::nodo_caido(
                    "el coordinador cerró la conexión sin terminar la respuesta",
                ));
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn el_cuerpo_que_viaja_se_valida_igual_que_el_original() {
        let original =
            br#"{"messages":[{"role":"system","content":"s"},{"role":"user","content":"hola"}],
            "max_tokens":32,"temperature":0.5,"top_p":0.9,"seed":7,"stop":["x"],"stream":true,
            "chat_template_kwargs":{"enable_thinking":false},"contexto_max":4096}"#;
        let p = validar(original).unwrap();
        assert_eq!(validar(cuerpo_json(&p).as_bytes()).unwrap(), p);
        // Sin campos opcionales tambien vuelve igual (los `null` se leen como ausentes).
        let p = validar(br#"{"messages":[{"role":"user","content":"hola"}]}"#).unwrap();
        assert_eq!(validar(cuerpo_json(&p).as_bytes()).unwrap(), p);
    }

    #[test]
    fn los_errores_ida_y_vuelta_conservan_estado_y_mensaje() {
        for e in [
            ErrorApi::preparando("paso 2 de 3: cargando el modelo"),
            ErrorApi::calentando(),
            ErrorApi::pedido_invalido("a"),
            ErrorApi::nodo_caido("b"),
            ErrorApi::interno("c"),
            error_de("pedido_en_curso", "d".into()),
        ] {
            let vuelta = error_de(codigo_de(&e), e.mensaje.clone());
            assert_eq!(
                (vuelta.estado, vuelta.tipo, vuelta.mensaje),
                (e.estado, e.tipo, e.mensaje)
            );
        }
    }

    #[test]
    fn mientras_se_prepara_o_calienta_el_error_es_tipado() {
        let paso: Preparacion = Arc::new(Mutex::new(String::new()));
        let cal = AtomicBool::new(false);
        assert!(estado_de_arranque(&paso, &cal).is_ok());
        fijar_paso(&paso, "paso 2 de 3: cargando el modelo");
        let e = estado_de_arranque(&paso, &cal).unwrap_err();
        assert_eq!((e.estado, e.tipo), (503, TIPO_PREPARANDO));
        assert!(e.mensaje.contains("paso 2 de 3"), "{}", e.mensaje);
        assert!(!e.mensaje.to_lowercase().contains("internet"));
        fijar_paso(&paso, "");
        cal.store(true, Ordering::Relaxed);
        assert_eq!(
            estado_de_arranque(&paso, &cal).unwrap_err().tipo,
            TIPO_CALENTANDO
        );
    }

    #[test]
    fn un_miembro_no_puede_tener_dos_pedidos_y_se_libera_al_terminar() {
        let en_curso = Arc::new(Mutex::new(HashSet::new()));
        let (a, b) = (PeerId::random(), PeerId::random());
        let g = Guardia::tomar(&en_curso, a).unwrap();
        let e = Guardia::tomar(&en_curso, a).err().unwrap();
        assert_eq!(e.estado, 429);
        assert!(e.mensaje.contains("ya tenés un pedido en curso"));
        let _otro = Guardia::tomar(&en_curso, b).unwrap();
        drop(g);
        assert!(Guardia::tomar(&en_curso, a).is_ok());
    }
}
