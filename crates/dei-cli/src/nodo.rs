// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei nodo`: nodo de calculo de la fase 1. Carga un bloque de capas y atiende PROTOCOLO v0
//! (`hola`, `asignar_bloque`, `abrir_sesion`, `cerrar_sesion`, `activaciones`).
//!
//! llama.cpp corre en un hilo propio (el `Motor` y las `SesionBloque` no cruzan hilos); las
//! tareas de red le mandan ordenes por un canal y esperan la respuesta.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dei_ggml::EntradaBloque;
use dei_red::datos::{a_bytes, de_bytes};
use dei_red::mensajes::{
    Activaciones, AsignarBloque, BloqueListo, ErrorMsg, Hola, Mensaje, Muestreo, Token,
};
use dei_red::transporte::cargar_o_crear_clave;
use dei_red::{Conexion, ErrorRed, Multiaddr, PeerId, Red};
use tokio::sync::oneshot;

use crate::muestreo::Muestreador;
use crate::transferencia::{self, TROZO};

type Resp<T> = oneshot::Sender<Result<T, ErrorMsg>>;

enum Orden {
    Cargar {
        ruta: PathBuf,
        capas: u32,
        es_ultimo: bool,
        contexto: u32,
        hilos: u32,
        precargar: bool,
        resp: Resp<u32>,
    },
    Abrir {
        sesion: Vec<u8>,
        muestreo: Option<Muestreo>,
        resp: Resp<()>,
    },
    Cerrar {
        sesion: Vec<u8>,
        resp: Resp<()>,
    },
    Avanzar {
        sesion: Vec<u8>,
        paso: u64,
        posicion: u32,
        oculto: Vec<f32>,
        lote_final: bool,
        resp: Resp<Salida>,
    },
}

enum Salida {
    Oculto(Vec<f32>),
    Token(u32),
    /// Lote intermedio del prefill en el ultimo nodo: no se muestrea.
    Nada,
}

impl Orden {
    fn fallar(self, e: ErrorMsg) {
        match self {
            Orden::Cargar { resp, .. } => drop(resp.send(Err(e))),
            Orden::Abrir { resp, .. } | Orden::Cerrar { resp, .. } => drop(resp.send(Err(e))),
            Orden::Avanzar { resp, .. } => drop(resp.send(Err(e))),
        }
    }
}

fn error(codigo: &str, detalle: impl std::fmt::Display) -> ErrorMsg {
    ErrorMsg {
        codigo: codigo.into(),
        detalle: detalle.to_string(),
    }
}

fn interno(e: impl std::fmt::Display) -> ErrorMsg {
    error("interno", e)
}

struct EstadoSesion<'m> {
    sesion: dei_ggml::SesionBloque<'m>,
    paso: u64,
    muestreador: Muestreador,
}

