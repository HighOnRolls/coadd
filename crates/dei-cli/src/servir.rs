// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei red servir` (T1.6): el coordinador de `dei red generar` que queda escuchando pedidos
//! HTTP con formato compatible con la API de OpenAI (ver `api.rs`).
//!
//! Los nodos se conectan al arrancar; cada pedido abre una sesion nueva (contexto KV limpio en
//! el primer bloque y en los nodos) y la cierra al terminar.
//!
//! T1.9: si un nodo se cae, el pedido en curso falla con un 503 que nombra al nodo (no se
//! reintenta a mitad de generacion). Tras cualquier error de red se descartan las conexiones y
//! el pedido siguiente reconecta solo, con espera creciente hasta `reconexion_s`; un nodo que
//! vuelve con otra identidad es un error, no se acepta en silencio.
//!
//! T2.4/T2.5: si el plan tiene respaldos, un nodo caido no da 503: el pedido en curso termina en
//! el respaldo y, mientras el nodo no vuelva, los pedidos siguientes se atienden con el respaldo.
//! Antes de cada pedido, si todos los nodos del plan principal contestan, se vuelve al principal.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dei_ggml::{ErrorGgml, Modelo, Motor, SesionBloque, TablaEmbedding};
use dei_red::mensajes::{Mensaje, Muestreo};
use dei_red::transporte::cargar_o_crear_clave;
use dei_red::{Conexion, PeerId, Red};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;

use crate::api::{
    self, Aplicado, ErrorApi, Estado, EstadoNodo, Evento, FiltroStop, Pedido, Timings, Trabajo,
    Utf8Parcial, recortar_historial,
};
use crate::generar::{
    Coordinador, abrir_sesiones, cerrar_sesiones, conectar_nodo, conectar_nodos, esperar,
    hola_coordinador, id_de_sesion, nombre_nodo,
};
use crate::muestreo::Muestreador;
use crate::plan::{NodoPlan, Plan};
use crate::respaldo::{
    Decision, Recuperador, agregar_fila, armar_entrada, decidir, fila_vuelta, hora_ms,
};

/// Espera maxima de un ping (`/health` y atribucion de un error a un nodo).
const PING_MAX: Duration = Duration::from_secs(3);
/// Primera espera entre reintentos de reconexion; se duplica en cada uno (0,5 s, 1 s, 2 s, 4 s...).
const ESPERA_INICIAL: Duration = Duration::from_millis(500);
const ESPERA_MAXIMA: Duration = Duration::from_secs(4);
/// Un intento en curso no se corta antes de esto: cargar un bloque en un nodo recien arrancado
/// puede tardar (cortarlo a mitad dejaria la carga corriendo en el nodo).
const INTENTO_MAX: Duration = Duration::from_secs(300);

pub struct Opciones {
    /// Plan TOML; sin el, `automatico` arma el plan al juntar a los nodos (T3.6).
    pub plan: Option<PathBuf>,
    pub automatico: Option<crate::automatico::OpcionesCoord>,
    pub escuchar: SocketAddr,
    pub permitir_red: bool,
    pub formato: String,
    pub clave: PathBuf,
    pub hilos: u32,
    pub precargar: bool,
    /// T3.5: tope de RAM del dueno en GB (None = sin tope).
    pub tope_ram_gb: Option<f64>,
    /// Segundos maximos para reconectar con un nodo caido antes de responder 503.
    pub reconexion_s: f64,
    /// Pensamiento encendido por defecto en plantillas con `<think>` (T1.14).
    pub pensar: bool,
    /// Tokens de respuesta si el pedido no trae `max_tokens`.
    pub max_tokens_defecto: u32,
    /// T3.17: topes de los pedidos que mandan los otros miembros.
    pub topes: crate::api::Topes,
    /// Mensaje de sistema que se antepone si el pedido no trae uno.
    pub sistema: Option<String>,
    /// T1.26: tokens de calentamiento al arrancar y tras reiniciarse un nodo (0 = apagado).
    pub calentar: u32,
    /// SOLO PARA PRUEBAS (T1.28): sin DCUtR; los nodos del plan tienen que ser /p2p-circuit.
    pub solo_relay: bool,
    /// T3.18: puerto TCP donde escucha para conexiones directas (0 = el SO elige).
    pub puerto_directo: u16,
    /// SOLO PARA PRUEBAS (T3.18): no marca directo por LAN (queda DCUtR).
    pub sin_lan_directa: bool,
    pub espera_caida_s: u64,
    /// CSV de pasos al respaldo (T2.4).
    pub registro_caidas: Option<PathBuf>,
    /// T2.7b: segundos de reintento del sondeo antes de quedarse en el respaldo.
    pub espera_vuelta_s: f64,
    /// T3.1: archivo con la clave de la API (`Authorization: Bearer`).
    pub clave_api: Option<PathBuf>,
    /// T3.1: archivo con la clave de red privada (pnet).
    pub clave_red: Option<PathBuf>,
}

/// Lee la clave de la API de un archivo (sin espacios ni saltos de linea en los bordes); no puede estar vacia.
pub fn leer_clave_api(ruta: &std::path::Path) -> Result<std::sync::Arc<str>, String> {
    let t = std::fs::read_to_string(ruta)
        .map_err(|e| format!("--clave-api {}: {e}", ruta.display()))?;
    let t = t.trim();
    if t.is_empty() {
        return Err(format!(
            "--clave-api {}: el archivo esta vacio",
            ruta.display()
        ));
    }
    Ok(t.into())
}

/// Prompt fijo y neutro del calentamiento: pide un texto largo para que no termine antes de N.
const PROMPT_CALENTAMIENTO: &str = "Escribi un cuento largo sobre un viaje en tren por el campo.";

/// Pedido de calentamiento (T1.26); `None` si esta apagado (`n == 0`).
fn pedido_de_calentamiento(n: u32) -> Option<Pedido> {
    (n > 0).then(|| Pedido {
        mensajes: vec![("user".into(), PROMPT_CALENTAMIENTO.into())],
        max_tokens: Some(n),
        temperatura: 0.0,
        top_p: 1.0,
        semilla: None,
        stop: Vec::new(),
        stream: false,
        pensar: None,
        contexto_max: None,
    })
}

/// Antepone `sistema` si hay uno y los mensajes no traen ninguno con rol system.
fn con_sistema(
    mut mensajes: Vec<(String, String)>,
    sistema: Option<&str>,
) -> Vec<(String, String)> {
    if let Some(s) = sistema
        && !mensajes.iter().any(|(r, _)| r == "system")
    {
        mensajes.insert(0, ("system".into(), s.into()));
    }
    mensajes
}

/// Un nodo con otra identidad no se reintenta: no va a cambiar solo.
fn es_error_de_identidad(e: &str) -> bool {
    let e = e.to_ascii_lowercase();
    e.contains("otra identidad") || e.contains("peer id")
}

/// Puertos que se prueban despues del pedido si esta ocupado (T3.19): 4176 -> 4177..=4179.
const PUERTOS_DE_RESPALDO: u16 = 3;

