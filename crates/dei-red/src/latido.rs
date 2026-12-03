// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Latido y deteccion de caidas (T2.3): el `ping` estandar de libp2p cada 1 s. Un nodo esta caido
//! si se cierra su conexion o si pasa `espera_caida` sin un latido exitoso. Solo detecta.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libp2p::PeerId;

/// Intervalo del latido.
pub const INTERVALO: Duration = Duration::from_secs(1);
/// Espera por defecto antes de declarar caido a un nodo mudo.
pub const ESPERA_CAIDA_POR_DEFECTO: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CausaCaida {
    /// El proceso murio o la conexion se cerro.
    ConexionCerrada,
    /// La conexion sigue abierta pero no hay latidos.
    Silencio,
}

impl fmt::Display for CausaCaida {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ConexionCerrada => "ConexionCerrada",
            Self::Silencio => "Silencio",
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct Estado {
    ultimo: Instant,
    /// Ultima actividad del par (conexion nueva o latido exitoso), este o no declarado caido (T2.7c).
    visto: Instant,
    caida: Option<(CausaCaida, u64)>,
}

/// Salud de los pares conectados, compartida entre el swarm y las conexiones.
#[derive(Debug, Clone, Default)]
pub(crate) struct Salud(Arc<Mutex<HashMap<PeerId, Estado>>>);

impl Salud {
    fn con<R>(&self, f: impl FnOnce(&mut HashMap<PeerId, Estado>) -> R) -> Option<R> {
        self.0.lock().ok().map(|mut m| f(&mut m))
    }

    /// Conexion nueva: vuelve a estar vivo.
    pub(crate) fn conectado(&self, peer: PeerId) {
        self.con(|m| {
            m.insert(
                peer,
                Estado {
                    ultimo: Instant::now(),
                    visto: Instant::now(),
                    caida: None,
                },
            );
        });
    }

    /// Ultima actividad de `peer` (T2.7c); `None` si nunca se conecto.
    pub(crate) fn visto(&self, peer: PeerId) -> Option<Instant> {
        self.con(|m| m.get(&peer).map(|e| e.visto)).flatten()
    }

    pub(crate) fn latido(&self, peer: PeerId) {
        self.con(|m| {
            let Some(e) = m.get_mut(&peer) else { return };
            e.visto = Instant::now();
            match e.caida {
                None => e.ultimo = Instant::now(),
                // Un par mudo que reanuda sobre la misma conexion vuelve a estar vivo (T2.5b).
                // Con `ConexionCerrada` no llegan latidos: esa caida solo la borra `conectado`.
                Some((CausaCaida::Silencio, _)) => {
                    let ms = u64::try_from(e.ultimo.elapsed().as_millis()).unwrap_or(u64::MAX);
                    *e = Estado {
                        ultimo: Instant::now(),
                        visto: e.visto,
                        caida: None,
                    };
                    eprintln!("nodo {peer} volvio (latido) tras {ms} ms");
                }
                Some(_) => {}
            }
        });
    }

    pub(crate) fn cerrada(&self, peer: PeerId) {
        self.marcar(peer, CausaCaida::ConexionCerrada);
    }

    fn marcar(&self, peer: PeerId, causa: CausaCaida) {
        let ms = self.con(|m| {
            m.get_mut(&peer).filter(|e| e.caida.is_none()).map(|e| {
                let ms = u64::try_from(e.ultimo.elapsed().as_millis()).unwrap_or(u64::MAX);
                e.caida = Some((causa, ms));
                ms
            })
        });
        if let Some(Some(ms)) = ms {
            eprintln!("nodo {peer} caido ({causa}) tras {ms} ms sin latido");
        }
    }

    /// Declara `Silencio` a los pares sin latido hace mas de `espera`.
    pub(crate) fn revisar(&self, espera: Duration) {
        let mudos: Vec<PeerId> = self
            .con(|m| {
                m.iter()
                    .filter(|(_, e)| e.caida.is_none() && e.ultimo.elapsed() > espera)
                    .map(|(p, _)| *p)
                    .collect()
            })
            .unwrap_or_default();
        for p in mudos {
            self.marcar(p, CausaCaida::Silencio);
        }
    }