/// Hilo de llama.cpp: espera `Cargar` y despues atiende sesiones de ese unico bloque.
fn trabajar(rx: Receiver<Orden>, verbose: bool) {
    let motor = match crate::iniciar_motor(verbose) {
        Ok(m) => m,
        Err(e) => {
            rx.iter().for_each(|o| o.fallar(interno(&e)));
            return;
        }
    };
    let mut ordenes = rx.iter();
    let (modelo, es_ultimo, contexto, hilos) = loop {
        match ordenes.next() {
            None => return,
            Some(Orden::Cargar {
                ruta,
                capas,
                es_ultimo,
                contexto,
                hilos,
                precargar,
                resp,
            }) => {
                let cargado = motor
                    .cargar_modelo_con(&ruta, precargar)
                    .map_err(interno)
                    .and_then(|m| {
                        let info = m.info();
                        if info.capas == capas {
                            Ok((m, info.n_embd))
                        } else {
                            Err(interno(format!(
                                "el bloque tiene {} capas y el mensaje pide {capas}",
                                info.capas
                            )))
                        }
                    });
                match cargado {
                    Ok((m, n_embd)) => {
                        let _ = resp.send(Ok(n_embd));
                        break (m, es_ultimo, contexto, hilos);
                    }
                    Err(e) => {
                        let _ = resp.send(Err(e));
                    }
                }
            }
            Some(otra) => otra.fallar(interno("todavia no hay un bloque cargado")),
        }
    };
    let mut sesiones: HashMap<Vec<u8>, EstadoSesion<'_>> = HashMap::new();
    for orden in ordenes {
        match orden {
            Orden::Cargar { resp, .. } => {
                let _ = resp.send(Err(interno("ya hay un bloque cargado")));
            }
            Orden::Abrir {
                sesion,
                muestreo,
                resp,
            } => {
                let r = match sesiones.entry(sesion) {
                    Entry::Occupied(_) => Err(interno("la sesion ya existe")),
                    Entry::Vacant(hueco) => modelo
                        .abrir_bloque(&motor, contexto, hilos, es_ultimo)
                        .map_err(interno)
                        .map(|s| {
                            hueco.insert(EstadoSesion {
                                sesion: s,
                                paso: 0,
                                muestreador: Muestreador::nuevo(muestreo),
                            });
                        }),
                };
                let _ = resp.send(r);
            }
            Orden::Cerrar { sesion, resp } => {
                let r = sesiones
                    .remove(&sesion)
                    .map(|_| ())
                    .ok_or_else(|| error("sesion_desconocida", "no hay esa sesion"));
                let _ = resp.send(r);
            }
            Orden::Avanzar {
                sesion,
                paso,
                posicion,
                oculto,
                lote_final,
                resp,
            } => {
                let r = match sesiones.get_mut(&sesion) {
                    None => Err(error("sesion_desconocida", "no hay esa sesion")),
                    Some(e) if e.paso != paso => Err(error(
                        "paso_fuera_de_orden",
                        format!("se esperaba el paso {} y llego el {paso}", e.paso),
                    )),
                    Some(e) => {
                        let t = Instant::now();
                        let r = e.sesion.avanzar(EntradaBloque::Oculto(&oculto), posicion);
                        // T1.4: ms de calculo del bloque por paso (el desglose de la puerta 1).
                        eprintln!(
                            "calculo paso {paso} {:.4}",
                            t.elapsed().as_secs_f64() * 1000.0
                        );
                        r.map_err(interno).map(|s| {
                            e.paso += 1;
                            if !es_ultimo {
                                Salida::Oculto(s.oculto)
                            } else if lote_final {
                                Salida::Token(e.muestreador.elegir(&s.logits))
                            } else {
                                Salida::Nada
                            }
                        })
                    }
                };
                let _ = resp.send(r);
            }
        }
    }
}

struct Asignacion {
    desde: u32,
    hasta: u32,
    ruta: PathBuf,
    bytes: u64,
    salida: bool,
    siguiente: Option<String>,
    dim: u32,
}

/// Demora artificial solo para pruebas (T1.7): L/2 (+- V/2 uniforme) por cada mensaje que el nodo
/// recibe de la red y por cada mensaje que envia por la conexion que atiende. Asi cada enlace
/// entrante suma un RTT de ~L. No cambia el protocolo ni el orden (la espera es en linea, antes de
/// procesar o de enviar). Con la cadena coordinador -> n1 -> n2: n1 demora el enlace coordinador-n1
/// y n2 el enlace n1-n2 (el reenvio de n1 a n2 y el token de vuelta no demoran en n1, sino en n2),
/// o sea un ciclo completo suma N*L con N nodos. Sin soporte de demora en el coordinador.
#[derive(Clone, Copy, Default)]
pub struct Demora {
    pub latencia_ms: f64,
    pub variacion_ms: f64,
}

impl Demora {
    fn media_ms(self) -> f64 {
        let u: f64 = rand::random();
        (self.latencia_ms / 2.0 + (u - 0.5) * self.variacion_ms).max(0.0)
    }

    async fn esperar(self) {
        if self.latencia_ms > 0.0 || self.variacion_ms > 0.0 {
            esperar_exacto(Duration::from_secs_f64(self.media_ms() / 1000.0)).await;
        }
    }
}

/// El timer de Windows redondea los sleeps hacia arriba (~15,6 ms): se duerme hasta ~18 ms antes
/// del plazo y el resto se espera cediendo el hilo.
/// shortcut: espera activa en el ultimo tramo, es solo para pruebas; cambiar si deja de serlo.
async fn esperar_exacto(d: Duration) {
    const TIMER: Duration = Duration::from_millis(18);
    let plazo = Instant::now() + d;
    if d > TIMER {
        tokio::time::sleep(d - TIMER).await;
    }
    while Instant::now() < plazo {
        tokio::task::yield_now().await;
    }
}

