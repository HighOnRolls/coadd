// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Membresia por desafio (R1, PROTOCOLO.md "Membresia por desafio", ADR 0024): `/dei/miembro/1`.
//!
//! Una conexion que no paso por pnet (circuito por relay) solo prueba que el otro extremo tiene
//! cierto PeerId, no que tenga la clave de red. Los dos lados se demuestran la clave con un HMAC
//! sobre los dos nonces y los dos PeerId (el orden distingue emisor de receptor: un tag reflejado
//! o de otra sesion no sirve).

use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use libp2p::futures::{AsyncReadExt, AsyncWriteExt};
use libp2p::{PeerId, StreamProtocol};
use sha2::Sha256;

pub const PROTOCOLO_MIEMBRO: StreamProtocol = StreamProtocol::new("/dei/miembro/1");
/// Plazo para completar el desafio; vencido, se corta la conexion.
pub const PLAZO: Duration = Duration::from_secs(5);
const ETIQUETA: &[u8] = b"dei-miembro-v1";

type Hm = Hmac<Sha256>;

fn mac(
    clave: &[u8; 32],
    nonce_emisor: &[u8; 32],
    nonce_receptor: &[u8; 32],
    emisor: &PeerId,
    receptor: &PeerId,
) -> Hm {
    // El HMAC acepta claves de cualquier largo: `new_from_slice` no falla con 32 bytes.
    let mut m = <Hm as KeyInit>::new_from_slice(clave).unwrap_or_else(|_| unreachable!());
    m.update(ETIQUETA);
    m.update(nonce_emisor);
    m.update(nonce_receptor);
    m.update(&emisor.to_bytes());
    m.update(&receptor.to_bytes());
    m
}

/// Tag que `emisor` le manda a `receptor`.
pub fn etiqueta(
    clave: &[u8; 32],
    nonce_emisor: &[u8; 32],
    nonce_receptor: &[u8; 32],
    emisor: &PeerId,
    receptor: &PeerId,
) -> [u8; 32] {
    mac(clave, nonce_emisor, nonce_receptor, emisor, receptor)
        .finalize()
        .into_bytes()
        .into()
}

/// Verifica en tiempo constante el tag recibido de `emisor`.
pub fn verificar(
    clave: &[u8; 32],
    nonce_emisor: &[u8; 32],
    nonce_receptor: &[u8; 32],
    emisor: &PeerId,
    receptor: &PeerId,
    tag: &[u8],
) -> bool {
    mac(clave, nonce_emisor, nonce_receptor, emisor, receptor)
        .verify_slice(tag)
        .is_ok()
}

/// Corre el desafio sobre `s` (el iniciador abre el stream y manda primero su nonce). Ok = el otro
/// lado conoce la clave. `yo` y `otro` son los PeerId autenticados por noise.
pub async fn desafiar<S>(
    s: &mut S,
    clave: &[u8; 32],
    yo: &PeerId,
    otro: &PeerId,
    iniciador: bool,
) -> Result<(), String>
where
    S: libp2p::futures::AsyncRead + libp2p::futures::AsyncWrite + Unpin,
{
    let io = |e: std::io::Error| format!("desafio de membresia: {e}");
    let mio: [u8; 32] = rand::random();
    let mut ajeno = [0u8; 32];
    if iniciador {
        s.write_all(&mio).await.map_err(io)?;
        s.flush().await.map_err(io)?;
        s.read_exact(&mut ajeno).await.map_err(io)?;
    } else {
        s.read_exact(&mut ajeno).await.map_err(io)?;
        s.write_all(&mio).await.map_err(io)?;
    }
    s.write_all(&etiqueta(clave, &mio, &ajeno, yo, otro))
        .await
        .map_err(io)?;
    s.flush().await.map_err(io)?;
    let mut tag = [0u8; 32];
    s.read_exact(&mut tag).await.map_err(io)?;
    if verificar(clave, &ajeno, &mio, otro, yo, &tag) {
        Ok(())
    } else {
        Err("la respuesta al desafio no es valida (clave de red distinta)".into())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;
    use libp2p::identity::Keypair;

    fn id() -> PeerId {
        Keypair::generate_ed25519().public().to_peer_id()
    }

    #[test]
    fn tag_valido_y_rechazos() {
        let (k, otra) = ([1u8; 32], [2u8; 32]);
        let (a, b) = (id(), id());
        let (na, nb) = ([3u8; 32], [4u8; 32]);
        let t = etiqueta(&k, &na, &nb, &a, &b);
        assert!(verificar(&k, &na, &nb, &a, &b, &t));
        // clave mala
        assert!(!verificar(&otra, &na, &nb, &a, &b, &t));
        // respuesta de otra sesion (otro nonce del receptor)
        assert!(!verificar(&k, &na, &[5u8; 32], &a, &b, &t));
        // reflejada: el tag de a->b no vale como tag de b->a
        assert!(!verificar(&k, &nb, &na, &b, &a, &t));
        // truncada
        assert!(!verificar(&k, &na, &nb, &a, &b, &t[..31]));
    }
}