/// `escuchar_directo(puerto)`; con `puerto` fijo y ocupado prueba los `PUERTOS_DE_RESPALDO` siguientes
/// y lo dice en el log. Con 0 elige el sistema operativo.
async fn escuchar_directo_con_respaldo(
    red: &Red,
    puerto: u16,
) -> Result<dei_red::Multiaddr, String> {
    let mut ultimo = String::new();
    let respaldos = if puerto == 0 { 0 } else { PUERTOS_DE_RESPALDO };
    for p in puerto..=puerto.saturating_add(respaldos) {
        match red.escuchar_directo(p).await {
            Ok(real) => {
                if p != puerto {
                    eprintln!("puerto directo {puerto} ocupado: uso el {p}");
                }
                return Ok(real);
            }
            Err(e) => ultimo = format!("--puerto-directo {p}: {e}"),
        }
    }
    Err(ultimo)
}

/// Ping del protocolo: `hola` por un stream aparte (no toca la conexion de los pedidos) y
/// espera del `hola` del nodo. Devuelve los ms de ida y vuelta.
async fn ping(red: &Red, n: &NodoPlan) -> Result<f64, String> {
    let (_, peer) = n.direccion()?;
    let mut c = match tokio::time::timeout(Duration::from_secs(1), red.abrir(peer)).await {
        Ok(Ok(c)) => c,
        // Sin conexion viva con el nodo (se cayo y volvio): se vuelve a marcar, por cada relay del plan (T3.19).
        _ => {
            let mut ultimo = "sin direcciones".to_string();
            let mut conectado = None;
            for dir in n.direcciones()? {
                match tokio::time::timeout(Duration::from_secs(10), red.conectar(dir)).await {
                    Ok(Ok(r)) => {
                        conectado = Some(r);
                        break;
                    }
                    Ok(Err(e)) => ultimo = e.to_string(),
                    Err(_) => ultimo = "sin respuesta en 10 s".to_string(),
                }
            }
            let real = conectado.ok_or(ultimo)?;
            if real != peer {
                return Err(format!(
                    "contesto otra identidad ({real}) que la del plan ({peer})"
                ));
            }
            red.abrir(peer).await.map_err(|e| e.to_string())?
        }
    };
    let t = Instant::now();
    c.enviar(hola_coordinador())
        .await
        .map_err(|e| e.to_string())?;
    match esperar(&mut c, "el nodo").await? {
        Mensaje::Hola(_) => {}
        otro => return Err(format!("se esperaba hola, llego {otro:?}")),
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let _ = c.cerrar().await;
    Ok(ms)
}

/// Ping a todos los nodos del plan en paralelo, en el orden del plan.
/// Con `publico` el estado no lleva multiaddr ni el motivo del error (puede traer direcciones o identidades).
async fn sondear(
    red: Arc<Red>,
    plan: Arc<Plan>,
    espera: Duration,
    publico: bool,
) -> Vec<EstadoNodo> {
    let mut tareas = JoinSet::new();
    for i in 0..plan.nodos.len() {
        let (red, plan) = (red.clone(), plan.clone());
        tareas.spawn(async move {
            let r = match tokio::time::timeout(espera, ping(&red, &plan.nodos[i])).await {
                Ok(r) => r,
                Err(_) => Err(format!("sin respuesta en {:.0} s", espera.as_secs_f64())),
            };
            (i, r)
        });
    }
    let mut res: Vec<Option<Result<f64, String>>> = vec![None; plan.nodos.len()];
    while let Some(t) = tareas.join_next().await {
        if let Ok((i, r)) = t {
            res[i] = Some(r);
        }
    }
    plan.nodos
        .iter()
        .zip(res)
        .enumerate()
        .map(|(i, (n, r))| {
            let r = r.unwrap_or_else(|| Err("el ping se interrumpio".into()));
            EstadoNodo {
                nodo: if publico {
                    format!("nodo {i} (capas {}..={})", n.desde, n.hasta)
                } else {
                    format!("{} (capas {}..={})", n.multiaddr, n.desde, n.hasta)
                },
                rtt_ms: r.as_ref().ok().copied(),
                error: r
                    .err()
                    .map(|e| if publico { "no responde".into() } else { e }),
            }
        })
        .collect()
}

/// Pausa entre sondeos del reintento (T2.7b).
const PAUSA_REINTENTO: Duration = Duration::from_millis(250);

/// T2.7b: repite `sonda` mientras algun nodo no conteste y no hayan pasado `espera` desde el
/// primer sondeo. `sonda` recibe cuanto tiempo queda (`None` en el primero: ping completo); asi el
/// ultimo ping no se pasa del tope (T2.7c). Devuelve el ultimo resultado; si hubo reintentos,
/// loguea cuanto se espero.
async fn sondear_con_reintento<F, Fut>(
    mut sonda: F,
    cuenta: impl Fn(usize) -> bool,
    espera: Duration,
    pausa: Duration,
) -> Vec<EstadoNodo>
where
    F: FnMut(Option<Duration>) -> Fut,
    Fut: std::future::Future<Output = Vec<EstadoNodo>>,
{
    let t0 = Instant::now();
    let mut reintento = false;
    let mut estados = sonda(None).await;
    loop {
        let faltan = (estados.iter().enumerate())
            .filter(|(i, e)| e.error.is_some() && cuenta(*i))
            .count();
        if faltan == 0 || t0.elapsed() >= espera {
            if reintento {
                let s = t0.elapsed().as_secs_f64();
                if faltan == 0 {
                    eprintln!("todos los nodos contestaron tras esperar {s:.1} s");
                } else {
                    eprintln!("{faltan} nodo(s) sin contestar tras esperar {s:.1} s");
                }
            }
            return estados;
        }
        reintento = true;
        tokio::time::sleep(pausa.min(espera.saturating_sub(t0.elapsed()))).await;
        let restante = espera.saturating_sub(t0.elapsed());
        if !restante.is_zero() {
            estados = sonda(Some(restante)).await;
        }
    }
}

/// T2.15: sondeo de un pedido. `marcado(i)`: el nodo `i` esta declarado caido por el latido.
async fn sondear_para_pedido<F, Fut>(
    sonda: F,
    marcado: impl Fn(usize) -> bool,
    espera: Duration,
    espera_vuelta: Duration,
    pausa: Duration,
) -> Vec<EstadoNodo>
where
    F: FnMut(Option<Duration>) -> Fut,
    Fut: std::future::Future<Output = Vec<EstadoNodo>>,
{
    let mut sonda = sonda;
    let estados = sondear_con_reintento(&mut sonda, |_| true, espera, pausa).await;
    // Sin senal de vuelta no se espera a los caidos, pero un nodo que no contesto y el latido
    // no dio por caido (latido viejo) se vuelve a sondear con la espera de siempre.
    let dudosos = (estados.iter().enumerate()).any(|(i, e)| e.error.is_some() && !marcado(i));
    if !dudosos || espera >= espera_vuelta {
        return estados;
    }
    sondear_con_reintento(sonda, |i| !marcado(i), espera_vuelta, pausa).await
}
/// T2.7c: decide si vale la pena esperar la vuelta de un nodo caido. Espera solo en el primer
/// pedido tras la caida o si algun par caido mostro actividad desde el ultimo sondeo.
#[derive(Default)]
struct SenalVuelta {
    /// Inicio del ultimo sondeo hecho mientras se estaba en respaldo; `None` = primer pedido.
    ultimo: Option<Instant>,
}

impl SenalVuelta {
    fn espera(&self, espera: Duration, actividad: Option<Instant>) -> Duration {
        match (self.ultimo, actividad) {
            (None, _) => espera,
            (Some(u), Some(a)) if a > u => espera,
            _ => Duration::ZERO,
        }
    }
}

/// Todo lo que vive entre pedidos (no cruza hilos: llama.cpp corre en el hilo del trabajador).
struct Servidor<'m> {
    motor: &'m Motor,
    entero: &'m Modelo,
    primero: &'m Modelo,
    tabla: Option<TablaEmbedding>,
    red: Arc<Red>,
    plan: Arc<Plan>,
    /// Una conexion por nodo del plan; `None` = caida o por reabrir.
    conns: Vec<Option<Conexion>>,
    contexto_max: u32,
    hilos: u32,
    formato: String,
    n_embd: u32,
    reconexion: Duration,
    /// La API escucha fuera de loopback: los errores no muestran multiaddr ni identidad.
    publico: bool,
    pensar: bool,
    max_tokens_defecto: u32,
    sistema: Option<String>,
    calentar: u32,
    /// Nodos que se reconectaron con proceso nuevo (cargaron el bloque): tocan volver a calentar.
    reiniciados: Vec<usize>,
    /// CSV de pasos al respaldo (T2.4).
    registro_caidas: Option<PathBuf>,
    precargar: bool,
    /// Respaldo en que quedaron los nodos (T2.5); `None` = plan principal.
    en_respaldo: Option<String>,
    /// Nodos que faltaban al pasar al respaldo (para la fila de vuelta).
    faltantes: String,
    /// T2.7b: cuanto se reintenta el sondeo antes de quedarse en el respaldo.
    espera_vuelta: Duration,
    /// T2.7c: cuando esperar la vuelta y que pares caidos se vigilan.
    senal: SenalVuelta,
    pendientes: Vec<PeerId>,
    /// T2.19: el pedido en curso ya mando texto al cliente (ya no se puede reintentar entero).
    emitido: std::cell::Cell<bool>,
}

