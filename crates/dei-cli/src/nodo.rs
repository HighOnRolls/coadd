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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dei_ggml::EntradaBloque;
use dei_ggml::expertos::Prefetch;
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
    /// Ultima orden recibida para esta sesion (T1.18: liberacion por inactividad).
    ultima: Instant,
}

/// Hilo de llama.cpp: espera `Cargar` y despues atiende sesiones de ese unico bloque.
fn trabajar(
    rx: Receiver<Orden>,
    verbose: bool,
    sin_repack: bool,
    flash_attn: dei_ggml::PoliticaFlash,
    prefetch_expertos: usize,
    inactividad: Duration,
    vivas: Arc<AtomicUsize>,
) {
    let motor = match crate::iniciar_motor_repack(verbose, sin_repack, flash_attn) {
        Ok(m) => m,
        Err(e) => {
            rx.iter().for_each(|o| o.fallar(interno(&e)));
            return;
        }
    };
    // T2.4: un `Cargar` con sesiones o bloque ya cargados (reasignacion a un respaldo) descarta
    // las sesiones y el bloque viejos y vuelve a empezar con el nuevo.
    let mut pendiente: Option<Orden> = None;
    loop {
        let (modelo, es_ultimo, contexto, hilos, ruta_bloque) = loop {
            match pendiente.take().or_else(|| rx.recv().ok()) {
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
                            break (m, es_ultimo, contexto, hilos, ruta);
                        }
                        Err(e) => {
                            let _ = resp.send(Err(e));
                        }
                    }
                }
                Some(otra) => otra.fallar(interno("todavia no hay un bloque cargado")),
            }
        };
        // T1.32: con `--prefetch-expertos M` el nodo registra el ruteo y, en el tiempo quieto entre
        // pasos, lee del disco los M expertos mas usados por capa. Si no se puede armar, sigue sin.
        let prefetch = (prefetch_expertos > 0)
            .then(|| Prefetch::nuevo(&ruta_bloque, prefetch_expertos))
            .and_then(|r| {
                r.map_err(|e| eprintln!("prefetch de expertos desactivado: {e}"))
                    .ok()
            });
        // E3c: con `--lote-expertos` el callback pide de a lotes los expertos elegidos de cada capa.
        let lote = dei_ggml::expertos::MapaExpertos::leer(&ruta_bloque)
            .map_err(|e| eprintln!("lote de expertos desactivado: {e}"))
            .ok()
            .and_then(|m| dei_ggml::lote::Lote::nuevo(m, dei_ggml::lote::modo_actual()))
            .map(Arc::new);
        let mut sesiones: HashMap<Vec<u8>, EstadoSesion<'_>> = HashMap::new();
        // Se despierta cada tanto aunque no lleguen ordenes, para barrer sesiones vencidas.
        let barrido = inactividad.clamp(Duration::from_millis(10), Duration::from_secs(1));
        loop {
            let orden = match rx.recv_timeout(barrido) {
                Ok(o) => o,
                Err(RecvTimeoutError::Timeout) => {
                    liberar_vencidas(&mut sesiones, inactividad, |e| e.ultima, &vivas);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            match orden {
                Orden::Cargar { .. } => {
                    pendiente = Some(orden);
                    break;
                }
                Orden::Abrir {
                    sesion,
                    muestreo,
                    resp,
                } => {
                    let r = match sesiones.entry(sesion) {
                        Entry::Occupied(_) => Err(interno("la sesion ya existe")),
                        Entry::Vacant(hueco) => modelo
                            .abrir_bloque_con(
                                &motor,
                                contexto,
                                hilos,
                                es_ultimo,
                                prefetch.as_ref().map(Prefetch::registro),
                                lote.clone(),
                            )
                            .map_err(interno)
                            .map(|s| {
                                hueco.insert(EstadoSesion {
                                    sesion: s,
                                    paso: 0,
                                    muestreador: Muestreador::nuevo(muestreo),
                                    ultima: Instant::now(),
                                });
                            }),
                    };
                    let _ = resp.send(r);
                }
                Orden::Cerrar { sesion, resp } => {
                    if let Some(l) = &lote {
                        use std::sync::atomic::Ordering::Relaxed;
                        let e = &l.estadisticas;
                        eprintln!(
                            "lote-expertos: pedidos {} rangos {} bytes {} fallos {}",
                            e.pedidos.load(Relaxed),
                            e.rangos.load(Relaxed),
                            e.bytes.load(Relaxed),
                            e.fallos.load(Relaxed)
                        );
                    }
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
                            e.ultima = Instant::now();
                            if let Some(p) = &prefetch {
                                p.detener();
                            }
                            let t = Instant::now();
                            let r = con_actividad_al_terminar(&mut e.ultima, || {
                                e.sesion.avanzar(EntradaBloque::Oculto(&oculto), posicion)
                            });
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
                    if let Some(p) = &prefetch {
                        p.disparar();
                    }
                }
            }
            liberar_vencidas(&mut sesiones, inactividad, |e| e.ultima, &vivas);
        }
        vivas.store(0, std::sync::atomic::Ordering::Relaxed);
        if pendiente.is_none() {
            return;
        }
    }
}

