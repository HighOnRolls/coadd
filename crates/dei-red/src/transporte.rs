// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// El derive de NetworkBehaviour genera codigo con un warning propio (unreachable_code).
#![allow(unreachable_code)]

//! Transporte: TCP + Noise + Yamux, protocolo `/dei/pipeline/0` sobre streams de libp2p.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use libp2p::futures::{AsyncWriteExt, StreamExt};
use libp2p::swarm::behaviour::toggle::Toggle;
use libp2p::swarm::dial_opts::DialOpts;
use libp2p::swarm::{ConnectionId, NetworkBehaviour, SwarmEvent};
use libp2p::{
    Multiaddr, PeerId, Stream, StreamProtocol, autonat, dcutr, identify, identity, mdns, multiaddr,
    noise, relay, tcp, yamux,
};
use libp2p_stream as stream;
use tokio::sync::{mpsc, oneshot};

use crate::cuadro::{LIMITE_POR_DEFECTO, escribir_cuadro, leer_cuadro};
use crate::error::ErrorRed;
use crate::mensajes::{Mensaje, Sobre, VERSION_MAYOR};

pub const PROTOCOLO: StreamProtocol = StreamProtocol::new("/dei/pipeline/0");

#[derive(NetworkBehaviour)]
struct Comportamiento {
    stream: stream::Behaviour,
    mdns: Toggle<mdns::tokio::Behaviour>,
    // Atravesar NAT sin abrir puertos (T1.10): reservas en un relay, hole punching, deteccion de NAT.
    relay_cliente: relay::client::Behaviour,
    relay_servidor: Toggle<relay::Behaviour>,
    dcutr: dcutr::Behaviour,
    identify: identify::Behaviour,
    autonat_cliente: autonat::v2::client::Behaviour,
    autonat_servidor: autonat::v2::server::Behaviour,
}

/// Limites de un relay v2 propio. Los de rust-libp2p por defecto (2 min y 128 KiB por circuito)
/// no alcanzan para llevar datos: ~16 tokens.
#[derive(Debug, Clone, Copy)]
pub struct ConfigRelay {
    pub max_circuito_bytes: u64,
    pub max_circuito_seg: u64,
    pub max_reservas: usize,
}

impl Default for ConfigRelay {
    /// Altos, solo para pruebas: 4 GiB y 2 h por circuito.
    fn default() -> Self {
        Self {
            max_circuito_bytes: 4 << 30,
            max_circuito_seg: 2 * 3600,
            max_reservas: 128,
        }
    }
}

/// Resultado de DCUtR por par: `true` si se logro una conexion directa.
type Directos = Arc<Mutex<HashMap<PeerId, bool>>>;

enum Orden {
    Escuchar(Multiaddr, oneshot::Sender<Result<Multiaddr, String>>),
    Marcar(Multiaddr, oneshot::Sender<Result<PeerId, String>>),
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

/// Un nodo de red: identidad, swarm (en una tarea de tokio) y acceso a los streams.
pub struct Red {
    pub peer_id: PeerId,
    pub limite: usize,
    control: stream::Control,
    ordenes: mpsc::Sender<Orden>,
    directos: Directos,
}

impl Red {
    /// Arranca el nodo. Debe llamarse dentro de un runtime de tokio.
    pub fn iniciar(clave: identity::Keypair, con_mdns: bool) -> Result<Self, ErrorRed> {
        Self::iniciar_con(clave, con_mdns, None)
    }