struct Nodo {
    demora: Demora,
    red: Arc<Red>,
    ordenes: Sender<Orden>,
    hilos: u32,
    precargar: bool,
    /// Carpeta donde se guardan los bloques que baja del coordinador (T1.11).
    bloques: Option<PathBuf>,
    asignacion: Mutex<Option<Arc<Asignacion>>>,
    /// Stream hacia el nodo siguiente, abierto en el primer reenvio.
    siguiente: tokio::sync::Mutex<Option<Conexion>>,
}

fn hola() -> Mensaje {
    Mensaje::Hola(Hola {
        implementacion: format!("dei {}", env!("CARGO_PKG_VERSION")),
        roles: vec!["calculo".into()],
        // Sin lectura de la RAM del equipo todavia (ver reporte T1.3).
        ram_util_bytes: 0,
        perfil: None,
        modelos: vec![],
        latido_ms: 1000,
    })
}

/// Existe, y su sha256 es el pedido (`hash_distinto` / `sin_modelo`); devuelve su tamano.
fn verificar_bloque(ruta: &Path, sha256: &str) -> Result<u64, ErrorMsg> {
    let bytes = std::fs::metadata(ruta)
        .map_err(|e| error("sin_modelo", format!("{}: {e}", ruta.display())))?
        .len();
    let real = dei_carga::sha256_archivo(ruta).map_err(interno)?;
    if !real.eq_ignore_ascii_case(sha256) {
        return Err(error(
            "hash_distinto",
            format!(
                "{}: el sha256 es {real} y el plan dice {sha256}",
                ruta.display()
            ),
        ));
    }
    Ok(bytes)
}

impl Nodo {
    async fn pedir<T>(&self, orden: impl FnOnce(Resp<T>) -> Orden) -> Result<T, ErrorMsg> {
        let (tx, rx) = oneshot::channel();
        self.ordenes
            .send(orden(tx))
            .map_err(|_| interno("el hilo de llama.cpp termino"))?;
        rx.await
            .map_err(|_| interno("el hilo de llama.cpp termino"))?
    }

    async fn asignar(&self, c: &mut Conexion, a: AsignarBloque) -> Result<BloqueListo, ErrorMsg> {
        if a.embedding {
            return Err(interno("este nodo no hace el embedding (fase 1)"));
        }
        if a.hasta < a.desde {
            return Err(interno("hasta < desde"));
        }
        // Sin `ruta` el bloque se baja a la carpeta de bloques (T1.11); con `ruta`, fase 1.
        let (ruta, a_bajar) = match (&a.ruta, &self.bloques) {
            (Some(r), _) => (PathBuf::from(r), None),
            (None, Some(carpeta)) => {
                let nombre = transferencia::nombre_valido(&a.modelo.id)?;
                (carpeta.join(nombre), Some(carpeta.clone()))
            }
            (None, None) => {
                return Err(error(
                    "sin_modelo",
                    "falta `ruta` y el nodo no tiene --bloques para bajar el bloque",
                ));
            }
        };
        // Repetir la misma asignacion (otra corrida del coordinador) no recarga nada.
        if let Some(previa) = self.asignacion.lock().map_err(interno)?.as_ref() {
            let igual = (previa.desde, previa.hasta, previa.salida) == (a.desde, a.hasta, a.salida)
                && previa.ruta == ruta
                && previa.siguiente == a.siguiente;
            return if igual {
                Ok(BloqueListo {
                    desde: a.desde,
                    hasta: a.hasta,
                    bytes_cargados: previa.bytes,
                    ms_carga: 0.0,
                })
            } else {
                Err(interno("ya hay otro bloque asignado a este nodo"))
            };
        }
        let bytes = if let Some(carpeta) = a_bajar {
            // `obtener` ya verifica el sha256 del archivo completo.
            transferencia::obtener(c, &carpeta, &a.modelo.id, &a.modelo.sha256, TROZO).await?
        } else {
            let (r, sha) = (ruta.clone(), a.modelo.sha256.clone());
            tokio::task::spawn_blocking(move || verificar_bloque(&r, &sha))
                .await
                .map_err(interno)??
        };
        let t = Instant::now();
        let (hilos, precargar) = (self.hilos, self.precargar);
        let n_embd = self
            .pedir(|resp| Orden::Cargar {
                ruta: ruta.clone(),
                capas: a.hasta - a.desde + 1,
                es_ultimo: a.salida,
                contexto: a.contexto_max,
                hilos,
                precargar,
                resp,
            })
            .await?;
        *self.asignacion.lock().map_err(interno)? = Some(Arc::new(Asignacion {
            desde: a.desde,
            hasta: a.hasta,
            ruta,
            bytes,
            salida: a.salida,
            siguiente: a.siguiente,
            dim: n_embd,
        }));
        Ok(BloqueListo {
            desde: a.desde,
            hasta: a.hasta,
            bytes_cargados: bytes,
            ms_carga: t.elapsed().as_secs_f64() * 1000.0,
        })
    }