/// Corre un paso y refresca `ultima` al terminar: un paso mas largo que la inactividad no debe
/// liberar su propia sesion (T3.13, hallazgo de T2.20).
fn con_actividad_al_terminar<R>(ultima: &mut Instant, paso: impl FnOnce() -> R) -> R {
    let r = paso();
    *ultima = Instant::now();
    r
}

/// Saca de `sesiones` las que llevan mas de `inactividad` sin actividad (libera su KV) y
/// publica en `vivas` cuantas quedan.
fn liberar_vencidas<V>(
    sesiones: &mut HashMap<Vec<u8>, V>,
    inactividad: Duration,
    ultima: impl Fn(&V) -> Instant,
    vivas: &AtomicUsize,
) {
    let antes = sesiones.len();
    sesiones.retain(|_, v| ultima(v).elapsed() < inactividad);
    if sesiones.len() != antes {
        eprintln!(
            "nodo: {} sesion(es) liberadas por inactividad",
            antes - sesiones.len()
        );
    }
    vivas.store(sesiones.len(), Ordering::Relaxed);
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

/// T3.21: `siguiente` = `<relay>/p2p-circuit/p2p/<par>`; devuelve esa direccion y despues la misma por
/// cada relay propio (sin repetir). Una direccion sin `/p2p-circuit` queda sola.
fn alternativas_salto(siguiente: &Multiaddr, relays: &[Multiaddr]) -> Vec<Multiaddr> {
    let mut v = vec![siguiente.clone()];
    let texto = siguiente.to_string();
    let Some((_, cola)) = texto.split_once("/p2p-circuit/") else {
        return v;
    };
    for r in relays {
        if let Ok(alt) = format!("{r}/p2p-circuit/{cola}").parse::<Multiaddr>()
            && !v.contains(&alt)
        {
            v.push(alt);
        }
    }
    v
}

struct Nodo {
    demora: Demora,
    red: Arc<Red>,
    ordenes: Sender<Orden>,
    hilos: u32,
    precargar: bool,
    /// T3.5: tope de RAM en bytes; rechaza bloques cuya memoria privada no entra.
    tope_ram: Option<u64>,
    /// Verificar el bloque entero aunque haya un `.verificado` vigente (T2.2).
    verificar_siempre: bool,
    /// Carpeta donde se guardan los bloques que baja del coordinador (T1.11).
    bloques: Option<PathBuf>,
    asignacion: Mutex<Option<Arc<Asignacion>>>,
    /// Stream hacia el nodo siguiente, abierto en el primer reenvio.
    siguiente: tokio::sync::Mutex<Option<Conexion>>,
    /// T3.21: los relays de la invitacion de este nodo (para armar alternativas del salto al siguiente).
    relays: Vec<Multiaddr>,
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
/// Si ya se verifico y no cambio, no lo relee (T2.2).
fn verificar_bloque(ruta: &Path, sha256: &str, siempre: bool) -> Result<u64, ErrorMsg> {
    let bytes = std::fs::metadata(ruta)
        .map_err(|e| error("sin_modelo", format!("{}: {e}", ruta.display())))?
        .len();
    let (real, como) = dei_carga::verificar_sha256(ruta, sha256, siempre).map_err(interno)?;
    if !real.eq_ignore_ascii_case(sha256) {
        return Err(error(
            "hash_distinto",
            format!(
                "{}: el sha256 es {real} y el plan dice {sha256}",
                ruta.display()
            ),
        ));
    }
    match como {
        dei_carga::Verificacion::Recordada => eprintln!("bloque verificado (recordado)"),
        dei_carga::Verificacion::Leida(s) => {
            eprintln!("bloque verificado (leido entero, {s:.1} s)")
        }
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
        // Repetir la misma asignacion (otra corrida del coordinador) no recarga nada. Una distinta
        // (T2.4: pasar a un respaldo) reemplaza a la anterior.
        if let Some(previa) = self.asignacion.lock().map_err(interno)?.as_ref()
            && (previa.desde, previa.hasta, previa.salida) == (a.desde, a.hasta, a.salida)
            && previa.ruta == ruta
            && previa.siguiente == a.siguiente
        {
            return Ok(BloqueListo {
                desde: a.desde,
                hasta: a.hasta,
                bytes_cargados: previa.bytes,
                ms_carga: 0.0,
            });
        }
        let bytes = if let Some(carpeta) = a_bajar {
            // `obtener` ya verifica el sha256 del archivo completo.
            transferencia::obtener(c, &carpeta, &a.modelo.id, &a.modelo.sha256, TROZO).await?
        } else {
            let (r, sha, siempre) = (
                ruta.clone(),
                a.modelo.sha256.clone(),
                self.verificar_siempre,
            );
            tokio::task::spawn_blocking(move || verificar_bloque(&r, &sha, siempre))
                .await
                .map_err(interno)??
        };
        if let Some(tope) = self.tope_ram {
            dei_ggml::tope_ram::comprobar_bloque(
                tope,
                &format!("{}-{}", a.desde, a.hasta),
                a.hasta - a.desde + 1,
                a.contexto_max,
            )
            .map_err(interno)?;
        }
        // Si la carga falla, el hilo de llama.cpp ya no tiene el bloque viejo: no queda asignado.
        *self.asignacion.lock().map_err(interno)? = None;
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
        // La conexion al siguiente era del reparto anterior.
        *self.siguiente.lock().await = None;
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
        // T3.21: si el latido dio por caido al siguiente (p. ej. cayo el relay del salto), el stream
        // guardado esta muerto: se descarta para rehacer el salto por otro relay.
        let peer = dir
            .rsplit('/')
            .next()
            .and_then(|t| t.parse::<PeerId>().ok());
        if peer.is_some_and(|p| self.red.caida(p).is_some()) {
            *guardia = None;
        }
        if guardia.is_none() {
            *guardia = Some(self.conectar_siguiente(dir).await.map_err(interno)?);
        }
        let c = guardia
            .as_mut()
            .ok_or_else(|| interno("sin conexion al siguiente"))?;
        let r = Self::ida_y_vuelta(c, a, espera_token).await;
        // Si el siguiente se cayo, la conexion vieja no sirve mas: se reabre en el proximo pedido.
        if let Err(e) = &r {
            eprintln!("nodo: salto: el stream al siguiente fallo ({})", e.detalle);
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
            // T3.21: si el relay del salto no responde, se prueba el mismo circuito por los relays de este nodo.
            let mut ultimo = None;
            let mut conectado = None;
            for alt in alternativas_salto(&m, &self.relays) {
                match self.red.conectar(alt.clone()).await {
                    Ok(p) => {
                        conectado = Some(p);
                        break;
                    }
                    Err(e) => {
                        eprintln!("nodo: salto por {alt} fallo ({e}); pruebo el relay siguiente");
                        ultimo = Some(e);
                    }
                }
            }
            match (conectado, ultimo) {
                (Some(p), _) => p,
                (None, Some(e)) => return Err(e),
                (None, None) => {
                    return Err(ErrorRed::Transporte(
                        "sin direccion para el siguiente".into(),
                    ));
                }
            }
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

/// Atiende una conexion; al terminar (cierre limpio o error) libera las sesiones que abrio (T1.18).
async fn atender(nodo: Arc<Nodo>, c: Conexion) -> Result<(), ErrorRed> {
    let mut abiertas: Vec<Vec<u8>> = Vec::new();
    let r = atender_mensajes(&nodo, c, &mut abiertas).await;
    for sesion in abiertas {
        let (tx, rx) = oneshot::channel();
        if nodo
            .ordenes
            .send(Orden::Cerrar { sesion, resp: tx })
            .is_ok()
        {
            let _ = rx.await;
        }
    }
    r
}

async fn atender_mensajes(
    nodo: &Nodo,
    mut c: Conexion,
    abiertas: &mut Vec<Vec<u8>>,
) -> Result<(), ErrorRed> {
    loop {
        match c.recibir().await {
            Ok(None) => return c.cerrar().await,
            Ok(Some(m)) => {
                nodo.demora.esperar().await;
                let abre = match &m {
                    Mensaje::AbrirSesion(s) => Some(s.sesion.clone()),
                    Mensaje::CerrarSesion(s) => {
                        abiertas.retain(|x| *x != s.sesion);
                        None
                    }
                    _ => None,
                };
                let r = nodo.responder(&mut c, m).await;
                // Solo es propia si el nodo la abrio (si fallo, responde `error`).
                if let (Some(s), None) = (abre, &r) {
                    abiertas.push(s);
                }
                if let Some(r) = r {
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

/// Opciones de `dei nodo` (T1.18: antes eran 8 argumentos sueltos).
pub struct OpcionesNodo<'a> {
    pub escuchar: Option<&'a str>,
    /// Relays en orden de preferencia (T3.19); vacio = sin relay.
    pub relay: &'a [String],
    /// Segundos que se espera a cada relay antes de pasar al siguiente (T3.19).
    pub espera_conexion_relay_s: f64,
    pub clave: &'a Path,
    pub hilos: u32,
    pub precargar: bool,
    /// Verificar el bloque entero en cada asignacion, ignorando el `.verificado` (T2.2).
    pub verificar_siempre: bool,
    pub sin_repack: bool,
    pub flash_attn: dei_ggml::PoliticaFlash,
    /// Expertos por capa que el nodo trae del disco en el tiempo quieto (0 = apagado, T1.32).
    pub prefetch_expertos: usize,
    pub bloques: Option<PathBuf>,
    pub verbose: bool,
    pub demora: Demora,
    /// Segundos sin actividad tras los que el nodo libera una sesion.
    pub inactividad_seg: f64,
    /// SOLO PARA PRUEBAS (T1.28): sin DCUtR ni conexiones directas.
    pub solo_relay: bool,
    /// SOLO PARA PRUEBAS (T3.18): no marca directo por LAN (queda DCUtR).
    pub sin_lan_directa: bool,
    /// T3.1: clave de red privada (pnet).
    pub clave_red: Option<&'a Path>,
    /// T2.16: segundos sin relay antes de reconectar y reservar de nuevo.
    pub espera_relay_s: f64,
    /// T2.16: intentos de reconexion antes de terminar con error (0 = infinito).
    pub reintentos_relay: u32,
    /// T3.5: tope de RAM del dueno en GB (None = sin tope).
    pub tope_ram_gb: Option<f64>,
    /// T3.6: se presenta al coordinador y lleva el bloque que este le asigne.
    pub automatico: Option<crate::automatico::ConfigNodo>,
}

/// T2.16 + K3b: vigila la conexion con el relay; si pasa `espera` caida, o si desaparece una direccion
/// local (cambio de interfaz, cable a Wi-Fi), reconecta y reserva de nuevo enseguida, con pausas cortas
/// entre intentos (1, 2, 2... s) para que el coordinador no espere a un ciclo lento. Solo vuelve (con
/// error) al agotar `reintentos`.
pub(crate) async fn vigilar_relay(
    red: Arc<Red>,
    relay: Multiaddr,
    espera: Duration,
    reintentos: u32,
) -> String {
    let Some(dei_red::multiaddr::Protocol::P2p(rp)) = relay.iter().last() else {
        return "el multiaddr del relay no termina en /p2p/<PeerId>".into();
    };
    let mut sin_relay: Option<std::time::Instant> = None;
    let mut dirs = red.cambios_de_direccion();
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let ahora = red.cambios_de_direccion();
        let cambio = ahora != dirs;
        dirs = ahora;
        if red.caida(rp).is_none() && !cambio {
            sin_relay = None;
            continue;
        }
        if cambio {
            eprintln!("nodo: cambio de direcciones locales; reservo de nuevo en el relay");
        } else if sin_relay
            .get_or_insert_with(std::time::Instant::now)
            .elapsed()
            < espera
        {
            continue;
        }
        let mut pausa = 1;
        for intento in 1u32.. {
            eprintln!("nodo: relay perdido; reconectando y reservando (intento {intento})");
            let _ = red.desconectar(rp).await;
            let r =
                tokio::time::timeout(Duration::from_secs(15), red.reservar(relay.clone())).await;
            match r {
                Ok(Ok(c)) => {
                    eprintln!("nodo: reconectado al relay, escuchando en {c}");
                    break;
                }
                Ok(Err(e)) => eprintln!("nodo: intento {intento} fallo: {e}"),
                Err(_) => eprintln!("nodo: intento {intento} fallo: sin respuesta en 15 s"),
            }
            if reintentos > 0 && intento >= reintentos {
                return format!("no se pudo reconectar al relay tras {intento} intentos");
            }
            tokio::time::sleep(Duration::from_secs(pausa)).await;
            pausa = (pausa * 2).min(2);
        }
        sin_relay = None;
        dirs = red.cambios_de_direccion();
    }
}

/// `dei nodo --escuchar <multiaddr> --clave <archivo>`: corre hasta Ctrl+C.
pub fn ejecutar(o: OpcionesNodo<'_>) -> Result<(), String> {
    let OpcionesNodo {
        escuchar,
        relay,
        espera_conexion_relay_s,
        clave,
        hilos,
        precargar,
        verificar_siempre,
        sin_repack,
        flash_attn,
        prefetch_expertos,
        bloques,
        verbose,
        demora,
        inactividad_seg,
        solo_relay,
        sin_lan_directa,
        clave_red,
        espera_relay_s,
        reintentos_relay,
        tope_ram_gb,
        automatico,
    } = o;
    let tope_ram = tope_ram_gb
        .map(|g| {
            let bytes = dei_ggml::tope_ram::bytes_de_gb(g).map_err(|e| e.to_string())?;
            dei_ggml::tope_ram::aplicar(g).map_err(|e| e.to_string())?;
            Ok::<u64, String>(bytes)
        })
        .transpose()?;
    if !(espera_relay_s.is_finite() && espera_relay_s > 0.0) {
        return Err("--espera-relay-s tiene que ser un numero > 0".into());
    }
    if !(espera_conexion_relay_s.is_finite() && espera_conexion_relay_s > 0.0) {
        return Err("--espera-conexion-relay-s tiene que ser un numero > 0".into());
    }
    if !(inactividad_seg.is_finite() && inactividad_seg > 0.0) {
        return Err("--inactividad-seg tiene que ser un numero > 0".into());
    }
    let inactividad = Duration::from_secs_f64(inactividad_seg);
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
    let relays = relay
        .iter()
        .map(|t| parsear(t))
        .collect::<Result<Vec<_>, _>>()?;
    let espera_conexion = Duration::from_secs_f64(espera_conexion_relay_s);
    let clave_red = clave_red
        .map(|r| dei_red::transporte::cargar_clave_red(r).map_err(|e| e.to_string()))
        .transpose()?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let clave = cargar_o_crear_clave(clave).map_err(|e| e.to_string())?;
        let red = Arc::new(
            Red::iniciar_con(clave, false, None, solo_relay, clave_red)
                .map_err(|e| e.to_string())?,
        );
        if sin_lan_directa {
            red.fijar_lan_directa(false);
        }
        if let Some(dir) = dir {
            let real = red.escuchar(dir).await.map_err(|e| e.to_string())?;
            eprintln!("escuchando en {real}/p2p/{}", red.peer_id);
        } else if !solo_relay {
            // T3.18: sin direccion pedida, igual se escucha para recibir conexiones directas por LAN.
            let real = red.escuchar_directo(0).await.map_err(|e| e.to_string())?;
            eprintln!("escuchando directo en {real}/p2p/{}", red.peer_id);
        }
        // T3.19: se reserva en todos los relays que contesten (el primero que anda es el preferido);
        // si cae uno, el coordinador sigue llegando por los otros.
        let mut reservados = Vec::new();
        for relay in &relays {
            match tokio::time::timeout(espera_conexion, red.reservar(relay.clone())).await {
                // libp2p ya agrega /p2p/<PeerId propio> a la direccion de circuito.
                Ok(Ok(circuito)) => {
                    eprintln!("escuchando en {circuito}");
                    reservados.push(relay.clone());
                }
                Ok(Err(e)) => eprintln!("nodo: relay {relay} no sirvio ({e}); sigo con el siguiente"),
                Err(_) => eprintln!(
                    "nodo: relay {relay} sin respuesta en {espera_conexion_relay_s} s; sigo con el siguiente"
                ),
            }
        }
        if !relays.is_empty() && reservados.is_empty() {
            return Err("ningun relay respondio: no se pudo reservar un lugar".into());
        }
        let mut entrantes = red.aceptar().map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            trabajar(
                rx,
                verbose,
                sin_repack,
                flash_attn,
                prefetch_expertos,
                inactividad,
                Arc::new(AtomicUsize::new(0)),
            )
        });
        let nodo = Arc::new(Nodo {
            demora,
            red,
            ordenes: tx,
            hilos,
            precargar,
            tope_ram,
            verificar_siempre,
            bloques,
            asignacion: Mutex::new(None),
            siguiente: tokio::sync::Mutex::new(None),
            relays,
        });
        if let Some(cfg) = automatico {
            tokio::spawn(crate::automatico::unirse(nodo.red.clone(), cfg));
        }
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
        let relay_perdido = async {
            if reservados.is_empty() {
                return std::future::pending::<String>().await;
            }
            // shortcut: un relay que no contesto al arrancar no se vuelve a probar; subir a reintento periodico si hace falta.
            let mut vigias = tokio::task::JoinSet::new();
            for r in reservados {
                vigias.spawn(vigilar_relay(
                    nodo.red.clone(),
                    r,
                    Duration::from_secs_f64(espera_relay_s),
                    reintentos_relay,
                ));
            }
            // Solo se termina con error cuando se agotaron los reintentos en todos los relays.
            let mut ultimo = String::new();
            while let Some(r) = vigias.join_next().await {
                ultimo = r.unwrap_or_else(|e| e.to_string());
            }
            ultimo
        };
        tokio::select! {
            () = servir => {}
            _ = tokio::signal::ctrl_c() => {}
            e = relay_perdido => return Err(e),
        }
        Ok(())
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    #[test]
    fn alternativas_del_salto_reemplazan_el_prefijo_por_los_relays_propios() {
        let m = |t: &str| t.parse::<Multiaddr>().unwrap();
        let par = "12D3KooWDKNZF1oqaqcQbuNfAvmCXpJekwLxE392KrnLFt6sfZMT";
        let (r1, r2) = (
            "/ip4/127.0.0.1/tcp/4171/p2p/12D3KooWEziLMiMHJjzRM1LxAqR4yrQYoi9Vae2GHXZpQPV7Mp14",
            "/ip4/127.0.0.1/tcp/4172/p2p/12D3KooWLGpV2eiAJDdKbyW8CnTa3M5eEXUSRSRo8u5Vw7cWmoQ3",
        );
        let sig = m(&format!("{r1}/p2p-circuit/p2p/{par}"));
        let v = alternativas_salto(&sig, &[m(r1), m(r2)]);
        assert_eq!(
            v,
            vec![sig.clone(), m(&format!("{r2}/p2p-circuit/p2p/{par}"))]
        );
        // Sin relays propios o sin circuito queda solo la original.
        assert_eq!(alternativas_salto(&sig, &[]), vec![sig]);
        let directa = m(&format!("/ip4/127.0.0.1/tcp/9/p2p/{par}"));
        assert_eq!(alternativas_salto(&directa, &[m(r1)]), vec![directa]);
    }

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
            tope_ram: None,
            verificar_siempre: false,
            bloques: None,
            asignacion: Mutex::new(None),
            siguiente: tokio::sync::Mutex::new(None),
            relays: Vec::new(),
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

    /// Minimo de las muestras: la demora es una cota inferior firme y la carga de CPU solo suma
    /// (T1.37 B8: la media y el desvio se movian con la carga y el test era inestable).
    fn minimo(v: &[f64]) -> f64 {
        v.iter().copied().fold(f64::INFINITY, f64::min)
    }

    #[tokio::test]
    async fn la_demora_suma_un_rtt_de_l_por_enlace() {
        let n = 40;
        let base = minimo(&rtts_de_hola(Demora::default(), n).await);
        let con_l = minimo(
            &rtts_de_hola(
                Demora {
                    latencia_ms: 40.0,
                    variacion_ms: 0.0,
                },
                n,
            )
            .await,
        );
        eprintln!("RTT minimo base {base:.2} ms; con L=40: {con_l:.2} ms");
        // Nunca menos de L (la espera es en linea). Arriba solo una cota holgada: bajo carga cada
        // sleep se pasa de largo un timeslice y ninguna cota ajustada es determinista.
        assert!(con_l - base >= 40.0 - 1.0, "sube {:.2} ms", con_l - base);
        assert!(con_l - base <= 40.0 + 200.0, "sube {:.2} ms", con_l - base);
        let con_v = rtts_de_hola(
            Demora {
                latencia_ms: 40.0,
                variacion_ms: 20.0,
            },
            n,
        )
        .await;
        let (min_v, max_v) = (minimo(&con_v), con_v.iter().copied().fold(0.0, f64::max));
        eprintln!("con L=40 V=20: minimo {min_v:.2} ms, maximo {max_v:.2} ms");
        // Dos esperas uniformes en [10, 30] ms: el RTT nunca baja de ~20 ms sobre la base y varia.
        assert!(min_v - base >= 20.0 - 1.0, "sube {:.2} ms", min_v - base);
        assert!(max_v - min_v > 5.0, "rango {:.2} ms", max_v - min_v);
    }

    /// Hilo que hace de motor: cuenta sesiones vivas sin necesitar un modelo.
    fn motor_falso(rx: Receiver<Orden>, vivas: Arc<AtomicUsize>) {
        std::thread::spawn(move || {
            let mut abiertas = std::collections::HashSet::new();
            // El contador se actualiza ANTES de contestar: el test lo lee apenas llega la respuesta.
            for o in rx {
                match o {
                    Orden::Abrir { sesion, resp, .. } => {
                        abiertas.insert(sesion);
                        vivas.store(abiertas.len(), Ordering::Relaxed);
                        let _ = resp.send(Ok(()));
                    }
                    Orden::Cerrar { sesion, resp } => {
                        abiertas.remove(&sesion);
                        vivas.store(abiertas.len(), Ordering::Relaxed);
                        let _ = resp.send(Ok(()));
                    }
                    otra => otra.fallar(interno("no soportada")),
                }
            }
        });
    }

    #[tokio::test]
    async fn al_cerrarse_la_conexion_se_liberan_sus_sesiones() {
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
        let (tx, rx) = channel();
        let vivas = Arc::new(AtomicUsize::new(0));
        motor_falso(rx, vivas.clone());
        let nodo = Arc::new(Nodo {
            demora: Demora::default(),
            red: a.clone(),
            ordenes: tx,
            hilos: 1,
            precargar: true,
            tope_ram: None,
            verificar_siempre: false,
            bloques: None,
            asignacion: Mutex::new(None),
            siguiente: tokio::sync::Mutex::new(None),
            relays: Vec::new(),
        });
        tokio::spawn(async move {
            while let Some((_, c)) = entrantes.recv().await {
                tokio::spawn(atender(nodo.clone(), c));
            }
        });
        let peer = b.conectar(dir_a).await.unwrap();
        let mut c = b.abrir(peer).await.unwrap();
        for id in [b"s1", b"s2"] {
            c.enviar(Mensaje::AbrirSesion(dei_red::mensajes::AbrirSesion {
                sesion: id.to_vec(),
                muestreo: None,
            }))
            .await
            .unwrap();
        }
        // `hola` sincroniza: el nodo ya proceso las dos aperturas.
        c.enviar(hola()).await.unwrap();
        c.recibir().await.unwrap();
        assert_eq!(vivas.load(Ordering::Relaxed), 2);
        c.cerrar().await.unwrap();
        for _ in 0..100 {
            if vivas.load(Ordering::Relaxed) == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("quedaron {} sesiones vivas", vivas.load(Ordering::Relaxed));
    }

    #[test]
    fn las_sesiones_inactivas_se_liberan() {
        let ahora = Instant::now();
        let mut m: HashMap<Vec<u8>, Instant> = HashMap::new();
        m.insert(b"vieja".to_vec(), ahora - Duration::from_secs(200));
        m.insert(b"nueva".to_vec(), ahora);
        let vivas = AtomicUsize::new(0);
        liberar_vencidas(&mut m, Duration::from_secs(120), |i| *i, &vivas);
        assert_eq!(m.len(), 1);
        assert!(m.contains_key(&b"nueva"[..]));
        assert_eq!(vivas.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn un_paso_mas_largo_que_la_inactividad_no_libera_su_sesion() {
        let inactividad = Duration::from_millis(50);
        let mut ultima = Instant::now();
        con_actividad_al_terminar(&mut ultima, || std::thread::sleep(inactividad * 3));
        let mut m: HashMap<Vec<u8>, Instant> = HashMap::new();
        m.insert(b"s".to_vec(), ultima);
        let vivas = AtomicUsize::new(0);
        liberar_vencidas(&mut m, inactividad, |i| *i, &vivas);
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn bloque_con_sha256_distinto_da_hash_distinto_y_sin_archivo_sin_modelo() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("b.gguf");
        std::fs::write(&ruta, b"contenido").unwrap();
        let real = dei_carga::sha256_archivo(&ruta).unwrap();
        assert_eq!(
            verificar_bloque(&ruta, &real.to_uppercase(), false).unwrap(),
            9
        );
        let e = verificar_bloque(&ruta, &"0".repeat(64), false).unwrap_err();
        assert_eq!(e.codigo, "hash_distinto");
        assert!(e.detalle.contains(&real), "{}", e.detalle);
        let e = verificar_bloque(&dir.path().join("no-existe"), &real, false).unwrap_err();
        assert_eq!(e.codigo, "sin_modelo");
    }

    /// K3b: el relay corta la conexion del nodo (se pierde su reserva); el vigia reserva de nuevo en
    /// segundos y un cliente nuevo vuelve a llegar al nodo por el circuito. Se imprime el tiempo medido.
    #[tokio::test]
    async fn el_vigia_reserva_de_nuevo_tras_cortar_la_conexion_al_relay() {
        let d = tempfile::tempdir().unwrap();
        let red = |n: &str, relay: bool| {
            let k = cargar_o_crear_clave(&d.path().join(n)).unwrap();
            Arc::new(
                Red::iniciar_con(
                    k,
                    false,
                    relay.then(dei_red::ConfigRelay::default),
                    relay,
                    None,
                )
                .unwrap(),
            )
        };
        let relay = red("relay", true);
        let dir_r = relay
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap()
            .with(dei_red::multiaddr::Protocol::P2p(relay.peer_id));
        let nodo = red("nodo", false);
        let circuito = nodo.reservar(dir_r.clone()).await.unwrap();
        let _entrantes = nodo.aceptar().unwrap();
        let primero = red("cli1", false);
        assert_eq!(
            primero.conectar(circuito.clone()).await.unwrap(),
            nodo.peer_id
        );

        let vigia = tokio::spawn(vigilar_relay(
            nodo.clone(),
            dir_r,
            Duration::from_millis(500),
            0,
        ));
        let t0 = Instant::now();
        relay.desconectar(nodo.peer_id).await.unwrap();
        // Un cliente nuevo por vez: mientras no haya reserva, el relay contesta "no reservation".
        let mut intento = 0;
        let vuelta = loop {
            intento += 1;
            let c = red(&format!("cli-n{intento}"), false);
            let r =
                tokio::time::timeout(Duration::from_secs(3), c.conectar(circuito.clone())).await;
            if matches!(r, Ok(Ok(p)) if p == nodo.peer_id) {
                break t0.elapsed();
            }
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "el nodo no volvio a reservar"
            );
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        eprintln!(
            "K3b: reserva recuperada en {:.2} s ({intento} intentos de cliente)",
            vuelta.as_secs_f64()
        );
        assert!(vuelta < Duration::from_secs(8), "{vuelta:?}");
        vigia.abort();
    }
}