    /// Como `iniciar`; con `relay` el nodo ademas sirve de relay v2 para otros.
    pub fn iniciar_con(
        clave: identity::Keypair,
        con_mdns: bool,
        relay: Option<ConfigRelay>,
    ) -> Result<Self, ErrorRed> {
        let peer_id = clave.public().to_peer_id();
        let falla = |e: &dyn std::fmt::Display| ErrorRed::Transporte(e.to_string());
        let mut swarm = libp2p::SwarmBuilder::with_existing_identity(clave)
            .with_tokio()
            .with_tcp(
                // TCP_NODELAY: mensajes chicos de ida y vuelta; DEI_NODELAY=0 lo apaga (solo para medir, T1.3b).
                tcp::Config::default().nodelay(std::env::var("DEI_NODELAY").as_deref() != Ok("0")),
                noise::Config::new,
                yamux::Config::default,
            )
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
                    let cfg = relay::Config {
                        max_circuit_bytes: c.max_circuito_bytes,
                        max_circuit_duration: Duration::from_secs(c.max_circuito_seg),
                        max_reservations: c.max_reservas,
                        ..Default::default()
                    };
                    relay::Behaviour::new(yo, cfg)
                });
                Ok(Comportamiento {
                    stream: stream::Behaviour::new(),
                    mdns: mdns.into(),
                    relay_cliente,
                    relay_servidor: relay_servidor.into(),
                    dcutr: dcutr::Behaviour::new(yo),
                    identify: identify::Behaviour::new(identify::Config::new(
                        "/dei/id/0".into(),
                        k.public(),
                    )),
                    autonat_cliente: autonat::v2::client::Behaviour::default(),
                    autonat_servidor: autonat::v2::server::Behaviour::default(),
                })
            })
            .map_err(|e| falla(&e))?
            .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(3600)))
            .build();
        let control = swarm.behaviour().stream.new_control();
        let (ordenes, mut rx) = mpsc::channel::<Orden>(8);
        let directos: Directos = Arc::default();
        let directos_tarea = directos.clone();
        let es_relay = relay.is_some();

        tokio::spawn(async move {
            let mut escuchas: HashMap<_, oneshot::Sender<Result<Multiaddr, String>>> =
                HashMap::new();
            let mut marcados: HashMap<ConnectionId, oneshot::Sender<Result<PeerId, String>>> =
                HashMap::new();
            loop {
                tokio::select! {
                    orden = rx.recv() => match orden {
                        None => return,
                        Some(Orden::Escuchar(dir, resp)) => match swarm.listen_on(dir) {
                            Ok(id) => { escuchas.insert(id, resp); }
                            Err(e) => { let _ = resp.send(Err(e.to_string())); }
                        },
                        Some(Orden::Marcar(dir, resp)) => {
                            // Con /p2p-circuit el primer salto es el relay: se marca al par final.
                            let opts = match dir.iter().last() {
                                Some(multiaddr::Protocol::P2p(p)) => {
                                    DialOpts::peer_id(p).addresses(vec![dir]).build()
                                }
                                _ => DialOpts::unknown_peer_id().address(dir).build(),
                            };
                            let id = opts.connection_id();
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
                        SwarmEvent::ConnectionEstablished { peer_id, connection_id, .. } => {
                            if let Some(r) = marcados.remove(&connection_id) {
                                let _ = r.send(Ok(peer_id));
                            }
                        }
                        SwarmEvent::OutgoingConnectionError { connection_id, error, .. } => {
                            if let Some(r) = marcados.remove(&connection_id) {
                                let _ = r.send(Err(error.to_string()));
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
            control,
            ordenes,
            directos,
        })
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

    /// Se conecta a `dir` y devuelve el PeerId del otro nodo.
    pub async fn conectar(&self, dir: Multiaddr) -> Result<PeerId, ErrorRed> {
        let (tx, rx) = oneshot::channel();
        self.mandar(Orden::Marcar(dir, tx)).await?;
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
        let s = self
            .control
            .clone()
            .open_stream(peer, PROTOCOLO)
            .await
            .map_err(|e| ErrorRed::Transporte(e.to_string()))?;
        Ok(Conexion::nueva(s, self.limite))
    }

    /// Streams entrantes de `/dei/pipeline/0`. Solo se puede pedir una vez por nodo.
    pub fn aceptar(&self) -> Result<mpsc::Receiver<(PeerId, Conexion)>, ErrorRed> {
        let mut entrantes = self
            .control
            .clone()
            .accept(PROTOCOLO)
            .map_err(|e| ErrorRed::Transporte(e.to_string()))?;
        let (tx, rx) = mpsc::channel(16);
        let limite = self.limite;
        tokio::spawn(async move {
            while let Some((peer, s)) = entrantes.next().await {
                if tx.send((peer, Conexion::nueva(s, limite))).await.is_err() {
                    return;
                }
            }
        });
        Ok(rx)
    }
}

/// Un stream con cuadros: los mensajes llegan en el orden en que se mandaron.
pub struct Conexion {
    stream: Stream,
    limite: usize,
}

impl Conexion {
    fn nueva(stream: Stream, limite: usize) -> Self {
        Self { stream, limite }
    }

    pub async fn enviar(&mut self, m: Mensaje) -> Result<(), ErrorRed> {
        self.enviar_sobre(&Sobre::nuevo(m)).await
    }

    /// Para mandar un sobre con `v` arbitraria (pruebas de version).
    pub async fn enviar_sobre(&mut self, s: &Sobre) -> Result<(), ErrorRed> {
        escribir_cuadro(&mut self.stream, s, self.limite).await
    }

    /// `Ok(None)` si el otro lado cerro. Un `error` remoto llega como `Mensaje::Error`.
    /// Version mayor distinta: `ErrorRed::Version`.
    pub async fn recibir(&mut self) -> Result<Option<Mensaje>, ErrorRed> {
        Ok(leer_cuadro(&mut self.stream, self.limite, VERSION_MAYOR)
            .await?
            .map(|s| s.mensaje))
    }

    /// Cierra el lado de escritura.
    pub async fn cerrar(&mut self) -> Result<(), ErrorRed> {
        self.stream.close().await?;
        Ok(())
    }
}