    /// `activaciones` -> `token` (ultimo nodo), o reenvio al siguiente y vuelta de su `token`.
    async fn activar(&self, a: Activaciones) -> Result<Option<Mensaje>, ErrorMsg> {
        let asig = self
            .asignacion
            .lock()
            .map_err(interno)?
            .clone()
            .ok_or_else(|| interno("no hay un bloque asignado"))?;
        if a.dim != asig.dim {
            return Err(interno(format!(
                "dim {} y el bloque trabaja con {}",
                a.dim, asig.dim
            )));
        }
        let oculto = de_bytes(&a.datos, &a.formato).map_err(interno)?;
        if oculto.len() != a.n_tokens as usize * a.dim as usize {
            return Err(interno(format!(
                "{} valores para {} tokens de dim {}",
                oculto.len(),
                a.n_tokens,
                a.dim
            )));
        }
        let lote_final = a.ultimo.unwrap_or(true);
        let (sesion, paso, posicion) = (a.sesion.clone(), a.paso, a.posicion);
        let salida = self
            .pedir(|resp| Orden::Avanzar {
                sesion,
                paso,
                posicion,
                oculto,
                lote_final,
                resp,
            })
            .await?;
        match salida {
            Salida::Nada => Ok(None),
            Salida::Token(id) => Ok(Some(Mensaje::Token(Token {
                sesion: a.sesion,
                paso: a.paso,
                id,
            }))),
            Salida::Oculto(v) => {
                let dir = asig
                    .siguiente
                    .as_deref()
                    .filter(|_| !asig.salida)
                    .ok_or_else(|| interno("no es el ultimo bloque y no tiene `siguiente`"))?;
                let datos = a_bytes(&v, &a.formato).map_err(interno)?;
                self.reenviar(dir, Activaciones { datos, ..a }, lote_final)
                    .await
            }
        }
    }

    /// Reenvia al nodo siguiente y, si era el ultimo lote, devuelve el `token` que el vuelve.
    async fn reenviar(
        &self,
        dir: &str,
        a: Activaciones,
        espera_token: bool,
    ) -> Result<Option<Mensaje>, ErrorMsg> {
        let mut guardia = self.siguiente.lock().await;
        if guardia.is_none() {
            *guardia = Some(self.conectar_siguiente(dir).await.map_err(interno)?);
        }
        let c = guardia
            .as_mut()
            .ok_or_else(|| interno("sin conexion al siguiente"))?;
        let r = Self::ida_y_vuelta(c, a, espera_token).await;
        // Si el siguiente se cayo, la conexion vieja no sirve mas: se reabre en el proximo pedido.
        if r.is_err() {
            *guardia = None;
        }
        r
    }

    async fn ida_y_vuelta(
        c: &mut Conexion,
        a: Activaciones,
        espera_token: bool,
    ) -> Result<Option<Mensaje>, ErrorMsg> {
        c.enviar(Mensaje::Activaciones(a)).await.map_err(interno)?;
        if !espera_token {
            return Ok(None);
        }
        match c.recibir().await.map_err(interno)? {
            Some(Mensaje::Token(t)) => Ok(Some(Mensaje::Token(t))),
            Some(Mensaje::Error(e)) => Err(e),
            otro => Err(interno(format!(
                "el siguiente respondio {otro:?} en vez de un token"
            ))),
        }
    }

    /// `siguiente` es un PeerId ya conectado o una multiaddr con `/p2p/<PeerId>` (fase 1).
    async fn conectar_siguiente(&self, dir: &str) -> Result<Conexion, ErrorRed> {
        let peer = if let Ok(m) = dir.parse::<Multiaddr>() {
            self.red.conectar(m).await?
        } else {
            dir.parse::<PeerId>()
                .map_err(|e| ErrorRed::Transporte(format!("siguiente invalido {dir:?}: {e}")))?
        };
        let mut c = self.red.abrir(peer).await?;
        c.enviar(hola()).await?;
        match c.recibir().await? {
            Some(Mensaje::Hola(_)) => Ok(c),
            otro => Err(ErrorRed::Inesperado(format!(
                "se esperaba hola del siguiente, llego {otro:?}"
            ))),
        }
    }

