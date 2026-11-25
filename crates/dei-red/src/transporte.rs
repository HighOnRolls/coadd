// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// El derive de NetworkBehaviour genera codigo con un warning propio (unreachable_code).
#![allow(unreachable_code)]

//! Transporte: TCP + Noise + Yamux, protocolo `/dei/pipeline/0` sobre streams de libp2p.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use libp2p::futures::{AsyncWriteExt, StreamExt};
use libp2p::swarm::behaviour::toggle::Toggle;
use libp2p::swarm::dial_opts::DialOpts;
use libp2p::swarm::{ConnectionId, NetworkBehaviour, SwarmEvent};
use libp2p::{Multiaddr, PeerId, Stream, StreamProtocol, identity, mdns, noise, tcp, yamux};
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
}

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
}

impl Red {
    /// Arranca el nodo. Debe llamarse dentro de un runtime de tokio.
    pub fn iniciar(clave: identity::Keypair, con_mdns: bool) -> Result<Self, ErrorRed> {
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
            .with_behaviour(|k| {
                let mdns = if con_mdns {
                    Some(mdns::tokio::Behaviour::new(
                        mdns::Config::default(),
                        k.public().to_peer_id(),
                    )?)
                } else {
                    None
                };
                Ok(Comportamiento {
                    stream: stream::Behaviour::new(),
                    mdns: mdns.into(),
                })
            })
            .map_err(|e| falla(&e))?
            .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(3600)))
            .build();
        let control = swarm.behaviour().stream.new_control();
        let (ordenes, mut rx) = mpsc::channel::<Orden>(8);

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
                            let opts = DialOpts::unknown_peer_id().address(dir).build();
                            let id = opts.connection_id();
                            match swarm.dial(opts) {
                                Ok(()) => { marcados.insert(id, resp); }
                                Err(e) => { let _ = resp.send(Err(e.to_string())); }
                            }
                        }
                    },
                    evento = swarm.select_next_some() => match evento {
                        SwarmEvent::NewListenAddr { listener_id, address } => {
                            if let Some(r) = escuchas.remove(&listener_id) {
                                let _ = r.send(Ok(address));
                            }
                        }
                        SwarmEvent::ListenerError { listener_id, error } => {
                            if let Some(r) = escuchas.remove(&listener_id) {
                                let _ = r.send(Err(error.to_string()));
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
