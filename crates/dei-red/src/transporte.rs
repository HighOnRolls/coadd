// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// El derive de NetworkBehaviour genera codigo con un warning propio (unreachable_code).
#![allow(unreachable_code)]

//! Transporte: TCP + Noise + Yamux, protocolo `/dei/pipeline/0` sobre streams de libp2p.

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use libp2p::core::ConnectedPoint;
use libp2p::core::transport::Transport;
use libp2p::core::upgrade::Version;
use libp2p::dns;
use libp2p::futures::future::Either;
use libp2p::futures::{AsyncRead, AsyncWrite, AsyncWriteExt, StreamExt};
use libp2p::pnet::{PnetConfig, PreSharedKey};
use libp2p::swarm::behaviour::toggle::Toggle;
use libp2p::swarm::dial_opts::{DialOpts, PeerCondition};
use libp2p::swarm::{ConnectionId, DialError, NetworkBehaviour, SwarmEvent};
use libp2p::{
    Multiaddr, PeerId, Stream, StreamProtocol, autonat, dcutr, identify, identity, mdns, multiaddr,
    noise, ping, relay, tcp, yamux,
};
use libp2p_stream as stream;
use tokio::sync::{mpsc, oneshot};

use crate::cuadro::{LIMITE_POR_DEFECTO, escribir_cuadro, leer_cuadro};
use crate::error::ErrorRed;
use crate::latido::{ESPERA_CAIDA_POR_DEFECTO, INTERVALO, Salud};
use crate::mensajes::{Mensaje, Sobre, VERSION_MAYOR};
use crate::miembro::{self, PROTOCOLO_MIEMBRO};

pub const PROTOCOLO: StreamProtocol = StreamProtocol::new("/dei/pipeline/0");
/// T3.17: pedidos de chat de un miembro al coordinador (PROTOCOLO.md seccion 5.7).
pub const PROTOCOLO_USUARIO: StreamProtocol = StreamProtocol::new("/dei/pedido-usuario/1");

/// R1: relay abierto compilado (Hetzner, sin clave de red: lo comparten todas las redes).
pub const RELAYS_ABIERTOS: &[&str] =
    &["/ip4/2.29.186.152/tcp/4001/p2p/12D3KooWD5dLnotw5yvVUSNgsBQ6kkDmdcbrudEiiJ3ziE2LBrpW"];

/// R1: relays abiertos que se suman a los compilados (remoto firmado, invitacion, pruebas).
/// shortcut: global del proceso (los 5 puntos que crean una `Red` lo leen sin cambiar firma);
/// pasarlo a parametro si un mismo proceso necesita dos listas distintas.
static REGISTRADOS: Mutex<Vec<Multiaddr>> = Mutex::new(Vec::new());

/// R1: agrega relays abiertos (con `/p2p/<id>`) a los que usan las `Red` que se creen despues.
pub fn fijar_relays_abiertos(nuevos: &[Multiaddr]) {
    if let Ok(mut v) = REGISTRADOS.lock() {
        for n in nuevos {
            if !v.contains(n) {
                v.push(n.clone());
            }
        }
    }
}

/// R1: relays abiertos conocidos: los compilados y los agregados con `fijar_relays_abiertos`.
pub fn relays_abiertos() -> Vec<Multiaddr> {
    // SOLO PARA PRUEBAS (R2): con esta variable no cuentan los compilados (un relay local de prueba).
    let compilados: &[&str] = if std::env::var_os("DEI_SOLO_RELAYS_REGISTRADOS").is_some() {
        &[]
    } else {
        RELAYS_ABIERTOS
    };
    let mut v: Vec<Multiaddr> = compilados.iter().filter_map(|t| t.parse().ok()).collect();
    if let Ok(r) = REGISTRADOS.lock() {
        for d in r.iter() {
            if !v.contains(d) {
                v.push(d.clone());
            }
        }
    }
    v
}

fn peer_de_dir(m: &Multiaddr) -> Option<PeerId> {
    m.iter().find_map(|p| match p {
        multiaddr::Protocol::P2p(id) => Some(id),
        _ => None,
    })
}

/// `dir` (direccion marcada) es la de alguno de los `abiertos`: mismo PeerId si ambas lo traen,
/// si no mismo host y puerto.
fn es_abierta(dir: &Multiaddr, abiertos: &[Multiaddr]) -> bool {
    fn base(m: &Multiaddr) -> Vec<multiaddr::Protocol<'_>> {
        m.iter().take(2).collect()
    }
    abiertos
        .iter()
        .any(|a| match (peer_de_dir(dir), peer_de_dir(a)) {
            (Some(x), Some(y)) => x == y,
            _ => base(dir) == base(a),
        })
}

/// R1: estado de membresia por par: `true` = miembro; `false` = desafio en curso; ausente = ninguno.
type Membresia = Arc<Mutex<HashMap<PeerId, bool>>>;

fn estado_miembro(m: &Membresia, peer: &PeerId) -> Option<bool> {
    m.lock().ok().and_then(|g| g.get(peer).copied())
}

/// Espera (hasta el plazo del desafio) a que se resuelva el desafio pendiente de `peer`.
/// `Some(true)` miembro, `None` sin estado (no conectado o cortado), `Some(false)` plazo vencido.
async fn esperar_miembro(m: &Membresia, peer: &PeerId) -> Option<bool> {
    let fin = tokio::time::Instant::now() + miembro::PLAZO;
    loop {
        match estado_miembro(m, peer) {
            Some(false) if tokio::time::Instant::now() < fin => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            r => return r,
        }
    }
}

/// Cierra un desafio: miembro si salio bien; si no, log claro y aviso al swarm para cortar.
fn resolver_desafio(
    m: &Membresia,
    tx: &mpsc::UnboundedSender<PeerId>,
    peer: PeerId,
    r: Result<(), String>,
) {
    match r {
        Ok(()) => {
            if let Ok(mut g) = m.lock() {
                g.insert(peer, true);
            }
        }
        Err(e) => {
            eprintln!(
                "red: {peer} queda afuera: no paso el desafio de membresia ({e}); {MSG_CLAVE_RED}"
            );
            let _ = tx.send(peer);
        }
    }
}

/// 32 bytes de una clave de red (el formato de texto de pnet termina en la linea hexadecimal).
fn bytes_de_clave(c: &ClaveRed) -> [u8; 32] {
    let t = c.to_string();
    let hex = t.lines().last().unwrap_or_default().trim();
    let mut r = [0u8; 32];
    for (i, b) in r.iter_mut().enumerate() {
        *b = hex
            .get(2 * i..2 * i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .unwrap_or(0);
    }
    r
}

#[derive(NetworkBehaviour)]
struct Comportamiento {
    stream: stream::Behaviour,
    mdns: Toggle<mdns::tokio::Behaviour>,
    // Atravesar NAT sin abrir puertos (T1.10): reservas en un relay, hole punching, deteccion de NAT.
    relay_cliente: relay::client::Behaviour,
    relay_servidor: Toggle<relay::Behaviour>,
    dcutr: Toggle<dcutr::Behaviour>,
    identify: identify::Behaviour,
    autonat_cliente: autonat::v2::client::Behaviour,
    autonat_servidor: autonat::v2::server::Behaviour,
    // Latido (T2.3): el ping estandar; la caida la decide `latido::Salud`, no el ping.
    ping: ping::Behaviour,
}

/// Limites de un relay v2 propio. Los de rust-libp2p por defecto (2 min y 128 KiB por circuito)
/// no alcanzan para llevar datos: ~16 tokens.
#[derive(Debug, Clone, Copy)]
pub struct ConfigRelay {
    pub max_circuito_bytes: u64,
    pub max_circuito_seg: u64,
    pub max_reservas: usize,
    /// Reservas simultaneas maximas por par.
    pub max_reservas_por_par: usize,
    /// Circuitos simultaneos maximos en total.
    pub max_circuitos: usize,
    /// Circuitos simultaneos maximos por par.
    pub max_circuitos_por_par: usize,
}

impl Default for ConfigRelay {
    /// Topes de un relay publico (T3.19): 32 GiB y 24 h por circuito (T2.14: los ensayos duran horas).
    fn default() -> Self {
        Self {
            max_circuito_bytes: 32 << 30,
            max_circuito_seg: 24 * 3600,
            max_reservas: 128,
            max_reservas_por_par: 4,
            // Red chica: un pipeline usa 1 circuito por nodo remoto; los defaults de libp2p son 16 y 4.
            max_circuitos: 64,
            max_circuitos_por_par: 8,
        }
    }
}

impl ConfigRelay {
    fn a_libp2p(self) -> relay::Config {
        relay::Config {
            max_circuit_bytes: self.max_circuito_bytes,
            max_circuit_duration: Duration::from_secs(self.max_circuito_seg),
            max_reservations: self.max_reservas,
            max_reservations_per_peer: self.max_reservas_por_par,
            max_circuits: self.max_circuitos,
            max_circuits_per_peer: self.max_circuitos_por_par,
            // T2.17: sin limite de tasa. Los de libp2p (bolsa de 30 circuitos por par, +1 cada 2 min,
            // y se gasta aunque el destino no exista) cortaban el 31.er arranque de `servir` con
            // "resource limit exceeded"; el tope de circuitos ya acota el uso.
            reservation_rate_limiters: Vec::new(),
            circuit_src_rate_limiters: Vec::new(),
            ..Default::default()
        }
    }
}

/// Resultado de DCUtR por par: `true` si se logro una conexion directa.
type Directos = Arc<Mutex<HashMap<PeerId, bool>>>;

/// T3.18: pares con los que hay al menos una conexion que no es de relay.
type Vias = Arc<Mutex<HashSet<PeerId>>>;

/// T3.21: streams abiertos por par (un `Weak` por stream; muere con el `Contado`).
type Vivos = Arc<Mutex<HashMap<PeerId, Vec<Weak<()>>>>>;

/// T3.21: gracia antes de cerrar la conexion de relay (cubre streams que se estaban abriendo).
const GRACIA_CIERRE_RELAY: Duration = Duration::from_secs(1);

/// T3.18: bytes de los streams de datos, separados por la conexion que habia con el par al moverlos.
#[derive(Debug, Default)]
pub struct Bytes {
    pub directa: AtomicU64,
    pub relay: AtomicU64,
}

/// Stream que cuenta lo que lee y escribe (T3.18). Al cerrarse la conexion por relay cuando aparece
/// una directa, la via que se anota es la unica que puede estar usandose.
struct Contado {
    s: Stream,
    peer: PeerId,
    vias: Vias,
    bytes: Arc<Bytes>,
    /// T3.21: mientras viva, la conexion de relay no se cierra.
    _vivo: Arc<()>,
}

/// T3.21: anota un stream nuevo de `peer`; el `Arc` devuelto se guarda en el `Contado`.
fn anotar_vivo(vivos: &Vivos, peer: PeerId) -> Arc<()> {
    let t = Arc::new(());
    if let Ok(mut m) = vivos.lock() {
        let v = m.entry(peer).or_default();
        v.retain(|w| w.strong_count() > 0);
        v.push(Arc::downgrade(&t));
    }
    t
}

impl Contado {
    fn contar(&self, n: usize) {
        let directa = self.vias.lock().is_ok_and(|v| v.contains(&self.peer));
        let c = if directa {
            &self.bytes.directa
        } else {
            &self.bytes.relay
        };
        c.fetch_add(n as u64, Ordering::Relaxed);
    }
}

impl AsyncRead for Contado {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<std::io::Result<usize>> {
        let r = Pin::new(&mut self.s).poll_read(cx, buf);
        if let Poll::Ready(Ok(n)) = &r {
            self.contar(*n);
        }
        r
    }
}

impl AsyncWrite for Contado {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let r = Pin::new(&mut self.s).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = &r {
            self.contar(*n);
        }
        r
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.s).poll_flush(cx)
    }

    fn poll_close(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.s).poll_close(cx)
    }
}