    async fn responder(&self, c: &mut Conexion, m: Mensaje) -> Option<Mensaje> {
        let r: Result<Option<Mensaje>, ErrorMsg> = match m {
            Mensaje::Hola(_) => Ok(Some(hola())),
            Mensaje::AsignarBloque(a) => self
                .asignar(c, a)
                .await
                .map(|b| Some(Mensaje::BloqueListo(b))),
            Mensaje::AbrirSesion(s) => self
                .pedir(|resp| Orden::Abrir {
                    sesion: s.sesion,
                    muestreo: s.muestreo,
                    resp,
                })
                .await
                .map(|()| None),
            Mensaje::CerrarSesion(s) => self
                .pedir(|resp| Orden::Cerrar {
                    sesion: s.sesion,
                    resp,
                })
                .await
                .map(|()| None),
            Mensaje::Activaciones(a) => self.activar(a).await,
            Mensaje::Latido(_) => Ok(None),
            Mensaje::Error(e) => {
                eprintln!(
                    "nodo: el otro lado informa error {}: {}",
                    e.codigo, e.detalle
                );
                Ok(None)
            }
            otro => Err(interno(format!(
                "mensaje no soportado por el nodo: {otro:?}"
            ))),
        };
        r.unwrap_or_else(|e| Some(Mensaje::Error(e)))
    }
}

async fn atender(nodo: Arc<Nodo>, mut c: Conexion) -> Result<(), ErrorRed> {
    loop {
        match c.recibir().await {
            Ok(None) => return c.cerrar().await,
            Ok(Some(m)) => {
                nodo.demora.esperar().await;
                if let Some(r) = nodo.responder(&mut c, m).await {
                    nodo.demora.esperar().await;
                    c.enviar(r).await?;
                }
            }
            Err(ErrorRed::Version { remota, local }) => {
                // PROTOCOLO seccion 8: `error` con codigo `version` y cerrar.
                c.enviar(Mensaje::Error(error(
                    "version",
                    format!("version mayor {remota} no soportada (local {local})"),
                )))
                .await?;
                return c.cerrar().await;
            }
            Err(e) => return Err(e),
        }
    }
}