/// T2.19: un circuito/conexion cerrada hacia un nodo cuenta como caida de ese nodo: el pedido se
/// reintenta una vez si todavia no salio texto. Un corte por limite del relay no se reintenta.
fn reintentable(mensaje: &str, ya_emitio: bool) -> bool {
    !ya_emitio
        && (mensaje.contains("circuito por relay cerrado:")
            || mensaje.contains("caido (ConexionCerrada)")
            || sesion_perdida(mensaje))
}

/// T2.20: el nodo se reconecto y ya no tiene la sesion (KV) de este pedido.
fn sesion_perdida(mensaje: &str) -> bool {
    mensaje.contains("respondio error sesion_desconocida")
}

/// T2.20: una sesion perdida que no se pudo reintentar sale como 503 que lo dice, no como 500.
fn error_sesion_perdida(e: ErrorApi, con_texto: bool) -> ErrorApi {
    if !sesion_perdida(&e.mensaje) {
        return e;
    }
    let cuando = if con_texto {
        "cuando ya habia enviado texto"
    } else {
        "y el reintento tambien fallo"
    };
    ErrorApi::nodo_caido(format!(
        "un nodo perdio la sesion de este pedido {cuando}: reintenta el pedido ({})",
        e.mensaje
    ))
}

/// Nodos pendientes de recalentar. `tomar` los entrega una sola vez: dos reconexiones seguidas
/// se juntan en un solo calentamiento, y con `calentar == 0` no se recalienta nunca.
fn tomar_reiniciados(pendientes: &mut Vec<usize>, calentar: u32) -> Vec<usize> {
    let mut v = std::mem::take(pendientes);
    if calentar == 0 {
        v.clear();
    }
    v.sort_unstable();
    v.dedup();
    v
}