/// Direccion IPv4 privada (10/8, 172.16/12, 192.168/16) de una direccion TCP directa (no de circuito).
fn ip4_lan(m: &Multiaddr) -> Option<Ipv4Addr> {
    let mut it = m.iter();
    let Some(multiaddr::Protocol::Ip4(ip)) = it.next() else {
        return None;
    };
    let tcp = matches!(it.next(), Some(multiaddr::Protocol::Tcp(_)));
    let circuito = m
        .iter()
        .any(|p| matches!(p, multiaddr::Protocol::P2pCircuit));
    (tcp && !circuito && ip.is_private()).then_some(ip)
}

/// T3.18: de las `ajenas` (listen_addrs de un par), las IPv4 privadas de la misma subred que alguna
/// direccion `propias`. shortcut: la mascara no se conoce (libp2p da solo la IP), se asume /24; una
/// LAN 10.x o 172.16.x mas ancha que /24 queda por relay hasta que se lea la mascara real.
pub fn candidatas_lan(propias: &[Multiaddr], ajenas: &[Multiaddr]) -> Vec<Multiaddr> {
    let mias: Vec<Ipv4Addr> = propias.iter().filter_map(ip4_lan).collect();
    ajenas
        .iter()
        .filter(|a| {
            ip4_lan(a).is_some_and(|ip| mias.iter().any(|m| m.octets()[..3] == ip.octets()[..3]))
        })
        .cloned()
        .collect()
}

/// Pares cuya conexion por relay se cerro (limite del relay u otra falla del circuito).
type Cortados = Arc<Mutex<HashMap<PeerId, String>>>;

/// T2.16: `true` solo si la causa del cierre es un limite del relay (bytes, tiempo o recursos);
/// una conexion cortada ("connection aborted", "connection is closed") no lo es.
pub fn causa_es_limite(causa: &str) -> bool {
    let c = causa.to_lowercase();
    c.contains("max circuit") || c.contains("limit") || c.contains("timed out")
}

/// Texto de log de un circuito cerrado con la `causa` dada (T2.16).
pub fn describir_cierre(causa: &str) -> String {
    if causa_es_limite(causa) {
        format!("circuito cerrado por limite {causa}")
    } else {
        format!("circuito cerrado: {causa}")
    }
}

/// Mensaje que ve el pedido cuando el relay corta el circuito por un limite.
pub const MSG_CIRCUITO_CORTADO: &str = "circuito por relay cerrado por limite de bytes/tiempo";

/// Mensaje del pedido segun la causa (T2.16): "por limite" solo si lo fue.
fn mensaje_corte(causa: &str) -> String {
    if causa_es_limite(causa) {
        MSG_CIRCUITO_CORTADO.into()
    } else {
        format!("circuito por relay cerrado: {causa}")
    }
}

enum Orden {
    Escuchar(Multiaddr, oneshot::Sender<Result<Multiaddr, String>>),
    /// El `bool` pide rehacer la conexion: cierra la vieja y marca aunque libp2p la crea viva (T3.15).
    Marcar(Multiaddr, bool, oneshot::Sender<Result<PeerId, String>>),
    /// T2.16: cierra las conexiones con el par (p. ej. una conexion muerta a medias con el relay).
    Desconectar(PeerId),
}

/// Lee la identidad Ed25519 de `ruta`; si no existe la genera y la guarda (PROTOCOLO seccion 2).
pub fn cargar_o_crear_clave(ruta: &Path) -> Result<identity::Keypair, ErrorRed> {
    if ruta.exists() {
        let bytes = std::fs::read(ruta)?;
        return identity::Keypair::from_protobuf_encoding(&bytes).map_err(|e| {
            ErrorRed::Transporte(format!("clave invalida en {}: {e}", ruta.display()))
        });
    }
    let clave = identity::Keypair::generate_ed25519();
    let bytes = clave
        .to_protobuf_encoding()
        .map_err(|e| ErrorRed::Transporte(e.to_string()))?;
    std::fs::write(ruta, bytes)?;
    Ok(clave)
}

/// Clave de red privada (pnet de libp2p, PROTOCOLO "Red privada"): 32 bytes compartidos.
pub type ClaveRed = PreSharedKey;

/// Tiempo maximo del handshake de transporte (pnet + noise + yamux).
const TIEMPO_HANDSHAKE: Duration = Duration::from_secs(3);

/// Mensaje cuando el handshake de transporte falla y la red puede ser privada.
pub const MSG_CLAVE_RED: &str = "la clave de red no coincide o falta";

/// Guarda `bytes` como clave de red en `ruta` (formato `/key/swarm/psk/1.0.0/`); no pisa un archivo.
pub fn guardar_clave_red(ruta: &Path, bytes: [u8; 32]) -> Result<ClaveRed, ErrorRed> {
    if ruta.exists() {
        return Err(ErrorRed::Transporte(format!(
            "{} ya existe; no se pisa",
            ruta.display()
        )));
    }
    let clave = PreSharedKey::new(bytes);
    std::fs::write(
        ruta,
        format!(
            "{clave}
"
        ),
    )?;
    Ok(clave)
}

/// Lee una clave de red de `ruta`.
pub fn cargar_clave_red(ruta: &Path) -> Result<ClaveRed, ErrorRed> {
    let texto = std::fs::read_to_string(ruta)?;
    texto.parse::<PreSharedKey>().map_err(|e| {
        ErrorRed::Transporte(format!("clave de red invalida en {}: {e}", ruta.display()))
    })
}

/// Un nodo de red: identidad, swarm (en una tarea de tokio) y acceso a los streams.
pub struct Red {
    pub peer_id: PeerId,
    pub limite: usize,
    /// Modo de prueba: sin DCUtR ni conexiones directas.
    pub solo_relay: bool,
    control: stream::Control,
    ordenes: mpsc::Sender<Orden>,
    directos: Directos,
    cortados: Cortados,
    pub(crate) salud: Salud,
    espera_caida_ms: Arc<AtomicU64>,
    vias: Vias,
    bytes: Arc<Bytes>,
    vivos: Vivos,
    lan: Arc<AtomicBool>,
    /// K3b: direcciones locales que desaparecieron (cambio de interfaz); el vigia del relay lo mira.
    cambios_dir: Arc<AtomicU64>,
    /// R1: con clave de red, quien llega sin pnet (circuito por relay) debe pasar el desafio.
    clave_miembro: Option<[u8; 32]>,
    membresia: Membresia,
}

impl Red {
    /// Arranca el nodo. Debe llamarse dentro de un runtime de tokio.
    pub fn iniciar(clave: identity::Keypair, con_mdns: bool) -> Result<Self, ErrorRed> {
        Self::iniciar_con(clave, con_mdns, None, false, None)
    }