    pub(crate) fn caida(&self, peer: PeerId) -> Option<(CausaCaida, u64)> {
        self.con(|m| m.get(&peer).and_then(|e| e.caida)).flatten()
    }

    /// Espera hasta que `peer` este caido (consulta cada 50 ms).
    pub(crate) async fn vigilar(&self, peer: PeerId) -> (CausaCaida, u64) {
        loop {
            if let Some(c) = self.caida(peer) {
                return c;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod pruebas {
    use std::net::SocketAddr;

    use libp2p::multiaddr::Protocol;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::watch;

    use super::*;
    use crate::eco;
    use crate::error::ErrorRed;
    use crate::mensajes::{Activaciones, Mensaje};
    use crate::transporte::{Red, cargar_o_crear_clave};

    #[derive(Clone, Copy, PartialEq)]
    enum Falla {
        Ninguna,
        Cortar,
        Mudo,
    }

    /// Proxy TCP de pruebas: reenvia entre el coordinador y el nodo; puede cortar o quedarse mudo
    /// (deja de leer y de reenviar sin cerrar el socket).
    struct Proxy {
        dir: SocketAddr,
        falla: watch::Sender<Falla>,
    }

    impl Proxy {
        async fn nuevo(destino: SocketAddr) -> Self {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let dir = l.local_addr().unwrap();
            let (falla, rx) = watch::channel(Falla::Ninguna);
            tokio::spawn(async move {
                while let Ok((a, _)) = l.accept().await {
                    let b = TcpStream::connect(destino).await.unwrap();
                    let (ar, aw) = a.into_split();
                    let (br, bw) = b.into_split();
                    tokio::spawn(copiar(ar, bw, rx.clone()));
                    tokio::spawn(copiar(br, aw, rx.clone()));
                }
            });
            Self { dir, falla }
        }
    }

    async fn copiar(
        mut de: tokio::net::tcp::OwnedReadHalf,
        mut a: tokio::net::tcp::OwnedWriteHalf,
        mut falla: watch::Receiver<Falla>,
    ) {
        let mut buf = [0u8; 4096];
        loop {
            while *falla.borrow() == Falla::Mudo {
                if falla.changed().await.is_err() {
                    return;
                }
            }
            if *falla.borrow() == Falla::Cortar {
                return; // suelta ambas mitades: cierra el socket
            }
            tokio::select! {
                n = de.read(&mut buf) => match n {
                    Ok(n) if n > 0 => {
                        // Los datos que ya se leyeron cuando empieza el mutismo se reenvian al
                        // terminar (el kernel retiene el resto): la generacion se retrasa, no pierde.
                        while *falla.borrow() == Falla::Mudo {
                            if falla.changed().await.is_err() {
                                return;
                            }
                        }
                        if *falla.borrow() == Falla::Cortar || a.write_all(&buf[..n]).await.is_err() {
                            return;
                        }
                    }
                    _ => return,
                },
                _ = falla.changed() => {}
            }
        }
    }

    /// Nodo eco + proxy delante + coordinador con `espera`; devuelve todo ya conectado.
    async fn montar(espera: Duration) -> (Red, Red, Proxy, PeerId, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        let nodo = Red::iniciar(cargar_o_crear_clave(&d.path().join("n")).unwrap(), false).unwrap();
        let coord =
            Red::iniciar(cargar_o_crear_clave(&d.path().join("c")).unwrap(), false).unwrap();
        coord.fijar_espera_caida(espera);
        let dir = nodo
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap();
        let puerto = dir
            .iter()
            .find_map(|p| {
                if let Protocol::Tcp(p) = p {
                    Some(p)
                } else {
                    None
                }
            })
            .unwrap();
        tokio::spawn(eco::servir(nodo.aceptar().unwrap()));
        let proxy = Proxy::nuevo(SocketAddr::from(([127, 0, 0, 1], puerto))).await;
        let por_proxy = format!(
            "/ip4/127.0.0.1/tcp/{}/p2p/{}",
            proxy.dir.port(),
            nodo.peer_id
        )
        .parse()
        .unwrap();
        let peer = coord.conectar(por_proxy).await.unwrap();
        (nodo, coord, proxy, peer, d)
    }

    fn act(paso: u64) -> Mensaje {
        Mensaje::Activaciones(Activaciones {
            sesion: vec![7; 16],
            paso,
            posicion: 0,
            n_tokens: 1,
            dim: 4,
            formato: "f32".into(),
            datos: vec![1; 16],
            ultimo: None,
        })
    }

    async fn paso(c: &mut crate::Conexion, n: u64) -> Result<Option<Mensaje>, ErrorRed> {
        c.enviar(act(n)).await?;
        c.recibir().await
    }

    #[tokio::test]
    async fn corte_a_mitad_de_generacion_es_conexion_cerrada() {
        let (_n, coord, proxy, peer, _d) = montar(Duration::from_secs(10)).await;
        let mut c = coord.abrir(peer).await.unwrap();
        for i in 0..5 {
            assert!(paso(&mut c, i).await.unwrap().is_some());
        }
        let t = Instant::now();
        proxy.falla.send(Falla::Cortar).unwrap();
        let e = paso(&mut c, 5).await.unwrap_err();
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        assert!(
            matches!(
                e,
                ErrorRed::NodoCaido {
                    causa: CausaCaida::ConexionCerrada,
                    ..
                }
            ),
            "{e:?}"
        );
    }

    #[tokio::test]
    async fn silencio_de_3s_con_espera_1s_es_silencio() {
        let (_n, coord, proxy, peer, _d) = montar(Duration::from_secs(1)).await;
        let mut c = coord.abrir(peer).await.unwrap();
        assert!(paso(&mut c, 0).await.unwrap().is_some());
        proxy.falla.send(Falla::Mudo).unwrap();
        let t = Instant::now();
        let e = paso(&mut c, 1).await.unwrap_err();
        let ms = t.elapsed();
        match e {
            ErrorRed::NodoCaido {
                causa: CausaCaida::Silencio,
                ms_desde_ultimo_latido,
                ..
            } => {
                assert!(
                    (1000..2000).contains(&ms_desde_ultimo_latido),
                    "{ms_desde_ultimo_latido}"
                );
            }
            otro => panic!("{otro:?}"),
        }
        assert!(ms < Duration::from_secs(2), "{ms:?}");
    }

    #[tokio::test]
    async fn silencio_corto_no_es_falso_positivo() {
        let (_n, coord, proxy, peer, _d) = montar(Duration::from_secs(2)).await;
        let mut c = coord.abrir(peer).await.unwrap();
        assert!(paso(&mut c, 0).await.unwrap().is_some());
        proxy.falla.send(Falla::Mudo).unwrap();
        let reanudar = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            proxy.falla.send(Falla::Ninguna).unwrap();
            proxy
        });
        // El mensaje queda retenido 0,5 s y despues la generacion sigue sin error.
        for i in 1..4 {
            assert!(paso(&mut c, i).await.unwrap().is_some());
        }
        let _proxy = reanudar.await.unwrap();
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert!(coord.salud.caida(peer).is_none());
    }

    #[test]
    fn caido_por_silencio_vuelve_con_un_latido() {
        let s = Salud::default();
        let p = PeerId::random();
        s.conectado(p);
        std::thread::sleep(Duration::from_millis(30));
        s.revisar(Duration::from_millis(10));
        assert_eq!(s.caida(p).map(|c| c.0), Some(CausaCaida::Silencio));
        s.latido(p);
        assert!(s.caida(p).is_none());
        // Una conexion cerrada no revive con un latido tardio.
        s.cerrada(p);
        s.latido(p);
        assert_eq!(s.caida(p).map(|c| c.0), Some(CausaCaida::ConexionCerrada));
    }
}