impl Servidor<'_> {
    /// Reabre la conexion de los nodos que no la tienen, con espera creciente hasta `reconexion`
    /// (una sola cuenta para todos). 503 que nombra al nodo si no se logra.
    async fn asegurar_nodos(&mut self) -> Result<(), ErrorApi> {
        let limite = Instant::now() + self.reconexion;
        for i in 0..self.conns.len() {
            if self.conns[i].is_some() {
                continue;
            }
            let nombre = nombre_nodo(&self.plan, i, self.publico);
            let desde = Instant::now();
            let mut espera = ESPERA_INICIAL;
            loop {
                let r = tokio::time::timeout(INTENTO_MAX, conectar_nodo(&self.red, &self.plan, i))
                    .await
                    .unwrap_or_else(|_| Err(format!("{nombre}: sin respuesta en {INTENTO_MAX:?}")));
                let e = match r {
                    Ok((c, reiniciado)) => {
                        eprintln!(
                            "{nombre} reconectado en {:.1} s",
                            desde.elapsed().as_secs_f64()
                        );
                        if reiniciado {
                            self.reiniciados.push(i);
                        }
                        self.conns[i] = Some(c);
                        break;
                    }
                    Err(e) => e,
                };
                let restante = limite.saturating_duration_since(Instant::now());
                if es_error_de_identidad(&e) || restante.is_zero() {
                    let segundos = desde.elapsed().as_secs_f64();
                    let detalle = if self.publico {
                        eprintln!("{nombre} no responde: {e}");
                        String::new()
                    } else {
                        format!(": {e}")
                    };
                    return Err(ErrorApi::nodo_caido(format!(
                        "{nombre} se desconecto y no volvio a tiempo{detalle} (se reintento durante {segundos:.0} s)"
                    )));
                }
                eprintln!(
                    "{nombre} se desconecto; reintentando ({e}); proximo intento en {espera:?}"
                );
                tokio::time::sleep(espera.min(restante)).await;
                espera = (espera * 2).min(ESPERA_MAXIMA);
            }
        }
        Ok(())
    }

    /// T1.26: genera `calentar` tokens con un prompt fijo y descarta la salida; la sesion se
    /// abre y se cierra como la de cualquier pedido. `calentando` es lo que lee `/health`.
    async fn calentar(&mut self, calentando: &AtomicBool) {
        self.reiniciados.clear();
        let Some(pedido) = pedido_de_calentamiento(self.calentar) else {
            return;
        };
        calentando.store(true, Ordering::Relaxed);
        let inicio = Instant::now();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let trabajo = Trabajo {
            pedido,
            id: "calentamiento".into(),
            eventos: tx,
            topes: None,
        };
        let r = self.atender(&trabajo).await;
        let mut n = 0;
        while let Ok(ev) = rx.try_recv() {
            if let Evento::Fin { n_generados, .. } = ev {
                n = n_generados;
            }
        }
        let seg = inicio.elapsed().as_secs_f64();
        match r {
            Ok(()) => eprintln!("calentamiento: {n} tokens en {seg:.1} s"),
            Err(e) => eprintln!("calentamiento fallido tras {seg:.1} s: {}", e.mensaje),
        }
        calentando.store(false, Ordering::Relaxed);
    }

    /// T1.38: reconecta los nodos caidos y, si alguno volvio con proceso nuevo, lo recalienta
    /// ANTES del proximo pedido (el bucle es serie: un pedido que llega espera a que termine).
    async fn recalentar_reiniciados(&mut self, calentando: &AtomicBool, reconectar: bool) {
        if reconectar && self.calentar > 0 {
            // Si no se logra reconectar, `atender` devuelve el 503 que corresponde.
            let _ = self.asegurar_nodos().await;
        }
        let nodos = tomar_reiniciados(&mut self.reiniciados, self.calentar);
        if nodos.is_empty() {
            return;
        }
        let inicio = Instant::now();
        for i in &nodos {
            eprintln!("recalentando nodo {i} ({} tokens)", self.calentar);
        }
        self.calentar(calentando).await;
        for i in &nodos {
            eprintln!(
                "nodo {i} recalentado en {:.0} ms",
                inicio.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    /// T2.5: decide, antes de cada pedido, si se atiende con el plan principal o con un respaldo.
    /// Solo sondea si hay algo que revisar (una conexion caida o ya se estaba en un respaldo).
    /// Todos los nodos contestan: se reasignan los bloques del principal y se recalienta.
    /// Falta alguno y hay respaldo: se queda en el respaldo (sin 503). Sin respaldo: como en T1.9.
    async fn preparar(&mut self, calentando: &AtomicBool) -> Result<(), ErrorApi> {
        if self.en_respaldo.is_none() && self.conns.iter().all(Option::is_some) {
            return Ok(());
        }
        let t0 = Instant::now();
        let (red, plan, publico) = (self.red.clone(), self.plan.clone(), self.publico);
        let actividad = self
            .pendientes
            .iter()
            .filter_map(|p| self.red.actividad(*p))
            .max();
        let espera = if self.en_respaldo.is_none() {
            self.espera_vuelta
        } else {
            self.senal.espera(self.espera_vuelta, actividad)
        };
        let red2 = red.clone();
        let plan2 = plan.clone();
        let marcado = move |i: usize| {
            plan2.nodos[i]
                .direccion()
                .is_ok_and(|(_, p)| red2.caida(p).is_some())
        };
        let estados = sondear_para_pedido(
            |tope| {
                sondear(
                    red.clone(),
                    plan.clone(),
                    tope.map_or(PING_MAX, |t| t.min(PING_MAX)),
                    publico,
                )
            },
            marcado,
            espera,
            self.espera_vuelta,
            PAUSA_REINTENTO,
        )
        .await;
        let caidos: Vec<_> = estados
            .iter()
            .enumerate()
            .filter(|(_, e)| e.error.is_some())
            .filter_map(|(i, _)| self.plan.nodos[i].direccion().ok().map(|(_, p)| (i, p)))
            .collect();
        let peers: Vec<_> = caidos.iter().map(|(_, p)| *p).collect();
        let marcados: Vec<_> = peers
            .iter()
            .copied()
            .filter(|p| self.red.caida(*p).is_some())
            .collect();
        let falta = caidos
            .iter()
            .map(|(i, _)| i.to_string())
            .collect::<Vec<_>>()
            .join(";");
        match decidir(&self.plan, &peers, &marcados) {
            Decision::Principal => {
                if self.asegurar_nodos().await.is_ok()
                    && let Some(nombre) = self.en_respaldo.take()
                {
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    eprintln!("vuelta al plan principal ({ms:.0} ms)");
                    self.reiniciados.extend(0..self.plan.nodos.len());
                    let fila = fila_vuelta(hora_ms(), &self.faltantes, &nombre, ms);
                    if let Some(ruta) = &self.registro_caidas
                        && let Err(e) = agregar_fila(ruta, &fila)
                    {
                        eprintln!("no se pudo escribir {}: {e}", ruta.display());
                    }
                }
                self.recalentar_reiniciados(calentando, false).await;
            }
            Decision::Respaldo(r) => {
                eprintln!("sigo en respaldo {}: falta nodo {falta}", r.nombre);
                self.en_respaldo = Some(r.nombre.clone());
                self.faltantes = falta;
                self.senal.ultimo = Some(t0);
                self.pendientes = peers;
            }
            // Sin respaldo para los vivos: espera de reconexion y 503, como antes.
            Decision::Reconectar(e) => {
                eprintln!("{e}");
                self.en_respaldo = None;
                self.recalentar_reiniciados(calentando, true).await;
            }
            Decision::Rechazar(e) => {
                eprintln!("{e}");
                self.pendientes = peers;
                return Err(ErrorApi::nodo_caido(e));
            }
        }
        Ok(())
    }

    /// Tras un error de red: descarta todas las conexiones (pueden haber quedado a mitad de un
    /// mensaje; el proximo pedido las reabre) y, si algun nodo no contesta el ping, el error
    /// pasa a ser un 503 que lo nombra.
    async fn atribuir(&mut self, e: ErrorApi) -> ErrorApi {
        self.conns.iter_mut().for_each(|c| *c = None);
        let estados = sondear(self.red.clone(), self.plan.clone(), PING_MAX, self.publico).await;
        let caidos: Vec<String> = estados
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let motivo = s.error.as_ref()?;
                let nombre = nombre_nodo(&self.plan, i, self.publico);
                Some(if self.publico {
                    format!("{nombre} no responde")
                } else {
                    format!("{nombre} no responde: {motivo}")
                })
            })
            .collect();
        if caidos.is_empty() {
            e
        } else if self.publico {
            eprintln!("error original: {}", e.mensaje);
            ErrorApi::nodo_caido(caidos.join("; "))
        } else {
            ErrorApi::nodo_caido(format!(
                "{} (error original: {})",
                caidos.join("; "),
                e.mensaje
            ))
        }
    }

    /// T2.19: `atender` y, si un circuito cerrado tumbo el pedido antes de emitir texto, se vuelve a
    /// `preparar` (sondeo, reconexion con la espera de vuelta, respaldo) y se reprocesa una vez.
    async fn atender_con_reintento(
        &mut self,
        t: &Trabajo,
        calentando: &AtomicBool,
    ) -> Result<(), ErrorApi> {
        self.emitido.set(false);
        match self.atender(t).await {
            Err(e) if reintentable(&e.mensaje, self.emitido.get()) => {
                eprintln!(
                    "pedido {}: {}; se trata como caida y se reintenta",
                    t.id, e.mensaje
                );
                self.conns.iter_mut().for_each(|c| *c = None);
                self.preparar(calentando).await?;
                self.atender(t)
                    .await
                    .map_err(|e| error_sesion_perdida(e, self.emitido.get()))
            }
            // T2.20: con texto ya enviado no se puede reabrir sin repetirlo: error claro, no 500.
            Err(e) => Err(error_sesion_perdida(e, self.emitido.get())),
            r => r,
        }
    }

    /// Atiende un pedido. Devuelve el evento final; los trozos de texto salen por `eventos`.
    async fn atender(&mut self, t: &Trabajo) -> Result<(), ErrorApi> {
        let p = &t.pedido;
        let mut mensajes = con_sistema(p.mensajes.clone(), self.sistema.as_deref());
        let pensar = p.pensar.unwrap_or(self.pensar);
        let armar = |m: &[(String, String)]| -> Result<Vec<i32>, ErrorApi> {
            let texto = self.entero.plantilla_chat_pensando(m, pensar).map_err(|e| match e {
                ErrorGgml::SinPlantilla => ErrorApi::pedido_invalido(
                    "el modelo no trae plantilla de chat (tokenizer.chat_template): no se puede armar el prompt",
                ),
                otro => ErrorApi::interno(otro.to_string()),
            })?;
            Ok(self.entero.tokenizar_chat(&texto))
        };
        let mut prompt = armar(&mensajes)?;
        // K3a: contexto de entrada que se aplica = el pedido (o el tope de la red si no lo trae)
        // acotado por el tope de la red y por el contexto del plan. Sin pedido ni tope (API local
        // del anfitrion) no se recorta.
        let limite_contexto = match (p.contexto_max, t.topes) {
            (None, None) => None,
            (c, tp) => Some(
                c.unwrap_or(u32::MAX)
                    .min(tp.map_or(u32::MAX, |x| x.max_prompt))
                    .min(self.contexto_max.saturating_sub(1)),
            ),
        };
        let mut descartados = 0;
        if let Some(lim) = limite_contexto
            && u32::try_from(prompt.len()).unwrap_or(u32::MAX) > lim
        {
            descartados = recortar_historial(&mut mensajes, |m| {
                armar(m).map_or(true, |x| u32::try_from(x.len()).unwrap_or(u32::MAX) <= lim)
            });
            prompt = armar(&mensajes)?;
            eprintln!(
                "pedido {}: se descartaron {descartados} mensajes viejos para entrar en {lim} tokens",
                t.id
            );
        }
        if prompt.is_empty() {
            return Err(ErrorApi::pedido_invalido("el prompt no tiene tokens"));
        }
        let n_prompt = u32::try_from(prompt.len()).unwrap_or(u32::MAX);
        if n_prompt >= self.contexto_max {
            return Err(ErrorApi {
                estado: 400,
                tipo: "context_length_exceeded",
                mensaje: format!(
                    "el prompt tiene {n_prompt} tokens y el contexto maximo del plan es {}",
                    self.contexto_max
                ),
            });
        }
        if let Some(tp) = t.topes
            && n_prompt > tp.max_prompt
        {
            return Err(ErrorApi::pedido_invalido(format!(
                "el pedido tiene {n_prompt} tokens y esta red acepta hasta {} por pedido",
                tp.max_prompt
            )));
        }
        // Se recorta a lo que entra en el contexto; si se llega al tope, finish_reason = length.
        let mut max_tokens = p
            .max_tokens
            .unwrap_or(self.max_tokens_defecto)
            .min(self.contexto_max - n_prompt);
        if let Some(tp) = t.topes {
            max_tokens = max_tokens.min(tp.max_tokens);
        }
        let aplicado = Aplicado {
            max_tokens,
            contexto_max: limite_contexto.unwrap_or(0),
            descartados,
            soporta_pensar: self.entero.plantilla_tiene_pensamiento(),
        };

        let sesion = id_de_sesion();
        let semilla = p
            .semilla
            .unwrap_or_else(|| u64::from_le_bytes(sesion[..8].try_into().unwrap_or([0; 8])));
        let muestreo = (p.temperatura > 0.0).then_some(Muestreo {
            temperatura: p.temperatura,
            top_p: p.top_p,
            top_k: 40,
            semilla,
        });

        let muestreo_local = muestreo.clone();
        let plan = self.plan.clone();
        let inicial = self
            .en_respaldo
            .as_deref()
            .and_then(|n| plan.respaldos.iter().find(|r| r.nombre == n));
        if inicial.is_none() {
            self.asegurar_nodos().await?;
        }
        let Some(tabla) = self.tabla.take() else {
            return Err(ErrorApi::interno(
                "el servidor perdio la tabla de embedding",
            ));
        };
        let celda = std::cell::OnceCell::new();
        let mut rec = Recuperador {
            red: &self.red,
            plan: &self.plan,
            motor: self.motor,
            principal: self.primero,
            celda: &celda,
            hilos: self.hilos,
            precargar: self.precargar,
            muestreo: muestreo.clone(),
            registro: self.registro_caidas.clone(),
            usado: None,
            faltantes: self.faltantes.clone(),
        };
        // Conexiones, sesiones y bloque local: los del respaldo (si ya se esta en uno) o los del principal.
        let mut conns: Vec<Conexion> = Vec::new();
        let mut bloque: Option<SesionBloque<'_>> = None;
        let mut sesion_fin = sesion.clone();
        let armado: Result<(), ErrorApi> = if let Some(r) = inicial {
            match rec.armar(r, &mut bloque).await {
                Ok((c, s, _)) => {
                    conns = c;
                    sesion_fin = s;
                    Ok(())
                }
                Err(e) => Err(ErrorApi::interno(e)),
            }
        } else {
            conns = self.conns.iter_mut().filter_map(Option::take).collect();
            // Las sesiones se abren en todos los nodos antes de tocar el primer bloque.
            match abrir_sesiones(&mut conns, &sesion, muestreo).await {
                Err(e) => Err(ErrorApi::interno(e)),
                Ok(()) => self
                    .primero
                    .abrir_bloque(self.motor, self.contexto_max, self.hilos, self.plan.solo)
                    .map(|b| bloque = Some(b))
                    .map_err(|e| ErrorApi::interno(e.to_string())),
            }
        };
        let r: Result<(), ErrorApi>;
        let tabla = if armado.is_ok() && (plan.solo || !conns.is_empty()) {
            let mut coord = Coordinador {
                tabla,
                bloque,
                conn: (!plan.solo).then(|| conns.remove(0)),
                local: plan.solo.then(|| Muestreador::nuevo(muestreo_local)),
                sesion: sesion_fin.clone(),
                formato: self.formato.clone(),
                dim: self.n_embd,
                paso: 0,
                ms_local: Vec::new(),
            };
            r = self
                .generar(
                    &mut coord, &mut conns, &mut rec, t, &prompt, max_tokens, n_prompt, aplicado,
                )
                .await;
            sesion_fin = coord.sesion.clone();
            let Coordinador { tabla, conn, .. } = coord;
            if let Some(c) = conn {
                conns.insert(0, c);
            }
            tabla
        } else {
            r = armado.and(Err(ErrorApi::interno("el plan no tiene nodos")));
            drop(bloque);
            tabla
        };
        let usado = rec.usado.take();
        let faltantes = std::mem::take(&mut rec.faltantes);
        // Se cierra siempre, haya salido bien o no.
        cerrar_sesiones(&mut conns, &sesion_fin).await;
        self.tabla = Some(tabla);
        match r {
            // Tras pasar a un respaldo las conexiones son las del respaldo: se sueltan y el
            // pedido siguiente decide (`preparar`) si ya se puede volver al principal.
            Ok(()) if usado.is_some() => {
                self.conns.iter_mut().for_each(|c| *c = None);
                self.en_respaldo = usado;
                self.faltantes = faltantes;
                Ok(())
            }
            Ok(()) => {
                self.conns = conns.into_iter().map(Some).collect();
                Ok(())
            }
            Err(e) => {
                if usado.is_some() {
                    self.en_respaldo = usado;
                    self.faltantes = faltantes;
                }
                Err(self.atribuir(e).await)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn generar<'m>(
        &self,
        coord: &mut Coordinador<'m>,
        resto: &mut Vec<Conexion>,
        rec: &mut Recuperador<'m>,
        t: &Trabajo,
        prompt: &[i32],
        max_tokens: u32,
        n_prompt: u32,
        aplicado: Aplicado,
    ) -> Result<(), ErrorApi> {
        let interno = |e: String| ErrorApi::interno(e);
        let inicio = Instant::now();
        let mut actual = rec.prefill(coord, resto, prompt).await.map_err(interno)?;
        let mut pos = u32::try_from(prompt.len()).unwrap_or(u32::MAX);
        // Tokens ya sampleados (para reprocesar si hay que pasar a un respaldo).
        let mut historial: Vec<u32> = Vec::new();
        let prompt_ms = inicio.elapsed().as_secs_f64() * 1000.0;
        let inicio_gen = Instant::now();
        let mut decodes = 0u32;

        let mut utf8 = Utf8Parcial::default();
        let mut filtro = FiltroStop::nuevo(t.pedido.stop.clone());
        let mut generados = 0u32;
        let mut cortado = false;
        let razon = loop {
            let id = i32::try_from(actual).map_err(|e| interno(e.to_string()))?;
            if self.entero.es_fin_de_generacion(id) {
                break "stop";
            }
            generados += 1;
            historial.push(actual);
            let (emitir, corto) = filtro.empujar(&utf8.empujar(&self.entero.bytes_de_token(id)));
            // Si el cliente se fue, nadie escucha: se corta sin seguir calculando.
            if !emitir.is_empty() {
                self.emitido.set(true);
                if t.eventos.send(Evento::Texto(emitir)).is_err() {
                    return Ok(());
                }
            }
            if corto {
                cortado = true;
                break "stop";
            }
            if generados >= max_tokens {
                break "length";
            }
            actual = rec
                .decodificar(coord, resto, id, pos, || armar_entrada(prompt, &historial))
                .await
                .map_err(interno)?;
            pos += 1;
            decodes += 1;
        };
        // Sin stop encontrado: se sueltan los bytes sueltos y lo retenido como posible stop.
        if !cortado {
            let (mut cola, _) = filtro.empujar(&utf8.terminar());
            cola.push_str(&filtro.terminar());
            if !cola.is_empty() {
                self.emitido.set(true);
                let _ = t.eventos.send(Evento::Texto(cola));
            }
        }
        let generacion_ms = inicio_gen.elapsed().as_secs_f64() * 1000.0;
        let _ = t.eventos.send(Evento::Fin {
            razon,
            n_prompt,
            n_generados: generados,
            timings: timings(prompt_ms, generacion_ms, decodes),
            aplicado,
        });
        Ok(())
    }
}

/// `tok_s` = pasos de decodificacion por segundo (0 si no hubo ninguno).
fn timings(prompt_ms: f64, generacion_ms: f64, decodes: u32) -> Timings {
    let tok_s = if decodes > 0 && generacion_ms > 0.0 {
        f64::from(decodes) / (generacion_ms / 1000.0)
    } else {
        0.0
    };
    Timings {
        prompt_ms,
        generacion_ms,
        tok_s,
    }
}

fn nombre_modelo(plan: &Path) -> String {
    plan.file_stem()
        .map_or_else(|| "dei".into(), |n| n.to_string_lossy().into_owned())
}

pub fn ejecutar(motor: &Motor, o: &Opciones) -> Result<(), String> {
    if o.formato != "f32" && o.formato != "f16" {
        return Err(format!("--formato {:?}: solo f32 o f16", o.formato));
    }
    if !(o.reconexion_s.is_finite() && o.reconexion_s >= 0.0) {
        return Err(format!(
            "--reconexion-s {}: tiene que ser un numero de segundos >= 0",
            o.reconexion_s
        ));
    }
    if !(o.espera_vuelta_s.is_finite() && (0.0..=3600.0).contains(&o.espera_vuelta_s)) {
        return Err(format!(
            "--espera-vuelta {}: tiene que ser un numero de segundos entre 0 y 3600",
            o.espera_vuelta_s
        ));
    }
    if let Some(g) = o.tope_ram_gb {
        dei_ggml::tope_ram::aplicar(g).map_err(|e| e.to_string())?;
    }
    if o.max_tokens_defecto == 0 {
        return Err("--max-tokens-defecto: tiene que ser al menos 1".into());
    }
    if o.topes.max_tokens == 0 || o.topes.max_prompt == 0 {
        return Err("--tope-tokens y --tope-prompt: tienen que ser al menos 1".into());
    }
    if !o.escuchar.ip().is_loopback() {
        if !o.permitir_red {
            return Err(format!(
                "{} no es una direccion local: DEI no tiene autenticacion y cualquiera que llegue \
                 a ese puerto usaria tu equipo. Si de verdad queres abrirlo, agrega --permitir-red",
                o.escuchar
            ));
        }
        if o.clave_api.is_none() {
            eprintln!(
                "AVISO: escuchando en {}, accesible desde otros equipos y SIN autenticacion (usa --clave-api).",
                o.escuchar
            );
        }
    }
    let clave_api = o.clave_api.as_deref().map(leer_clave_api).transpose()?;
    let clave_red = o
        .clave_red
        .as_deref()
        .map(|r| dei_red::transporte::cargar_clave_red(r).map_err(|e| e.to_string()))
        .transpose()?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let (tx, mut rx) = mpsc::channel::<Trabajo>(1);
    // Si hay calentamiento, `/health` y los pedidos lo saben desde antes de aceptar la primera conexion.
    let calentando = Arc::new(AtomicBool::new(o.calentar > 0));
    let preparacion: crate::usuario::Preparacion =
        Arc::new(std::sync::Mutex::new("paso 1 de 3: arrancando".into()));
    let red = rt.block_on(async {
        let clave = cargar_o_crear_clave(&o.clave).map_err(|e| e.to_string())?;
        let red = Arc::new(
            Red::iniciar_con(clave, false, None, o.solo_relay, clave_red)
                .map_err(|e| e.to_string())?,
        );
        red.fijar_espera_caida(std::time::Duration::from_secs(o.espera_caida_s));
        // K3a: el protocolo de usuarios se acepta desde ya; hasta estar listo contesta
        // "la red se esta preparando (paso X)".
        crate::usuario::servir(
            &red,
            tx.clone(),
            calentando.clone(),
            preparacion.clone(),
            o.topes,
        )?;
        if o.sin_lan_directa {
            red.fijar_lan_directa(false);
        }
        if !o.solo_relay {
            let real = escuchar_directo_con_respaldo(&red, o.puerto_directo).await?;
            eprintln!("escuchando directo en {real}/p2p/{}", red.peer_id);
        }
        Ok::<_, String>(red)
    })?;
    crate::usuario::fijar_paso(
        &preparacion,
        "paso 1 de 3: repartiendo el modelo entre los equipos",
    );
    let plan = Arc::new(match (&o.automatico, &o.plan) {
        (Some(a), _) => rt.block_on(crate::automatico::coordinar(&red, a))?,
        (None, Some(p)) => Plan::leer(p)?,
        (None, None) => return Err("falta --plan (o --automatico)".into()),
    });
    crate::usuario::fijar_paso(&preparacion, "paso 2 de 3: cargando el modelo");
    let hilos = crate::hilos_efectivos(o.hilos);
    let entero = motor
        .cargar_vocabulario(&plan.modelo)
        .map_err(|e| e.to_string())?;
    let info = entero.info();
    let ultima = plan
        .nodos
        .last()
        .map_or(plan.primer_bloque.hasta, |n| n.hasta);
    if ultima + 1 != info.capas {
        return Err(format!(
            "el plan llega hasta la capa {ultima} y el modelo tiene {} capas",
            info.capas
        ));
    }
    if matches!(
        entero.plantilla_chat(&[("user".into(), "hola".into())]),
        Err(ErrorGgml::SinPlantilla)
    ) {
        eprintln!(
            "AVISO: el modelo no trae plantilla de chat; /v1/chat/completions va a responder error."
        );
    }
    let tabla = TablaEmbedding::abrir(&plan.modelo).map_err(|e| e.to_string())?;
    let primero = motor
        .cargar_modelo_con(&plan.primer_bloque.ruta, o.precargar)
        .map_err(|e| e.to_string())?;
    if primero.info().capas != plan.primer_bloque.hasta + 1 {
        return Err("el primer bloque no tiene las capas que dice el plan".into());
    }
    let modelo_id = nombre_modelo(&plan.modelo);

    rt.block_on(async {
        crate::usuario::fijar_paso(&preparacion, "paso 3 de 3: conectando con los equipos");
        let conns = conectar_nodos(&red, &plan).await?;
        crate::usuario::fijar_paso(&preparacion, "");
        let listener = tokio::net::TcpListener::bind(o.escuchar)
            .await
            .map_err(|e| format!("no se pudo escuchar en {}: {e}", o.escuchar))?;
        let (red_salud, plan_salud) = (red.clone(), plan.clone());
        let publico = !o.escuchar.ip().is_loopback();
        let estado = Estado {
            trabajos: tx,
            libre: Arc::new(Semaphore::new(1)),
            calentando: calentando.clone(),
            modelo: modelo_id.clone().into(),
            salud: Arc::new(move || {
                let (r, p) = (red_salud.clone(), plan_salud.clone());
                Box::pin(sondear(r, p, PING_MAX, publico))
            }),
        };
        let mut router = api::router(estado);
        if o.escuchar.ip().is_loopback() {
            router = api::solo_local(router); // S1: ninguna pagina web habla con el modelo
        }
        let http =
            tokio::spawn(axum::serve(listener, api::proteger(router, clave_api)).into_future());
        // Linea que esperan los scripts y las pruebas, igual que `dei nodo`.
        eprintln!(
            "sirviendo {modelo_id} en http://{}/v1 (un pedido a la vez; Ctrl+C para terminar)",
            o.escuchar
        );
        let contexto_max = plan.contexto_max;
        let mut srv = Servidor {
            motor,
            entero: &entero,
            primero: &primero,
            tabla: Some(tabla),
            red,
            plan,
            conns: conns.into_iter().map(Some).collect(),
            contexto_max,
            hilos,
            formato: o.formato.clone(),
            n_embd: info.n_embd,
            reconexion: Duration::from_secs_f64(o.reconexion_s),
            publico,
            pensar: o.pensar,
            max_tokens_defecto: o.max_tokens_defecto,
            sistema: o.sistema.clone(),
            calentar: o.calentar,
            reiniciados: Vec::new(),
            registro_caidas: o.registro_caidas.clone(),
            precargar: o.precargar,
            en_respaldo: None,
            faltantes: String::new(),
            espera_vuelta: Duration::from_secs_f64(o.espera_vuelta_s),
            senal: SenalVuelta::default(),
            pendientes: Vec::new(),
            emitido: std::cell::Cell::new(false),
        };
        let t_calentar = Instant::now();
        srv.calentar(&calentando).await;
        eprintln!(
            "listo para pedidos ({:.1} s de calentamiento)",
            t_calentar.elapsed().as_secs_f64()
        );
        let mut bytes_ant = srv.red.bytes_por_via();
        loop {
            tokio::select! {
                trabajo = rx.recv() => {
                    let Some(trabajo) = trabajo else { break };
                    let r = match srv.preparar(&calentando).await {
                        Ok(()) => srv.atender_con_reintento(&trabajo, &calentando).await,
                        Err(e) => Err(e),
                    };
                    if let Err(e) = r {
                        eprintln!("pedido {} con error: {}", trabajo.id, e.mensaje);
                        let _ = trabajo.eventos.send(Evento::Error(e));
                    } else {
                        eprintln!("pedido {} atendido", trabajo.id);
                    }
                    // T3.18: bytes de datos de este pedido por conexion directa y por relay.
                    let (d, r) = srv.red.bytes_por_via();
                    eprintln!(
                        "pedido {}: bytes directa={} relay={} (acumulado: directa={d} relay={r})",
                        trabajo.id, d - bytes_ant.0, r - bytes_ant.1
                    );
                    bytes_ant = (d, r);
                    // Un nodo que reconecto durante este pedido se recalienta antes del siguiente.
                    srv.recalentar_reiniciados(&calentando, false).await;
                }
                _ = tokio::signal::ctrl_c() => break,
            }
        }
        http.abort();
        Ok(())
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn estados(caidos: bool) -> Vec<EstadoNodo> {
        vec![EstadoNodo {
            nodo: "n".into(),
            rtt_ms: (!caidos).then_some(1.0),
            error: caidos.then(|| "x".into()),
        }]
    }

    #[tokio::test]
    async fn el_sondeo_reintenta_hasta_que_contesten_o_se_acabe_la_espera() {
        let ms = Duration::from_millis;
        // Contesta al tercer intento: se vuelve antes del tope.
        let mut n = 0;
        let r = sondear_con_reintento(
            |_| {
                n += 1;
                std::future::ready(estados(n < 3))
            },
            |_| true,
            ms(2000),
            ms(5),
        )
        .await;
        assert!(r[0].error.is_none());
        assert_eq!(n, 3);
        // Todos contestan de entrada: un solo sondeo.
        let mut n = 0;
        sondear_con_reintento(
            |_| {
                n += 1;
                std::future::ready(estados(false))
            },
            |_| true,
            ms(2000),
            ms(5),
        )
        .await;
        assert_eq!(n, 1);
        // Nunca contesta: corta cerca del tope y devuelve el error.
        let t = Instant::now();
        let r = sondear_con_reintento(
            |_| std::future::ready(estados(true)),
            |_| true,
            ms(100),
            ms(10),
        )
        .await;
        assert!(r[0].error.is_some());
        assert!(t.elapsed() >= ms(100) && t.elapsed() < ms(1000));
        // Espera 0: un solo sondeo, sin reintento.
        let mut n = 0;
        sondear_con_reintento(
            |_| {
                n += 1;
                std::future::ready(estados(true))
            },
            |_| true,
            ms(0),
            ms(5),
        )
        .await;
        assert_eq!(n, 1);
    }

    fn estado_de(ok: bool) -> EstadoNodo {
        estados(!ok).remove(0)
    }

    #[tokio::test]
    async fn rep1_el_nodo_con_latido_viejo_se_vuelve_a_sondear_aunque_no_haya_senal() {
        let ms = Duration::from_millis;
        // Nodo 0 caido de verdad (marcado); nodo 1 contesta recien al segundo sondeo.
        let mut n = 0;
        let r = sondear_para_pedido(
            |_| {
                n += 1;
                std::future::ready(vec![estado_de(false), estado_de(n >= 2)])
            },
            |i| i == 0,
            Duration::ZERO,
            ms(2000),
            ms(5),
        )
        .await;
        assert!(r[0].error.is_some());
        assert!(
            r[1].error.is_none(),
            "el nodo 1 sigue sin contestar tras {n} sondeos"
        );
        // Con solo el marcado sin contestar no se espera: un solo sondeo.
        let mut n = 0;
        let t = Instant::now();
        sondear_para_pedido(
            |_| {
                n += 1;
                std::future::ready(vec![estado_de(false), estado_de(true)])
            },
            |i| i == 0,
            Duration::ZERO,
            ms(2000),
            ms(5),
        )
        .await;
        assert_eq!(n, 1);
        assert!(t.elapsed() < ms(500));
    }
    #[test]
    fn t219_circuito_cerrado_se_reintenta_solo_sin_texto_y_sin_limite() {
        let cerrado = "circuito por relay cerrado: connection is closed";
        assert!(reintentable(cerrado, false));
        assert!(reintentable(
            &format!("nodo 1 no responde (error original: {cerrado})"),
            false
        ));
        let latido = "nodo 12D3KooWX caido (ConexionCerrada) tras 690 ms sin latido";
        assert!(reintentable(latido, false) && !reintentable(latido, true));
        assert!(!reintentable(
            "nodo X caido (Silencio) tras 3000 ms sin latido",
            false
        ));
        assert!(!reintentable(cerrado, true));
        assert!(!reintentable(
            "circuito por relay cerrado por limite de bytes/tiempo",
            false
        ));
        assert!(!reintentable("el prompt no tiene tokens", false));
    }

    #[test]
    fn t220_sesion_desconocida_se_reintenta_solo_sin_texto() {
        let m = "nodo 1 respondio error sesion_desconocida: no hay esa sesion";
        assert!(reintentable(m, false));
        assert!(!reintentable(m, true));
        assert!(sesion_perdida(m));
        assert!(!sesion_perdida("paso_fuera_de_orden"));
        let e = |m: &str| ErrorApi::interno(m.to_string());
        let claro = error_sesion_perdida(e(m), true);
        assert_eq!(claro.estado, 503);
        assert!(claro.mensaje.contains("ya habia enviado texto"));
        assert_eq!(error_sesion_perdida(e(m), false).estado, 503);
        assert_eq!(error_sesion_perdida(e("otra cosa"), true).estado, 500);
    }

    #[test]
    fn la_espera_de_vuelta_solo_va_con_senal() {
        let (espera, t0) = (Duration::from_secs(5), Instant::now());
        let dt = Duration::from_millis;
        let mut s = SenalVuelta::default();
        // Primer pedido tras la caida: espera.
        assert_eq!(s.espera(espera, None), espera);
        s.ultimo = Some(t0);
        // Caido sin senales (ni actividad nueva): el 2.o y el 3.er pedido no esperan.
        assert_eq!(s.espera(espera, None), Duration::ZERO);
        assert_eq!(s.espera(espera, Some(t0 - dt(1))), Duration::ZERO);
        s.ultimo = Some(t0 + dt(10));
        assert_eq!(s.espera(espera, Some(t0)), Duration::ZERO);
        // Conexion nueva despues del ultimo sondeo: el pedido siguiente espera.
        assert_eq!(s.espera(espera, Some(t0 + dt(20))), espera);
    }

    #[tokio::test]
    async fn el_ultimo_ping_no_pasa_del_tope() {
        let ms = Duration::from_millis;
        let mut topes = Vec::new();
        sondear_con_reintento(
            |t| {
                topes.push(t);
                std::future::ready(estados(true))
            },
            |_| true,
            ms(60),
            ms(20),
        )
        .await;
        assert_eq!(topes[0], None);
        assert!(topes[1..].iter().all(|t| t.is_some_and(|t| t <= ms(60))));
    }

    #[test]
    fn el_sistema_fijo_solo_se_antepone_si_el_pedido_no_trae_uno() {
        let u = vec![("user".to_string(), "hola".to_string())];
        assert_eq!(con_sistema(u.clone(), None), u);
        let con = con_sistema(u.clone(), Some("breve"));
        assert_eq!(con[0], ("system".to_string(), "breve".to_string()));
        assert_eq!(con[1..], u[..]);
        let propio = vec![("system".to_string(), "mio".to_string()), u[0].clone()];
        assert_eq!(con_sistema(propio.clone(), Some("breve")), propio);
    }

    #[test]
    fn calentar_cero_no_genera_nada_y_n_pide_exactamente_n_tokens() {
        assert!(pedido_de_calentamiento(0).is_none());
        let p = pedido_de_calentamiento(64).unwrap();
        assert_eq!(p.max_tokens, Some(64));
        assert!(p.temperatura.abs() < 1e-9 && !p.stream);
        assert_eq!(p.mensajes.len(), 1);
    }

    #[test]
    fn recalentar_una_sola_vez_y_solo_con_calentar() {
        let mut p = vec![1, 1, 0];
        assert_eq!(tomar_reiniciados(&mut p, 32), vec![0, 1]);
        // Segunda toma sin nuevas reconexiones: nada que recalentar.
        assert!(tomar_reiniciados(&mut p, 32).is_empty());
        // Sin --calentar no se recalienta, y los pendientes se descartan.
        let mut p = vec![2];
        assert!(tomar_reiniciados(&mut p, 0).is_empty() && p.is_empty());
    }

    #[test]
    fn timings_cuentan_solo_decodes() {
        let t = timings(50.0, 2000.0, 20);
        assert!((t.tok_s - 10.0).abs() < 1e-9);
        assert!((t.prompt_ms - 50.0).abs() < 1e-9);
        // Sin ningun decode (el primer token ya era el fin) no hay velocidad que medir.
        assert!(timings(5.0, 0.0, 0).tok_s.abs() < 1e-9);
        assert!(timings(5.0, 10.0, 0).tok_s.abs() < 1e-9);
    }

    /// Plan con un nodo en un puerto cerrado de loopback: el ping falla rapido.
    async fn estado_de_nodo_caido(publico: bool) -> (Arc<Plan>, EstadoNodo) {
        const PEER: &str = "12D3KooWDpJ7As7BWAwRMfu1VU2WCqNjvq387JEYKDBj4kx6nXTN";
        let plan = Arc::new(
            Plan::desde_texto(&format!(
                "modelo = \"m.gguf\"
[primer_bloque]
ruta = \"a.gguf\"
hasta = 7
[[nodos]]
                 multiaddr = \"/ip4/127.0.0.1/tcp/1/p2p/{PEER}\"
ruta = \"b.gguf\"
desde = 8
hasta = 15
sha256 = \"{}\"
",
                "ab".repeat(32)
            ))
            .unwrap(),
        );
        let dir = tempfile::tempdir().unwrap();
        let red = Arc::new(
            Red::iniciar(cargar_o_crear_clave(&dir.path().join("k")).unwrap(), false).unwrap(),
        );
        let mut v = sondear(red, plan.clone(), PING_MAX, publico).await;
        (plan, v.remove(0))
    }

    #[tokio::test]
    async fn con_la_api_publica_no_se_muestra_multiaddr_ni_identidad() {
        let (plan, e) = estado_de_nodo_caido(true).await;
        let todo = format!("{e:?} {}", nombre_nodo(&plan, 0, true));
        assert!(
            !todo.contains("127.0.0.1") && !todo.contains("12D3Koo"),
            "{todo}"
        );
        assert_eq!(e.nodo, "nodo 0 (capas 8..=15)");
        assert_eq!(e.error.as_deref(), Some("no responde"));
        assert_eq!(nombre_nodo(&plan, 0, true), "el nodo 0 (capas 8..=15)");
    }

    #[tokio::test]
    async fn en_loopback_se_muestra_como_en_t1_9() {
        let (plan, e) = estado_de_nodo_caido(false).await;
        assert!(
            e.nodo.contains("127.0.0.1") && e.nodo.contains("capas 8..=15"),
            "{e:?}"
        );
        assert!(e.error.is_some_and(|m| m != "no responde"));
        assert!(nombre_nodo(&plan, 0, false).contains("12D3Koo"));
    }

    #[test]
    fn la_identidad_distinta_no_se_reintenta() {
        assert!(es_error_de_identidad(
            "el nodo 0 (x): contesto otra identidad (A) que la del plan (B)"
        ));
        assert!(es_error_de_identidad("Dial error: Unexpected peer ID abc"));
        assert!(!es_error_de_identidad("el nodo 0 (x): connection refused"));
    }
}