/// `dei nodo --escuchar <multiaddr> --clave <archivo>`: corre hasta Ctrl+C.
// Combinacion de T1.10 (relay) y T1.11 (bloques): 8 argumentos. Deuda: agruparlos en una estructura de opciones.
#[allow(clippy::too_many_arguments)]
pub fn ejecutar(
    escuchar: Option<&str>,
    relay: Option<&str>,
    clave: &Path,
    hilos: u32,
    precargar: bool,
    bloques: Option<PathBuf>,
    verbose: bool,
    demora: Demora,
) -> Result<(), String> {
    if !(demora.latencia_ms.is_finite() && demora.latencia_ms >= 0.0)
        || !(demora.variacion_ms.is_finite() && demora.variacion_ms >= 0.0)
    {
        return Err("--latencia-artificial-ms y --variacion-ms tienen que ser numeros >= 0".into());
    }
    let hilos = crate::hilos_efectivos(hilos);
    let parsear = |t: &str| {
        t.parse::<Multiaddr>()
            .map_err(|e| format!("multiaddr invalida {t:?}: {e}"))
    };
    let dir = escuchar.map(parsear).transpose()?;
    let relay = relay.map(parsear).transpose()?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let clave = cargar_o_crear_clave(clave).map_err(|e| e.to_string())?;
        let red = Arc::new(Red::iniciar(clave, false).map_err(|e| e.to_string())?);
        if let Some(dir) = dir {
            let real = red.escuchar(dir).await.map_err(|e| e.to_string())?;
            eprintln!("escuchando en {real}/p2p/{}", red.peer_id);
        }
        if let Some(relay) = relay {
            let circuito = red.reservar(relay).await.map_err(|e| e.to_string())?;
            // libp2p ya agrega /p2p/<PeerId propio> a la direccion de circuito.
            eprintln!("escuchando en {circuito}");
        }
        let mut entrantes = red.aceptar().map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        std::thread::spawn(move || trabajar(rx, verbose));
        let nodo = Arc::new(Nodo {
            demora,
            red,
            ordenes: tx,
            hilos,
            precargar,
            bloques,
            asignacion: Mutex::new(None),
            siguiente: tokio::sync::Mutex::new(None),
        });
        let servir = async {
            while let Some((_, c)) = entrantes.recv().await {
                let nodo = nodo.clone();
                tokio::spawn(async move {
                    if let Err(e) = atender(nodo, c).await {
                        eprintln!("nodo: conexion terminada con error: {e}");
                    }
                });
            }
        };
        tokio::select! {
            () = servir => {}
            _ = tokio::signal::ctrl_c() => {}
        }
        Ok(())
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// Nodo sin hilo de llama.cpp: alcanza para `hola`, que se contesta sin tocar el motor.
    async fn rtts_de_hola(demora: Demora, n: usize) -> Vec<f64> {
        let dir = tempfile::tempdir().unwrap();
        let red = |f: &str| {
            Arc::new(
                Red::iniciar(cargar_o_crear_clave(&dir.path().join(f)).unwrap(), false).unwrap(),
            )
        };
        let (a, b) = (red("a"), red("b"));
        let dir_a = a
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap();
        let mut entrantes = a.aceptar().unwrap();
        let (tx, _rx) = channel();
        let nodo = Arc::new(Nodo {
            demora,
            red: a.clone(),
            ordenes: tx,
            hilos: 1,
            precargar: true,
            bloques: None,
            asignacion: Mutex::new(None),
            siguiente: tokio::sync::Mutex::new(None),
        });
        tokio::spawn(async move {
            while let Some((_, c)) = entrantes.recv().await {
                tokio::spawn(atender(nodo.clone(), c));
            }
        });
        let peer = b.conectar(dir_a).await.unwrap();
        let mut c = b.abrir(peer).await.unwrap();
        let mut v = Vec::new();
        for _ in 0..n {
            let t = Instant::now();
            c.enviar(hola()).await.unwrap();
            assert!(matches!(c.recibir().await.unwrap(), Some(Mensaje::Hola(_))));
            v.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        v
    }

    fn media_y_desvio(v: &[f64]) -> (f64, f64) {
        let m = v.iter().sum::<f64>() / v.len() as f64;
        let var = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64;
        (m, var.sqrt())
    }

    #[tokio::test]
    async fn la_demora_suma_un_rtt_de_l_por_enlace() {
        let n = 40;
        let (base, _) = media_y_desvio(&rtts_de_hola(Demora::default(), n).await);
        let con_l = rtts_de_hola(
            Demora {
                latencia_ms: 40.0,
                variacion_ms: 0.0,
            },
            n,
        )
        .await;
        let (m, d) = media_y_desvio(&con_l);
        eprintln!("RTT base {base:.2} ms; con L=40: {m:.2} ms (desvio {d:.2})");
        assert!((m - base - 40.0).abs() <= 3.0, "sube {:.2} ms", m - base);
        let con_v = rtts_de_hola(
            Demora {
                latencia_ms: 40.0,
                variacion_ms: 20.0,
            },
            n,
        )
        .await;
        let (m, d) = media_y_desvio(&con_v);
        eprintln!("con L=40 V=20: {m:.2} ms (desvio {d:.2})");
        // El desvio de V=0 es solo del reloj y la red local; el de V=20 (dos esperas uniformes de ancho 20) es ~8 ms.
        assert!((m - base - 40.0).abs() <= 5.0, "sube {:.2} ms", m - base);
        assert!(d > 1.0, "desvio {d:.2}");
    }

    #[test]
    fn bloque_con_sha256_distinto_da_hash_distinto_y_sin_archivo_sin_modelo() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("b.gguf");
        std::fs::write(&ruta, b"contenido").unwrap();
        let real = dei_carga::sha256_archivo(&ruta).unwrap();
        assert_eq!(verificar_bloque(&ruta, &real.to_uppercase()).unwrap(), 9);
        let e = verificar_bloque(&ruta, &"0".repeat(64)).unwrap_err();
        assert_eq!(e.codigo, "hash_distinto");
        assert!(e.detalle.contains(&real), "{}", e.detalle);
        let e = verificar_bloque(&dir.path().join("no-existe"), &real).unwrap_err();
        assert_eq!(e.codigo, "sin_modelo");
    }
}
