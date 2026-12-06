// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// El derive de NetworkBehaviour genera codigo con un warning propio (unreachable_code).
#![allow(unreachable_code)]

//! Transporte: TCP + Noise + Yamux, protocolo `/dei/pipeline/0` sobre streams de libp2p.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use libp2p::core::transport::Transport;
use libp2p::core::upgrade::Version;
use libp2p::dns;
use libp2p::futures::future::Either;
use libp2p::futures::{AsyncWriteExt, StreamExt};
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

pub const PROTOCOLO: StreamProtocol = StreamProtocol::new("/dei/pipeline/0");
/// T3.17: pedidos de chat de un miembro al coordinador (PROTOCOLO.md seccion 5.7).
pub const PROTOCOLO_USUARIO: StreamProtocol = StreamProtocol::new("/dei/pedido-usuario/1");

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
    /// Circuitos simultaneos maximos en total.
    pub max_circuitos: usize,
    /// Circuitos simultaneos maximos por par.
    pub max_circuitos_por_par: usize,
}

impl Default for ConfigRelay {
    /// Altos, solo para pruebas: 1 TiB y 24 h por circuito (T2.14: los ensayos duran horas).
    fn default() -> Self {
        Self {
            max_circuito_bytes: 1 << 40,
            max_circuito_seg: 24 * 3600,
            max_reservas: 128,
            // Red chica: un pipeline usa 1 circuito por nodo remoto; los defaults de libp2p son 16 y 4.
            max_circuitos: 64,
            max_circuitos_por_par: 16,
        }
    }
}

impl ConfigRelay {
    fn a_libp2p(self) -> relay::Config {
        relay::Config {
            max_circuit_bytes: self.max_circuito_bytes,
            max_circuit_duration: Duration::from_secs(self.max_circuito_seg),
            max_reservations: self.max_reservas,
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
                    tcp.and_then(move |socket, _| async move {
                        match clave_red {
                            Some(psk) => PnetConfig::new(psk)
                                .handshake(socket)
                                .await
                                .map(Either::Left),
                            None => Ok(Either::Right(socket)),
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

        tokio::spawn(async move {
            let mut escuchas: HashMap<_, oneshot::Sender<Result<Multiaddr, String>>> =
                HashMap::new();
            let mut marcados: HashMap<ConnectionId, oneshot::Sender<Result<PeerId, String>>> =
                HashMap::new();
            let mut reloj = tokio::time::interval(Duration::from_millis(100));
            loop {
                tokio::select! {
                    _ = reloj.tick() => {
                        salud_tarea.revisar(Duration::from_millis(espera_tarea.load(Ordering::Relaxed)));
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
                    evento = swarm.select_next_some() => match evento {
                        SwarmEvent::NewListenAddr { listener_id, address } => {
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
                        SwarmEvent::Behaviour(ComportamientoEvent::Identify(identify::Event::Received { info, .. })) => {
                            // La direccion que el otro ve de nosotros es candidata para DCUtR.
                            swarm.add_external_address(info.observed_addr);
                        }
                        SwarmEvent::Behaviour(ComportamientoEvent::Mdns(mdns::Event::Discovered(l))) => {
                            for (peer, dir) in l {
                                let opts = DialOpts::peer_id(peer).addresses(vec![dir]).build();
                                let _ = swarm.dial(opts);
                            }
                        }
                        _ => {}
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
        })
    }

    /// Si `peer` esta declarado caido (T2.3): causa y ms desde su ultimo latido.
    pub fn caida(&self, peer: PeerId) -> Option<(crate::latido::CausaCaida, u64)> {
        self.salud.caida(peer)
    }

    /// Ultima actividad de `peer` (conexion nueva o latido exitoso), aunque este declarado caido (T2.7c).
    pub fn actividad(&self, peer: PeerId) -> Option<std::time::Instant> {
        self.salud.visto(peer)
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

    /// Espera hasta `max` a que DCUtR termine con `peer`. `Some(true)` = directo, `Some(false)` =
    /// fallo (queda el relay), `None` = no hubo resultado a tiempo.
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
        let s = self
            .control
            .clone()
            .open_stream(peer, protocolo)
            .await
            .map_err(|e| ErrorRed::Transporte(e.to_string()))?;
        Ok(Conexion::nueva(
            s,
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
        tokio::spawn(async move {
            while let Some((peer, s)) = entrantes.next().await {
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
    stream: Stream,
    limite: usize,
    peer: PeerId,
    cortados: Cortados,
    pub(crate) salud: Salud,
}

impl Conexion {
    fn nueva(
        stream: Stream,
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
            max_circuitos: 5,
            max_circuitos_por_par: 2,
        };
        let l = c.a_libp2p();
        assert_eq!(l.max_circuit_bytes, 100_000);
        assert_eq!(l.max_circuit_duration, Duration::from_secs(7));
        assert_eq!(l.max_reservations, 3);
        assert_eq!(l.max_circuits, 5);
        assert_eq!(l.max_circuits_per_peer, 2);
        let d = ConfigRelay::default().a_libp2p();
        assert_eq!((d.max_circuits, d.max_circuits_per_peer), (64, 16));
        assert_eq!(d.max_circuit_bytes, 1 << 40);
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