    /// Como `iniciar`; con `relay` el nodo ademas sirve de relay v2 para otros. Con `solo_relay`
    /// no usa DCUtR y solo marca direcciones `/p2p-circuit` (modo de prueba, T1.28). Con `clave_red`
    /// el TCP hace el handshake pnet antes de noise: solo entra quien tiene la misma clave (T3.1).
    pub fn iniciar_con(
        clave: identity::Keypair,
        con_mdns: bool,
        relay: Option<ConfigRelay>,
        solo_relay: bool,
        clave_red: Option<ClaveRed>,
    ) -> Result<Self, ErrorRed> {
        Self::iniciar_con_abiertos(
            clave,
            con_mdns,
            relay,
            solo_relay,
            clave_red,
            relays_abiertos(),
        )
    }

    /// Como `iniciar_con`, con la lista explicita de relays abiertos (R1). Al marcar a uno de ellos no
    /// se hace pnet (no tienen clave: los comparten todas las redes) y quedan exentos del desafio de
    /// membresia; toda otra conexion sin pnet (circuito por relay) debe pasar `/dei/miembro/1`.
    pub fn iniciar_con_abiertos(
        clave: identity::Keypair,
        con_mdns: bool,
        relay: Option<ConfigRelay>,
        solo_relay: bool,
        clave_red: Option<ClaveRed>,
        abiertos: Vec<Multiaddr>,
    ) -> Result<Self, ErrorRed> {
        let clave_miembro = clave_red.as_ref().map(bytes_de_clave);
        let exentos: Arc<HashSet<PeerId>> =
            Arc::new(abiertos.iter().filter_map(peer_de_dir).collect());
        let abiertos: Arc<Vec<Multiaddr>> = Arc::new(abiertos);
        let abiertos_transporte = abiertos.clone();
        let peer_id = clave.public().to_peer_id();
        let falla = |e: &dyn std::fmt::Display| ErrorRed::Transporte(e.to_string());
        let mut swarm = libp2p::SwarmBuilder::with_existing_identity(clave)
            .with_tokio()
            .with_other_transport(|k| {
                // TCP_NODELAY: mensajes chicos de ida y vuelta; DEI_NODELAY=0 lo apaga (solo para medir, T1.3b).
                let cfg = tcp::Config::default()
                    .nodelay(std::env::var("DEI_NODELAY").as_deref() != Ok("0"));
                let seguridad = noise::Config::new(k)?;
                // `/dns4/..` y `/dns6/..` se resuelven antes del TCP (T3.4: relays por nombre).
                let tcp = dns::tokio::Transport::system(tcp::tokio::Transport::new(cfg))?;
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(
                    tcp.and_then(move |socket, punto| {
                        // R1: a un relay abierto se lo marca sin pnet (no tiene clave).
                        let psk = clave_red.filter(|_| {
                            !matches!(&punto, ConnectedPoint::Dialer { address, .. }
                                if es_abierta(address, &abiertos_transporte))
                        });
                        async move {
                            match psk {
                                Some(psk) => PnetConfig::new(psk)
                                    .handshake(socket)
                                    .await
                                    .map(Either::Left),
                                None => Ok(Either::Right(socket)),
                            }
                        }
                    })
                    .upgrade(Version::V1Lazy)
                    .authenticate(seguridad)
                    .multiplex(yamux::Config::default())
                    // Con clave distinta pnet no falla: noise recibe basura y espera. Se corta el
                    // handshake (no la conexion ya armada) a los 3 s.
                    .timeout(TIEMPO_HANDSHAKE),
                )
            })
            .map_err(|e| falla(&e))?
            .with_relay_client(noise::Config::new, yamux::Config::default)
            .map_err(|e| falla(&e))?
            .with_behaviour(|k, relay_cliente| {
                let mdns = if con_mdns {
                    Some(mdns::tokio::Behaviour::new(
                        mdns::Config::default(),
                        k.public().to_peer_id(),
                    )?)
                } else {
                    None
                };
                let yo = k.public().to_peer_id();
                let relay_servidor = relay.map(|c| {
                    let cfg = c.a_libp2p();
                    relay::Behaviour::new(yo, cfg)
                });
                Ok(Comportamiento {
                    stream: stream::Behaviour::new(),
                    mdns: mdns.into(),
                    relay_cliente,
                    relay_servidor: relay_servidor.into(),
                    dcutr: (!solo_relay).then(|| dcutr::Behaviour::new(yo)).into(),
                    identify: identify::Behaviour::new(identify::Config::new(
                        "/dei/id/0".into(),
                        k.public(),
                    )),
                    autonat_cliente: autonat::v2::client::Behaviour::default(),
                    autonat_servidor: autonat::v2::server::Behaviour::default(),
                    // Timeout alto: libp2p no cierra la conexion por su cuenta, decide `Salud`.
                    ping: ping::Behaviour::new(
                        ping::Config::new()
                            .with_interval(INTERVALO)
                            .with_timeout(Duration::from_secs(3600)),
                    ),
                })
            })
            .map_err(|e| falla(&e))?
            .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(3600)))
            .build();
        let control = swarm.behaviour().stream.new_control();
        let (ordenes, mut rx) = mpsc::channel::<Orden>(8);
        let directos: Directos = Arc::default();
        let directos_tarea = directos.clone();
        let cortados: Cortados = Arc::default();
        let cortados_tarea = cortados.clone();
        let es_relay = relay.is_some();
        let salud = Salud::default();
        let salud_tarea = salud.clone();
        let espera_caida_ms = Arc::new(AtomicU64::new(
            u64::try_from(ESPERA_CAIDA_POR_DEFECTO.as_millis()).unwrap_or(u64::MAX),
        ));
        let espera_tarea = espera_caida_ms.clone();
        let vias: Vias = Arc::default();
        let vias_tarea = vias.clone();
        let vivos: Vivos = Arc::default();
        let vivos_tarea = vivos.clone();
        let lan = Arc::new(AtomicBool::new(!solo_relay));
        let lan_tarea = lan.clone();
        let cambios_dir = Arc::new(AtomicU64::new(0));
        let cambios_tarea = cambios_dir.clone();
        // R1: membresia. `tx_fallo` avisa al swarm que corte a un par que no paso el desafio.
        let yo_id = peer_id;
        let membresia: Membresia = Arc::default();
        let membresia_tarea = membresia.clone();
        let (tx_fallo, mut rx_fallo) = mpsc::unbounded_channel::<PeerId>();
        let control_tarea = control.clone();
        if let Some(clave) = clave_miembro {
            let mut entrantes = control
                .clone()
                .accept(PROTOCOLO_MIEMBRO)
                .map_err(|e| ErrorRed::Transporte(e.to_string()))?;
            let (m, tx) = (membresia.clone(), tx_fallo.clone());
            tokio::spawn(async move {
                while let Some((otro, mut s)) = entrantes.next().await {
                    let (m, tx) = (m.clone(), tx.clone());
                    tokio::spawn(async move {
                        let r = tokio::time::timeout(
                            miembro::PLAZO,
                            miembro::desafiar(&mut s, &clave, &peer_id, &otro, false),
                        )
                        .await;
                        resolver_desafio(
                            &m,
                            &tx,
                            otro,
                            r.map_err(|_| "sin respuesta en 5 s".to_string())
                                .and_then(|x| x),
                        );
                        let _ = s.close().await;
                    });
                }
            });
        }

        tokio::spawn(async move {
            let mut escuchas: HashMap<_, oneshot::Sender<Result<Multiaddr, String>>> =
                HashMap::new();
            let mut marcados: HashMap<ConnectionId, oneshot::Sender<Result<PeerId, String>>> =
                HashMap::new();
            let mut reloj = tokio::time::interval(Duration::from_millis(100));
            // T3.18: direcciones propias de escucha, conexiones por par y marcados directos por LAN en curso.
            let mut propias: Vec<Multiaddr> = Vec::new();
            let mut conns: HashMap<PeerId, Vec<(ConnectionId, bool)>> = HashMap::new();
            let mut lan_en_curso: HashMap<ConnectionId, (PeerId, Multiaddr)> = HashMap::new();
            // T3.21: pares con directa y relay a la vez: la de relay se cierra al terminar sus streams.
            let mut cierre_relay: HashMap<PeerId, (Instant, Vec<Weak<()>>)> = HashMap::new();
            loop {
                tokio::select! {
                    _ = reloj.tick() => {
                        salud_tarea.revisar(Duration::from_millis(espera_tarea.load(Ordering::Relaxed)));
                        cierre_relay.retain(|peer, (desde, viejos)| {
                            let rels: Vec<ConnectionId> = conns.get(peer).into_iter().flatten()
                                .filter(|(_, r)| *r).map(|(id, _)| *id).collect();
                            if rels.is_empty() { return false; }
                            if desde.elapsed() < GRACIA_CIERRE_RELAY || viejos.iter().any(|w| w.strong_count() > 0) {
                                return true;
                            }
                            for id in rels { swarm.close_connection(id); }
                            false
                        });
                    }
                    Some(peer) = rx_fallo.recv() => {
                        // R1: no paso el desafio de membresia (o no lo pidio): se corta la conexion.
                        if estado_miembro(&membresia_tarea, &peer) != Some(true) {
                            if let Ok(mut g) = membresia_tarea.lock() { g.remove(&peer); }
                            let _ = swarm.disconnect_peer_id(peer);
                        }
                    }
                    orden = rx.recv() => match orden {
                        None => return,
                        Some(Orden::Escuchar(dir, resp)) => match swarm.listen_on(dir) {
                            Ok(id) => { escuchas.insert(id, resp); }
                            Err(e) => { let _ = resp.send(Err(e.to_string())); }
                        },
                        Some(Orden::Desconectar(peer)) => { let _ = swarm.disconnect_peer_id(peer); }
                        Some(Orden::Marcar(dir, rehacer, resp)) => {
                            if solo_relay && !dir.iter().any(|p| matches!(p, multiaddr::Protocol::P2pCircuit)) {
                                let _ = resp.send(Err(format!("--solo-relay: {dir} no es una direccion /p2p-circuit")));
                                continue;
                            }
                            // Con /p2p-circuit el primer salto es el relay: se marca al par final.
                            let opts = match dir.iter().last() {
                                Some(multiaddr::Protocol::P2p(p)) => {
                                    // T3.15: sin `Always`, la conexion vieja que libp2p aun no cerro (o un dial en
                                    // curso) rechaza el dial con `PeerCondition::Disconnected/NotDialing`.
                                    let o = DialOpts::peer_id(p).addresses(vec![dir]);
                                    if rehacer { o.condition(PeerCondition::Always).build() } else { o.build() }
                                }
                                _ => DialOpts::unknown_peer_id().address(dir).build(),
                            };
                            let id = opts.connection_id();
                            // T2.5b: si el par ya esta conectado (la conexion sigue sana) no se rehace.
                            if rehacer {
                                if let Some(p) = opts.get_peer_id() { let _ = swarm.disconnect_peer_id(p); }
                            } else if let Some(p) = opts.get_peer_id().filter(|p| swarm.is_connected(p)) {
                                let _ = resp.send(Ok(p));
                                continue;
                            }
                            match swarm.dial(opts) {
                                Ok(()) => { marcados.insert(id, resp); }
                                Err(e) => { let _ = resp.send(Err(e.to_string())); }
                            }
                        }
                    },
                    evento = swarm.select_next_some() => {
                    match &evento {
                        SwarmEvent::ConnectionEstablished { peer_id, connection_id, endpoint, .. } => {
                            let relayed = endpoint.is_relayed();
                            // R1: sin pnet = circuito por relay o marcado a una direccion de relay abierto.
                            if let Some(clave) = clave_miembro {
                                let sin_pnet = relayed || matches!(endpoint, ConnectedPoint::Dialer { address, .. }
                                    if es_abierta(address, &abiertos));
                                let ya = estado_miembro(&membresia_tarea, peer_id);
                                if exentos.contains(peer_id) || !sin_pnet {
                                    if let Ok(mut g) = membresia_tarea.lock() { g.insert(*peer_id, true); }
                                } else if ya.is_none() {
                                    if let Ok(mut g) = membresia_tarea.lock() { g.insert(*peer_id, false); }
                                    let (m, tx, mut ctl) = (membresia_tarea.clone(), tx_fallo.clone(), control_tarea.clone());
                                    let (otro, iniciador) = (*peer_id, endpoint.is_dialer());
                                    tokio::spawn(async move {
                                        if iniciador {
                                            let r = tokio::time::timeout(miembro::PLAZO, async {
                                                let mut s = ctl.open_stream(otro, PROTOCOLO_MIEMBRO).await
                                                    .map_err(|e| format!("el par no habla /dei/miembro/1 ({e})"))?;
                                                let r = miembro::desafiar(&mut s, &clave, &yo_id, &otro, true).await;
                                                let _ = s.close().await;
                                                r
                                            }).await;
                                            resolver_desafio(&m, &tx, otro, r.map_err(|_| "sin respuesta en 5 s".to_string()).and_then(|x| x));
                                        } else {
                                            // Responde la tarea que acepta `/dei/miembro/1` (y deja su propio log);
                                            // aca solo se vigila que el par llegue a iniciar el desafio.
                                            let r = tokio::time::timeout(miembro::PLAZO, async {
                                                while estado_miembro(&m, &otro) == Some(false) {
                                                    tokio::time::sleep(Duration::from_millis(20)).await;
                                                }
                                            }).await;
                                            if r.is_err() {
                                                resolver_desafio(&m, &tx, otro, Err("el par no inicio el desafio en 5 s".into()));
                                            }
                                        }
                                    });
                                }
                            }
                            let tenia_relay = conns.get(peer_id).is_some_and(|v| v.iter().any(|(_, r)| *r));
                            conns.entry(*peer_id).or_default().push((*connection_id, relayed));
                            if !relayed {
                                if let Ok(mut v) = vias_tarea.lock() { v.insert(*peer_id); }
                                if let Ok(mut m) = directos_tarea.lock() { m.insert(*peer_id, true); }
                                // La que marcamos nosotros o la entrante de una IP privada (el par nos marco por LAN).
                                let remota = endpoint.get_remote_address();
                                let por_lan = lan_en_curso.remove(connection_id).map(|(_, d)| d)
                                    .or_else(|| (tenia_relay && ip4_lan(remota).is_some()).then(|| remota.clone()));
                                if let Some(d) = por_lan {
                                    eprintln!("red: conexion directa por LAN con {peer_id} ({d})");
                                }
                                // T3.21: los streams nuevos ya prefieren la directa (vendor/libp2p-stream); la de
                                // relay se cierra cuando terminan los que tenia abiertos, no antes.
                                if conns.get(peer_id).is_some_and(|v| v.iter().any(|(_, r)| *r)) {
                                    let viejos = vivos_tarea.lock().ok()
                                        .and_then(|m| m.get(peer_id).cloned()).unwrap_or_default();
                                    cierre_relay.entry(*peer_id).or_insert_with(|| (Instant::now(), viejos));
                                }
                            }
                        }
                        SwarmEvent::ConnectionClosed { peer_id, connection_id, .. } => {
                            let resto = conns.entry(*peer_id).or_default();
                            resto.retain(|(id, _)| id != connection_id);
                            if resto.is_empty() && let Ok(mut g) = membresia_tarea.lock() { g.remove(peer_id); }
                            if !resto.iter().any(|(_, rel)| !rel)
                                && let Ok(mut v) = vias_tarea.lock()
                            {
                                v.remove(peer_id);
                            }
                        }
                        SwarmEvent::OutgoingConnectionError { connection_id, error, .. } => {
                            if let Some((p, d)) = lan_en_curso.remove(connection_id)
                                && !vias_tarea.lock().is_ok_and(|v| v.contains(&p))
                            {
                                eprintln!("red: sin conexion directa por LAN con {p} ({d}): {error}; sigue por relay");
                            }
                        }
                        _ => {}
                    }
                    match evento {
                        // K3b: una direccion local que se va (cambio de cable a Wi-Fi) invalida la reserva en el relay.
                        SwarmEvent::ExpiredListenAddr { address, .. } => {
                            if !address.iter().any(|p| matches!(p, multiaddr::Protocol::P2pCircuit)) {
                                eprintln!("red: direccion local {address} desaparecio (cambio de interfaz)");
                                cambios_tarea.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        SwarmEvent::NewListenAddr { listener_id, address } => {
                            if ip4_lan(&address).is_some() { propias.push(address.clone()); }
                            // Un relay v2 solo anuncia HOP con una direccion externa confirmada; sin esto
                            // rechaza las reservas que llegan antes de que identify le avise la suya.
                            if es_relay {
                                swarm.add_external_address(address.clone());
                            }
                            if let Some(r) = escuchas.remove(&listener_id) {
                                let _ = r.send(Ok(address));
                            }
                        }
                        SwarmEvent::ListenerError { listener_id, error } => {
                            if let Some(r) = escuchas.remove(&listener_id) {
                                let _ = r.send(Err(error.to_string()));
                            }
                        }
                        SwarmEvent::ListenerClosed { listener_id, reason, .. } => {
                            // Una reserva en el relay que se rechaza cierra el listener sin NewListenAddr.
                            if let Some(r) = escuchas.remove(&listener_id) {
                                let _ = r.send(Err(match reason {
                                    Err(e) => e.to_string(),
                                    Ok(()) => "el listener se cerro".into(),
                                }));
                            }
                        }
                        SwarmEvent::ConnectionEstablished { peer_id, connection_id, endpoint, .. } => {
                            eprintln!(
                                "red: conexion {} con {peer_id}",
                                if endpoint.is_relayed() { "por relay" } else { "directa" }
                            );
                            salud_tarea.conectado(peer_id);
                            if let Ok(mut c) = cortados_tarea.lock() { c.remove(&peer_id); }
                            if let Some(r) = marcados.remove(&connection_id) {
                                let _ = r.send(Ok(peer_id));
                            }
                        }
                        SwarmEvent::ConnectionClosed { peer_id, endpoint, cause, num_established, .. } if endpoint.is_relayed() => {
                            if num_established == 0 { salud_tarea.cerrada(peer_id); }
                            // Desde aca no se distingue limite de bytes de limite de tiempo: el relay solo corta el circuito.
                            let causa = cause.map_or_else(|| "sin error".into(), |e| e.to_string());
                            eprintln!("red: {} (par {peer_id})", describir_cierre(&causa));
                            // T3.15: el cierre de una conexion vieja con otra ya abierta no es un corte.
                            if num_established == 0
                                && let Ok(mut c) = cortados_tarea.lock()
                            {
                                c.insert(peer_id, causa);
                            }
                        }
                        // T1.37 (A9): deja en el log por que se cae una conexion directa antes del primer stream.
                        SwarmEvent::ConnectionClosed { peer_id, cause, num_established, .. } => {
                            if num_established == 0 { salud_tarea.cerrada(peer_id); }
                            eprintln!("red: conexion directa con {peer_id} cerrada ({})",
                                cause.map_or_else(|| "sin error".into(), |e| e.to_string()));
                        }
                        SwarmEvent::OutgoingConnectionError { connection_id, error, .. } => {
                            if let Some(r) = marcados.remove(&connection_id) {
                                let mut msg = error.to_string();
                                // Con el resolvedor DNS el io::Error pierde su `kind`: tambien se mira el texto
                                // (codigo del SO: 10061 en Windows, 111 en Linux).
                                let rechazada = msg.contains("os error 10061") || msg.contains("os error 111");
                                if !rechazada && matches!(&error, DialError::Transport(v) if v.iter().any(|(_, e)| !matches!(e, libp2p::TransportError::Other(o) if o.kind() == std::io::ErrorKind::ConnectionRefused))) {
                                    msg = format!("{msg} ({MSG_CLAVE_RED}, o el nodo no responde)");
                                }
                                let _ = r.send(Err(msg));
                            }
                        }
                        SwarmEvent::Behaviour(ComportamientoEvent::Dcutr(e)) => {
                            let ok = e.result.is_ok();
                            match &e.result {
                                Ok(_) => eprintln!("dcutr: conexion directa con {}", e.remote_peer_id),
                                Err(err) => eprintln!("dcutr: sin conexion directa con {} ({err}); sigue por relay", e.remote_peer_id),
                            }
                            if let Ok(mut m) = directos_tarea.lock() { m.insert(e.remote_peer_id, ok); }
                        }
                        SwarmEvent::Behaviour(ComportamientoEvent::Ping(e)) => {
                            if e.result.is_ok() { salud_tarea.latido(e.peer); }
                        }
                        // T2.14: el relay deja en el log por que corto un circuito (el error dice cual limite).
                        SwarmEvent::Behaviour(ComportamientoEvent::RelayServidor(relay::Event::CircuitClosed { src_peer_id, dst_peer_id, error })) => {
                            match error {
                                Some(e) => eprintln!("relay: {} entre {src_peer_id} y {dst_peer_id}", describir_cierre(&e.to_string())),
                                None => eprintln!("relay: circuito cerrado entre {src_peer_id} y {dst_peer_id}"),
                            }
                        }
                        // T2.17: sin esto, un rechazo del relay (limite de circuitos o de tasa) no deja rastro.
                        SwarmEvent::Behaviour(ComportamientoEvent::RelayServidor(relay::Event::CircuitReqDenied { src_peer_id, dst_peer_id, status })) => {
                            eprintln!("relay: circuito rechazado ({status:?}) entre {src_peer_id} y {dst_peer_id}");
                        }
                        SwarmEvent::Behaviour(ComportamientoEvent::RelayServidor(relay::Event::ReservationReqDenied { src_peer_id, status })) => {
                            eprintln!("relay: reserva rechazada ({status:?}) de {src_peer_id}");
                        }
                        SwarmEvent::Behaviour(ComportamientoEvent::AutonatCliente(e)) => {
                            eprintln!("autonat: {} {:?}", e.tested_addr, e.result);
                        }
                        // T3.18: la observed_addr la entrega identify a DCUtR como candidata por su cuenta
                        // (agregarla aca como externa la volvia direccion de circuito, no marcable).
                        // Si el par esta en nuestra LAN se le marca directo, en paralelo al relay.
                        SwarmEvent::Behaviour(ComportamientoEvent::Identify(identify::Event::Received { peer_id, info, .. })) => {
                            let directo = vias_tarea.lock().is_ok_and(|v| v.contains(&peer_id));
                            let en_curso = lan_en_curso.values().any(|(p, _)| *p == peer_id);
                            if lan_tarea.load(Ordering::Relaxed) && !directo && !en_curso {
                                let c = candidatas_lan(&propias, &info.listen_addrs);
                                if !c.is_empty() {
                                    let opts = DialOpts::peer_id(peer_id)
                                        .addresses(c.clone())
                                        .condition(PeerCondition::Always)
                                        .build();
                                    let id = opts.connection_id();
                                    match swarm.dial(opts) {
                                        Ok(()) => { lan_en_curso.insert(id, (peer_id, c[0].clone())); }
                                        Err(e) => eprintln!("red: no se pudo marcar por LAN a {peer_id}: {e}"),
                                    }
                                }
                            }
                        }
                        SwarmEvent::Behaviour(ComportamientoEvent::Mdns(mdns::Event::Discovered(l))) => {
                            for (peer, dir) in l {
                                let opts = DialOpts::peer_id(peer).addresses(vec![dir]).build();
                                let _ = swarm.dial(opts);
                            }
                        }
                        _ => {}
                    }
                    },
                }
            }
        });

        Ok(Self {
            peer_id,
            limite: LIMITE_POR_DEFECTO,
            solo_relay,
            control,
            ordenes,
            directos,
            cortados,
            salud,
            espera_caida_ms,
            vias,
            bytes: Arc::default(),
            vivos,
            lan,
            cambios_dir,
            clave_miembro,
            membresia,
        })
    }

    /// T3.18: prende o apaga el marcado directo por LAN (por defecto prendido salvo `solo_relay`).
    pub fn fijar_lan_directa(&self, activa: bool) {
        self.lan.store(activa, Ordering::Relaxed);
    }

    /// T3.18: escucha en `/ip4/0.0.0.0/tcp/<puerto>` (0 = el SO elige) para recibir conexiones directas.
    pub async fn escuchar_directo(&self, puerto: u16) -> Result<Multiaddr, ErrorRed> {
        self.escuchar(
            format!("/ip4/0.0.0.0/tcp/{puerto}")
                .parse()
                .map_err(|e| ErrorRed::Transporte(format!("multiaddr: {e}")))?,
        )
        .await
    }

    /// T3.18: bytes de datos movidos hasta ahora `(directa, relay)`.
    pub fn bytes_por_via(&self) -> (u64, u64) {
        (
            self.bytes.directa.load(Ordering::Relaxed),
            self.bytes.relay.load(Ordering::Relaxed),
        )
    }

    /// R1: `peer` es miembro (paso pnet o el desafio `/dei/miembro/1`, o es un relay abierto).
    /// Sin clave de red no hay membresia y vale todo par.
    pub fn es_miembro(&self, peer: PeerId) -> bool {
        self.clave_miembro.is_none() || estado_miembro(&self.membresia, &peer) == Some(true)
    }

    /// T3.18: hay una conexion que no es de relay con `peer`.
    pub fn hay_directa(&self, peer: PeerId) -> bool {
        self.vias.lock().is_ok_and(|v| v.contains(&peer))
    }

    /// Si `peer` esta declarado caido (T2.3): causa y ms desde su ultimo latido.
    pub fn caida(&self, peer: PeerId) -> Option<(crate::latido::CausaCaida, u64)> {
        self.salud.caida(peer)
    }

    /// Ultima actividad de `peer` (conexion nueva o latido exitoso), aunque este declarado caido (T2.7c).
    pub fn actividad(&self, peer: PeerId) -> Option<std::time::Instant> {
        self.salud.visto(peer)
    }

    /// K3b: cuantas veces desaparecio una direccion local de escucha (cambio de interfaz).
    pub fn cambios_de_direccion(&self) -> u64 {
        self.cambios_dir.load(Ordering::Relaxed)
    }

    /// Segundos sin latido tras los que un nodo mudo se declara caido (defecto 10 s).
    pub fn fijar_espera_caida(&self, espera: Duration) {
        let ms = u64::try_from(espera.as_millis()).unwrap_or(u64::MAX);
        self.espera_caida_ms.store(ms, Ordering::Relaxed);
    }

    /// Escucha en `dir` y devuelve la direccion real (util con puerto 0).
    pub async fn escuchar(&self, dir: Multiaddr) -> Result<Multiaddr, ErrorRed> {
        let (tx, rx) = oneshot::channel();
        self.mandar(Orden::Escuchar(dir, tx)).await?;
        rx.await
            .map_err(|_| ErrorRed::Transporte("el swarm termino".into()))?
            .map_err(ErrorRed::Transporte)
    }

    /// Reserva un lugar en el relay `relay` (multiaddr con `/p2p/<PeerId>`) y devuelve la direccion
    /// `.../p2p-circuit` por la que otros pueden marcar a este nodo.
    pub async fn reservar(&self, relay: Multiaddr) -> Result<Multiaddr, ErrorRed> {
        self.escuchar(relay.with(multiaddr::Protocol::P2pCircuit))
            .await
    }

    /// Espera hasta `max` a que haya conexion directa con `peer` (DCUtR o LAN, T3.18). `Some(true)` =
    /// directo, `Some(false)` = DCUtR fallo (queda el relay), `None` = no hubo resultado a tiempo.
    pub async fn esperar_directo(&self, peer: PeerId, max: Duration) -> Option<bool> {
        let fin = tokio::time::Instant::now() + max;
        loop {
            let r = self
                .directos
                .lock()
                .ok()
                .and_then(|m| m.get(&peer).copied());
            if r.is_some() || tokio::time::Instant::now() >= fin {
                return r;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Cierra las conexiones con `peer` (no falla si no hay ninguna).
    pub async fn desconectar(&self, peer: PeerId) -> Result<(), ErrorRed> {
        self.mandar(Orden::Desconectar(peer)).await
    }

    /// Se conecta a `dir` y devuelve el PeerId del otro nodo.
    pub async fn conectar(&self, dir: Multiaddr) -> Result<PeerId, ErrorRed> {
        self.marcar(dir, false).await
    }

    /// T3.15: como `conectar`, pero cierra la conexion vieja con el par y marca con `PeerCondition::Always`
    /// (para reintentar cuando libp2p todavia no dio por cerrada la conexion del nodo que murio).
    pub async fn reconectar(&self, dir: Multiaddr) -> Result<PeerId, ErrorRed> {
        self.marcar(dir, true).await
    }

    async fn marcar(&self, dir: Multiaddr, rehacer: bool) -> Result<PeerId, ErrorRed> {
        let (tx, rx) = oneshot::channel();
        self.mandar(Orden::Marcar(dir, rehacer, tx)).await?;
        rx.await
            .map_err(|_| ErrorRed::Transporte("el swarm termino".into()))?
            .map_err(ErrorRed::Transporte)
    }

    fn contado(&self, s: Stream, peer: PeerId) -> Contado {
        Contado {
            s,
            peer,
            vias: self.vias.clone(),
            bytes: self.bytes.clone(),
            _vivo: anotar_vivo(&self.vivos, peer),
        }
    }

    async fn mandar(&self, orden: Orden) -> Result<(), ErrorRed> {
        self.ordenes
            .send(orden)
            .await
            .map_err(|_| ErrorRed::Transporte("el swarm termino".into()))
    }

    /// Abre un stream `/dei/pipeline/0` hacia un par ya conectado.
    pub async fn abrir(&self, peer: PeerId) -> Result<Conexion, ErrorRed> {
        self.abrir_con(peer, PROTOCOLO).await
    }

    /// Abre un stream `/dei/pedido-usuario/1` (T3.17).
    pub async fn abrir_usuario(&self, peer: PeerId) -> Result<Conexion, ErrorRed> {
        self.abrir_con(peer, PROTOCOLO_USUARIO).await
    }

    async fn abrir_con(
        &self,
        peer: PeerId,
        protocolo: StreamProtocol,
    ) -> Result<Conexion, ErrorRed> {
        // R1: antes de cualquier protocolo de DEI el par tiene que ser miembro.
        if self.clave_miembro.is_some()
            && esperar_miembro(&self.membresia, &peer).await == Some(false)
        {
            return Err(ErrorRed::Transporte(format!(
                "{peer} no completo el desafio de membresia: {MSG_CLAVE_RED}"
            )));
        }
        let s = self
            .control
            .clone()
            .open_stream(peer, protocolo)
            .await
            .map_err(|e| ErrorRed::Transporte(e.to_string()))?;
        Ok(Conexion::nueva(
            self.contado(s, peer),
            self.limite,
            peer,
            self.cortados.clone(),
            self.salud.clone(),
        ))
    }

    /// Streams entrantes de `/dei/pipeline/0`. Solo se puede pedir una vez por nodo.
    pub fn aceptar(&self) -> Result<mpsc::Receiver<(PeerId, Conexion)>, ErrorRed> {
        self.aceptar_con(PROTOCOLO)
    }

    /// Streams entrantes de `/dei/pedido-usuario/1` (T3.17). Solo se puede pedir una vez.
    pub fn aceptar_usuario(&self) -> Result<mpsc::Receiver<(PeerId, Conexion)>, ErrorRed> {
        self.aceptar_con(PROTOCOLO_USUARIO)
    }

    fn aceptar_con(
        &self,
        protocolo: StreamProtocol,
    ) -> Result<mpsc::Receiver<(PeerId, Conexion)>, ErrorRed> {
        let mut entrantes = self
            .control
            .clone()
            .accept(protocolo)
            .map_err(|e| ErrorRed::Transporte(e.to_string()))?;
        let (tx, rx) = mpsc::channel(16);
        let limite = self.limite;
        let cortados = self.cortados.clone();
        let salud = self.salud.clone();
        let (vias, bytes, vivos) = (self.vias.clone(), self.bytes.clone(), self.vivos.clone());
        let (con_clave, membresia) = (self.clave_miembro.is_some(), self.membresia.clone());
        tokio::spawn(async move {
            while let Some((peer, s)) = entrantes.next().await {
                // R1: un par que no es miembro no puede pedir nada: el stream se descarta.
                if con_clave && esperar_miembro(&membresia, &peer).await != Some(true) {
                    eprintln!(
                        "red: stream de {peer} descartado: no es miembro de la red ({MSG_CLAVE_RED})"
                    );
                    continue;
                }
                let s = Contado {
                    s,
                    peer,
                    vias: vias.clone(),
                    bytes: bytes.clone(),
                    _vivo: anotar_vivo(&vivos, peer),
                };
                if tx
                    .send((
                        peer,
                        Conexion::nueva(s, limite, peer, cortados.clone(), salud.clone()),
                    ))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        });
        Ok(rx)
    }
}

/// Tras una falla de transporte: espera un momento al evento del swarm y dice si el circuito
/// por relay de `peer` se cerro (el evento puede llegar un poco despues del error del stream).
async fn circuito_cortado(peer: PeerId, cortados: Cortados) -> Option<String> {
    for _ in 0..10 {
        if let Some(causa) = cortados.lock().ok().and_then(|c| c.get(&peer).cloned()) {
            return Some(causa);
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    None
}

fn nodo_caido(peer: PeerId, (causa, ms): (crate::latido::CausaCaida, u64)) -> ErrorRed {
    ErrorRed::NodoCaido {
        peer,
        causa,
        ms_desde_ultimo_latido: ms,
    }
}

/// Tras una falla de E/S: el evento de cierre del swarm puede llegar un poco despues.
async fn caida_tras_falla(salud: Salud, peer: PeerId) -> Option<ErrorRed> {
    for _ in 0..10 {
        if let Some(c) = salud.caida(peer) {
            return Some(nodo_caido(peer, c));
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    None
}

/// Un stream con cuadros: los mensajes llegan en el orden en que se mandaron.
pub struct Conexion {
    stream: Contado,
    limite: usize,
    peer: PeerId,
    cortados: Cortados,
    pub(crate) salud: Salud,
}

impl Conexion {
    fn nueva(
        stream: Contado,
        limite: usize,
        peer: PeerId,
        cortados: Cortados,
        salud: Salud,
    ) -> Self {
        Self {
            stream,
            limite,
            peer,
            cortados,
            salud,
        }
    }

    pub async fn enviar(&mut self, m: Mensaje) -> Result<(), ErrorRed> {
        self.enviar_sobre(&Sobre::nuevo(m)).await
    }

    /// Para mandar un sobre con `v` arbitraria (pruebas de version).
    pub async fn enviar_sobre(&mut self, s: &Sobre) -> Result<(), ErrorRed> {
        let salud = self.salud.clone();
        let peer = self.peer;
        let r = tokio::select! {
            r = self.enviar_interno(s) => r,
            c = salud.vigilar(peer) => Err(nodo_caido(peer, c)),
        };
        match r {
            Err(ErrorRed::Io(_) | ErrorRed::Cerrada) => {
                match caida_tras_falla(salud.clone(), peer).await {
                    Some(e) => Err(e),
                    None => r,
                }
            }
            r => r,
        }
    }

    async fn enviar_interno(&mut self, s: &Sobre) -> Result<(), ErrorRed> {
        let r = escribir_cuadro(&mut self.stream, s, self.limite).await;
        if let Err(ErrorRed::Io(_) | ErrorRed::Cerrada) = r
            && let Some(c) = circuito_cortado(self.peer, self.cortados.clone()).await
        {
            return Err(ErrorRed::Transporte(mensaje_corte(&c)));
        }
        r
    }

    /// `Ok(None)` si el otro lado cerro. Un `error` remoto llega como `Mensaje::Error`.
    /// Version mayor distinta: `ErrorRed::Version`. Si el relay cortó el circuito: `Transporte`
    /// con `MSG_CIRCUITO_CORTADO`.
    pub async fn recibir(&mut self) -> Result<Option<Mensaje>, ErrorRed> {
        let salud = self.salud.clone();
        let peer = self.peer;
        let r = tokio::select! {
            r = self.recibir_interno() => r,
            c = salud.vigilar(peer) => Err(nodo_caido(peer, c)),
        };
        match r {
            Err(ErrorRed::Io(_) | ErrorRed::Cerrada) => {
                match caida_tras_falla(salud.clone(), peer).await {
                    Some(e) => Err(e),
                    None => r,
                }
            }
            r => r,
        }
    }

    async fn recibir_interno(&mut self) -> Result<Option<Mensaje>, ErrorRed> {
        let r = leer_cuadro(&mut self.stream, self.limite, VERSION_MAYOR).await;
        match r {
            Ok(Some(s)) => Ok(Some(s.mensaje)),
            Ok(None) | Err(ErrorRed::Io(_) | ErrorRed::Cerrada) => {
                match circuito_cortado(self.peer, self.cortados.clone()).await {
                    Some(c) => Err(ErrorRed::Transporte(mensaje_corte(&c))),
                    None => r.map(|_| None),
                }
            }
            Err(e) => Err(e),
        }
    }

    /// Cierra el lado de escritura.
    pub async fn cerrar(&mut self) -> Result<(), ErrorRed> {
        self.stream.close().await?;
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn causa_de_cierre_distingue_limite_de_corte() {
        assert!(causa_es_limite("Max circuit bytes reached."));
        assert!(causa_es_limite("timed out"));
        assert!(causa_es_limite("Resource limit exceeded"));
        assert!(!causa_es_limite("connection aborted"));
        assert!(!causa_es_limite("connection is closed"));
        assert_eq!(
            describir_cierre("connection aborted"),
            "circuito cerrado: connection aborted"
        );
        assert!(describir_cierre("timed out").starts_with("circuito cerrado por limite"));
    }

    #[test]
    fn la_config_de_libp2p_toma_los_valores_fijados() {
        let c = ConfigRelay {
            max_circuito_bytes: 100_000,
            max_circuito_seg: 7,
            max_reservas: 3,
            max_reservas_por_par: 2,
            max_circuitos: 5,
            max_circuitos_por_par: 2,
        };
        let l = c.a_libp2p();
        assert_eq!(l.max_circuit_bytes, 100_000);
        assert_eq!(l.max_circuit_duration, Duration::from_secs(7));
        assert_eq!(l.max_reservations, 3);
        assert_eq!(l.max_reservations_per_peer, 2);
        assert_eq!(l.max_circuits, 5);
        assert_eq!(l.max_circuits_per_peer, 2);
        let d = ConfigRelay::default().a_libp2p();
        assert_eq!((d.max_circuits, d.max_circuits_per_peer), (64, 8));
        assert_eq!(d.max_reservations_per_peer, 4);
        assert_eq!(d.max_circuit_bytes, 32 << 30);
        assert_eq!(d.max_circuit_duration, Duration::from_secs(86_400));
        assert_eq!(d.max_reservations, 128);
        assert!(d.circuit_src_rate_limiters.is_empty() && d.reservation_rate_limiters.is_empty());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// T1.37 (A9): el flujo real del coordinador: se marca la direccion con `/p2p/<id>` y despues
    /// de una espera se abre el stream. Tiene que abrir al primer intento.
    #[tokio::test]
    async fn abrir_funciona_tras_marcar_con_p2p_y_esperar() {
        let dir = tempfile::tempdir().unwrap();
        let a = Red::iniciar(cargar_o_crear_clave(&dir.path().join("a")).unwrap(), false).unwrap();
        let b = Red::iniciar(cargar_o_crear_clave(&dir.path().join("b")).unwrap(), false).unwrap();
        let dir_a = a
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap()
            .with(multiaddr::Protocol::P2p(a.peer_id));
        let _entrantes = a.aceptar().unwrap();
        let peer = b.conectar(dir_a).await.unwrap();
        assert_eq!(peer, a.peer_id);
        tokio::time::sleep(Duration::from_secs(3)).await;
        b.abrir(peer).await.unwrap();
    }

    /// T3.15: con la conexion vieja todavia abierta, `reconectar` la cierra y marca de nuevo con `Always`
    /// (sin esto libp2p rechaza el dial por `PeerCondition`); el stream abre sobre la conexion nueva.
    #[tokio::test]
    async fn reconectar_con_la_conexion_vieja_abierta_no_lo_rechaza_la_condicion() {
        let dir = tempfile::tempdir().unwrap();
        let a = Red::iniciar(cargar_o_crear_clave(&dir.path().join("a")).unwrap(), false).unwrap();
        let b = Red::iniciar(cargar_o_crear_clave(&dir.path().join("b")).unwrap(), false).unwrap();
        let dir_a = a
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap()
            .with(multiaddr::Protocol::P2p(a.peer_id));
        let _entrantes = a.aceptar().unwrap();
        b.conectar(dir_a.clone()).await.unwrap();
        for _ in 0..3 {
            let peer = tokio::time::timeout(Duration::from_secs(5), b.reconectar(dir_a.clone()))
                .await
                .expect("reconectar colgada")
                .unwrap();
            assert_eq!(peer, a.peer_id);
            tokio::time::timeout(Duration::from_secs(5), b.abrir(peer))
                .await
                .expect("abrir colgada")
                .unwrap();
        }
    }

    fn red_con(dir: &Path, nombre: &str, psk: Option<[u8; 32]>, relay: bool) -> Red {
        let k = cargar_o_crear_clave(&dir.join(nombre)).unwrap();
        let cfg = relay.then(ConfigRelay::default);
        Red::iniciar_con(k, false, cfg, relay, psk.map(PreSharedKey::new)).unwrap()
    }

    async fn escucha(r: &Red) -> Multiaddr {
        r.escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap()
            .with(multiaddr::Protocol::P2p(r.peer_id))
    }

    /// T3.1: misma clave conecta; clave distinta o un lado sin clave falla rapido con el mensaje claro.
    #[tokio::test]
    async fn clave_de_red_misma_conecta_y_distinta_o_ausente_falla_rapido() {
        let d = tempfile::tempdir().unwrap();
        let (k1, k2) = (Some([1u8; 32]), Some([2u8; 32]));
        let a = red_con(d.path(), "a", k1, false);
        let dir_a = escucha(&a).await;
        let _e = a.aceptar().unwrap();
        let ok = red_con(d.path(), "ok", k1, false);
        assert_eq!(ok.conectar(dir_a.clone()).await.unwrap(), a.peer_id);
        for (n, psk) in [("otra", k2), ("sin", None)] {
            let r = red_con(d.path(), n, psk, false);
            let t = std::time::Instant::now();
            let e = tokio::time::timeout(Duration::from_secs(5), r.conectar(dir_a.clone()))
                .await
                .unwrap_or_else(|_| panic!("{n}: colgada mas de 5 s"))
                .unwrap_err()
                .to_string();
            assert!(e.contains(MSG_CLAVE_RED), "{n}: {e}");
            eprintln!("{n}: fallo en {:?}", t.elapsed());
        }
        // El lado sin clave tambien rechaza a uno con clave.
        let libre = red_con(d.path(), "libre", None, false);
        let dir_l = escucha(&libre).await;
        let _e2 = libre.aceptar().unwrap();
        let con = red_con(d.path(), "con", k1, false);
        let e = tokio::time::timeout(Duration::from_secs(5), con.conectar(dir_l))
            .await
            .expect("con clave hacia sin clave: colgada")
            .unwrap_err()
            .to_string();
        assert!(e.contains(MSG_CLAVE_RED), "{e}");
    }

    /// T3.1: por relay con clave de punta a punta (relay, nodo detras y cliente comparten la clave).
    #[tokio::test]
    async fn clave_de_red_cubre_el_circuito_por_relay() {
        let d = tempfile::tempdir().unwrap();
        let k = Some([7u8; 32]);
        let relay = red_con(d.path(), "relay", k, true);
        let dir_r = escucha(&relay).await;
        let nodo = red_con(d.path(), "nodo", k, false);
        let circuito = nodo.reservar(dir_r.clone()).await.unwrap();
        let _e = nodo.aceptar().unwrap();
        let cli = red_con(d.path(), "cli", k, false);
        assert_eq!(cli.conectar(circuito).await.unwrap(), nodo.peer_id);
        // Sin la clave no se llega ni al relay.
        let intruso = red_con(d.path(), "intruso", None, false);
        assert!(intruso.reservar(dir_r).await.is_err());
    }

    /// R1: red con `psk` que conoce `abiertos` como relays sin clave.
    fn red_abierta(dir: &Path, nombre: &str, psk: Option<[u8; 32]>, abiertos: &[Multiaddr]) -> Red {
        let k = cargar_o_crear_clave(&dir.join(nombre)).unwrap();
        Red::iniciar_con_abiertos(
            k,
            false,
            None,
            true,
            psk.map(PreSharedKey::new),
            abiertos.to_vec(),
        )
        .unwrap()
    }

    /// R1: relay abierto (sin clave) + anfitrion y miembro con clave: el pedido completo pasa por el
    /// relay. Un tercero con clave distinta llega por el mismo relay, no pasa el desafio, queda
    /// afuera y no puede pedir nada; uno sin clave tambien.
    #[tokio::test]
    async fn relay_abierto_con_membresia_deja_pasar_al_miembro_y_corta_al_intruso() {
        let d = tempfile::tempdir().unwrap();
        let relay = red_con(d.path(), "relay", None, true);
        let dir_r = escucha(&relay).await;
        let abiertos = [dir_r.clone()];
        let k = Some([7u8; 32]);
        let host = red_abierta(d.path(), "host", k, &abiertos);
        let circuito = host.reservar(dir_r.clone()).await.unwrap();
        let mut pedidos = host.aceptar_usuario().unwrap();
        tokio::spawn(eco::servir(host.aceptar().unwrap()));

        // Miembro: conecta por el relay y el eco completo anda.
        let miembro = red_abierta(d.path(), "miembro", k, &abiertos);
        assert_eq!(
            miembro.conectar(circuito.clone()).await.unwrap(),
            host.peer_id
        );
        assert!(
            host.es_miembro(miembro.peer_id) || {
                tokio::time::sleep(Duration::from_millis(300)).await;
                host.es_miembro(miembro.peer_id)
            }
        );
        let informe = eco::cliente(&miembro, host.peer_id, 20, 1024, 1)
            .await
            .unwrap();
        assert!(informe.pasos > 0 && informe.errores == 0);
        assert!(miembro.es_miembro(host.peer_id));

        // Intrusos: clave distinta y sin clave.
        for (n, psk) in [("mala", Some([8u8; 32])), ("sin", None)] {
            let intruso = red_abierta(d.path(), n, psk, &abiertos);
            // Llega al host por el circuito (el relay no tiene como saberlo)...
            intruso.conectar(circuito.clone()).await.unwrap();
            // ... pero no puede pedir nada: ni pedido de usuario ni bloques.
            let e =
                tokio::time::timeout(Duration::from_secs(8), intruso.abrir_usuario(host.peer_id))
                    .await;
            if let Ok(Ok(mut c)) = e {
                // `sin clave` no espera el desafio: el stream abre pero el host lo descarta.
                let _ = c.enviar(eco::hola(&["terminal"])).await;
                let r = tokio::time::timeout(Duration::from_secs(2), c.recibir()).await;
                assert!(
                    !matches!(r, Ok(Ok(Some(_)))),
                    "{n}: el host contesto a un intruso"
                );
            }
            assert!(!host.es_miembro(intruso.peer_id), "{n}: quedo como miembro");
            assert!(
                tokio::time::timeout(Duration::from_millis(300), pedidos.recv())
                    .await
                    .is_err(),
                "{n}: llego un pedido de un intruso"
            );
        }
        // El miembro sigue andando despues de los cortes.
        let informe = eco::cliente(&miembro, host.peer_id, 5, 1024, 2)
            .await
            .unwrap();
        assert!(informe.errores == 0);
    }

    /// T3.4: una direccion `/dns4/localhost/...` se resuelve y conecta (con y sin clave de red).
    #[tokio::test]
    async fn dns4_localhost_se_resuelve() {
        let d = tempfile::tempdir().unwrap();
        for psk in [None, Some([5u8; 32])] {
            let a = red_con(d.path(), &format!("a{}", psk.is_some()), psk, false);
            let real = escucha(&a).await;
            let _e = a.aceptar().unwrap();
            let puerto = real.iter().find_map(|p| match p {
                multiaddr::Protocol::Tcp(p) => Some(p),
                _ => None,
            });
            let dns: Multiaddr =
                format!("/dns4/localhost/tcp/{}/p2p/{}", puerto.unwrap(), a.peer_id)
                    .parse()
                    .unwrap();
            let b = red_con(d.path(), &format!("b{}", psk.is_some()), psk, false);
            assert_eq!(b.conectar(dns).await.unwrap(), a.peer_id);
        }
    }

    use crate::eco;

    fn m(t: &str) -> Multiaddr {
        t.parse().unwrap()
    }

    /// T3.18: deteccion de "misma subred privada" (/24) entre las direcciones propias y las del par.
    #[test]
    fn candidatas_lan_misma_subred() {
        let propias = [
            m("/ip4/192.168.1.10/tcp/4176"),
            m("/ip4/127.0.0.1/tcp/4176"),
        ];
        let ajenas = [
            m("/ip4/192.168.1.166/tcp/5000"), // misma subred: si
            m("/ip4/192.168.2.20/tcp/5000"),  // otra subred: no
            m("/ip4/10.0.0.5/tcp/5000"),      // privada pero otra subred: no
            m("/ip4/127.0.0.1/tcp/5000"),     // loopback: no
            m("/ip4/8.8.8.8/tcp/5000"),       // publica: no
            m("/ip6/fe80::1/tcp/5000"),       // IPv6: no
            m("/ip4/192.168.1.50/udp/5000"),  // no es TCP: no
            m(
                "/ip4/192.168.1.9/tcp/4001/p2p/12D3KooWDpJ7As7BWAwRMfu1VU2WqNsDcsDQb2SB1U4LAeXSUFHs/p2p-circuit",
            ), // circuito: no
        ];
        assert_eq!(
            candidatas_lan(&propias, &ajenas),
            vec![m("/ip4/192.168.1.166/tcp/5000")]
        );
        // 10.x con 10.x en la misma /24.
        let c = candidatas_lan(&[m("/ip4/10.1.2.3/tcp/1")], &[m("/ip4/10.1.2.200/tcp/9")]);
        assert_eq!(c.len(), 1);
        // 172.16/12 es privada; 172.32.x no.
        assert_eq!(
            candidatas_lan(&[m("/ip4/172.20.0.1/tcp/1")], &[m("/ip4/172.20.0.9/tcp/2")]).len(),
            1
        );
        assert!(
            candidatas_lan(&[m("/ip4/172.32.0.1/tcp/1")], &[m("/ip4/172.32.0.9/tcp/2")]).is_empty()
        );
        // Sin direcciones propias privadas no hay candidatas.
        assert!(candidatas_lan(&[m("/ip4/127.0.0.1/tcp/1")], &ajenas).is_empty());
    }

    /// IP privada de la interfaz de salida de esta maquina, si la hay.
    fn ip_privada_local() -> Option<Ipv4Addr> {
        let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.0.2.1:9").ok()?;
        match s.local_addr().ok()?.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        }
    }

    /// T3.18 (a): relay + nodo + coordinador (tres `Red`); el nodo se anuncia por circuito pero
    /// tambien escucha en 0.0.0.0, y el coordinador termina con conexion directa por LAN: el eco va
    /// por ella (>90 % de los bytes) y la conexion por relay se cierra.
    #[tokio::test]
    async fn conexion_directa_por_lan_lleva_el_trafico() {
        let Some(ip) = ip_privada_local() else {
            eprintln!("sin IPv4 privada en esta maquina: la prueba de LAN directa no aplica");
            return;
        };
        let d = tempfile::tempdir().unwrap();
        let relay = red_con(d.path(), "relay", None, true);
        let dir_r = escucha(&relay).await;
        let nodo = red_con(d.path(), "nodo", None, false);
        nodo.escuchar_directo(0).await.unwrap();
        let circuito = nodo.reservar(dir_r).await.unwrap();
        tokio::spawn(eco::servir(nodo.aceptar().unwrap()));
        let coord = red_con(d.path(), "coord", None, false);
        coord.escuchar_directo(0).await.unwrap();
        assert_eq!(coord.conectar(circuito).await.unwrap(), nodo.peer_id);
        let r = coord
            .esperar_directo(nodo.peer_id, Duration::from_secs(10))
            .await;
        assert_eq!(r, Some(true), "sin conexion directa (ip local {ip})");
        // Da tiempo a que se cierre la conexion por relay antes de abrir el stream.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(coord.hay_directa(nodo.peer_id));
        let informe = eco::cliente(&coord, nodo.peer_id, 50, 4096, 1)
            .await
            .unwrap();
        assert!(informe.pasos > 0);
        let (dir_b, rel_b) = coord.bytes_por_via();
        eprintln!("bytes directa={dir_b} relay={rel_b}");
        assert!(dir_b > 0 && dir_b as f64 > 0.9 * (dir_b + rel_b) as f64);
    }

    /// T3.21 (A): un stream largo abierto por relay sobrevive a que aparezca la conexion directa
    /// (DCUtR, con la LAN apagada) y el pedido siguiente va por la directa.
    #[tokio::test]
    async fn stream_largo_por_relay_sobrevive_a_la_directa() {
        let d = tempfile::tempdir().unwrap();
        let relay = red_con(d.path(), "relay", None, true);
        let dir_r = escucha(&relay).await;
        let nodo = red_con(d.path(), "nodo", None, false);
        nodo.fijar_lan_directa(false);
        nodo.escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap();
        let circuito = nodo.reservar(dir_r).await.unwrap();
        tokio::spawn(eco::servir(nodo.aceptar().unwrap()));
        let coord = red_con(d.path(), "coord", None, false);
        coord.fijar_lan_directa(false);
        coord
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap();
        assert_eq!(coord.conectar(circuito).await.unwrap(), nodo.peer_id);
        let mut c = coord.abrir(nodo.peer_id).await.unwrap();
        let inicio = std::time::Instant::now();
        let mut desde_directa = None;
        loop {
            c.enviar(eco::hola(&["terminal"])).await.unwrap();
            let r = c.recibir().await;
            assert!(
                matches!(r, Ok(Some(Mensaje::Hola(_)))),
                "el stream largo murio (directa={}): {r:?}",
                desde_directa.is_some()
            );
            if desde_directa.is_none() && coord.hay_directa(nodo.peer_id) {
                desde_directa = Some(std::time::Instant::now());
            }
            if desde_directa.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
                break;
            }
            assert!(
                inicio.elapsed() < Duration::from_secs(20),
                "no aparecio la conexion directa"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        c.cerrar().await.unwrap();
        drop(c);
        // La conexion de relay se cierra sola cuando queda sin streams.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let (d0, r0) = coord.bytes_por_via();
        let informe = eco::cliente(&coord, nodo.peer_id, 50, 4096, 1)
            .await
            .unwrap();
        assert!(informe.pasos > 0 && informe.errores == 0);
        let (d1, r1) = coord.bytes_por_via();
        eprintln!("pedido siguiente: directa={} relay={}", d1 - d0, r1 - r0);
        assert!(
            d1 > d0 && r1 == r0,
            "el pedido siguiente no fue 100 % directo"
        );
    }

    #[test]
    fn archivo_de_clave_de_red_va_y_vuelve_y_no_se_pisa() {
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("red.psk");
        let c = guardar_clave_red(&ruta, [9u8; 32]).unwrap();
        let texto = std::fs::read_to_string(&ruta).unwrap();
        assert!(
            texto.starts_with(
                "/key/swarm/psk/1.0.0/
/base16/
"
            ),
            "{texto}"
        );
        assert_eq!(cargar_clave_red(&ruta).unwrap().to_string(), c.to_string());
        assert!(guardar_clave_red(&ruta, [1u8; 32]).is_err());
        std::fs::write(&ruta, "basura").unwrap();
        assert!(cargar_clave_red(&ruta).is_err());
    }
}
