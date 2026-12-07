// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Prueba de eco: un nodo manda `activaciones` al azar y el otro responde un `token` cuyo `id`
//! es una suma de control de los datos. Sin modelo.

use libp2p::PeerId;
use serde::Serialize;
use tokio::sync::mpsc::Receiver;

use crate::error::ErrorRed;
use crate::mensajes::{Activaciones, ErrorMsg, Hola, Mensaje, Token};
use crate::transporte::{Conexion, Red};

const SESION: [u8; 16] = [7; 16];

pub(crate) fn hola(roles: &[&str]) -> Mensaje {
    Mensaje::Hola(Hola {
        implementacion: format!("dei {}", env!("CARGO_PKG_VERSION")),
        roles: roles.iter().map(|r| (*r).to_string()).collect(),
        ram_util_bytes: 0,
        perfil: None,
        modelos: vec![],
        latido_ms: 1000,
    })
}

/// Suma de los bits (u32 little-endian) de los datos; `datos.len()` multiplo de 4 (resto ignorado).
pub fn suma_de_control(datos: &[u8]) -> u32 {
    let (palabras, _) = datos.as_chunks::<4>();
    palabras
        .iter()
        .fold(0u32, |a, c| a.wrapping_add(u32::from_le_bytes(*c)))
}

/// Atiende los streams entrantes (de `Red::aceptar`) hasta que el canal se cierre.
pub async fn servir(mut entrantes: Receiver<(PeerId, Conexion)>) {
    while let Some((_, c)) = entrantes.recv().await {
        tokio::spawn(async move {
            // El error de un cliente no tumba al servidor; se muestra por stderr.
            if let Err(e) = atender(c).await {
                eprintln!("eco: conexion terminada con error: {e}");
            }
        });
    }
}

async fn atender(mut c: Conexion) -> Result<(), ErrorRed> {
    loop {
        match c.recibir().await {
            Ok(None) => return c.cerrar().await,
            Ok(Some(Mensaje::Hola(_))) => c.enviar(hola(&["calculo"])).await?,
            Ok(Some(Mensaje::Activaciones(a))) => {
                let id = suma_de_control(&a.datos);
                c.enviar(Mensaje::Token(Token {
                    sesion: a.sesion,
                    paso: a.paso,
                    id,
                }))
                .await?;
            }
            Ok(Some(otro)) => {
                c.enviar(Mensaje::Error(ErrorMsg {
                    codigo: "interno".into(),
                    detalle: format!("mensaje no soportado por el eco: {otro:?}"),
                }))
                .await?;
            }
            Err(ErrorRed::Version { remota, local }) => {
                // PROTOCOLO seccion 8: responder `error` con codigo `version` y cerrar.
                c.enviar(Mensaje::Error(ErrorMsg {
                    codigo: "version".into(),
                    detalle: format!("version mayor {remota} no soportada (local {local})"),
                }))
                .await?;
                return c.cerrar().await;
            }
            Err(e) => return Err(e),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Rtt {
    pub mediana: f64,
    pub p95: f64,
}

#[derive(Debug, Serialize)]
pub struct Informe {
    pub pasos: u32,
    pub errores: u32,
    pub dim: u32,
    pub rtt_ms: Rtt,
}

/// Rango mas cercano sobre una muestra ordenada.
pub fn percentil(ordenada: &[f64], p: f64) -> f64 {
    if ordenada.is_empty() {
        return 0.0;
    }
    let i = ((p * ordenada.len() as f64).ceil() as usize).clamp(1, ordenada.len()) - 1;
    ordenada[i]
}

/// SplitMix64 (dominio publico, S. Vigna): floats reproducibles sin depender de otro crate.
fn floats(semilla: u64, n: usize) -> Vec<f32> {
    let mut s = semilla;
    (0..n)
        .map(|_| {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            // 24 bits altos -> [-1, 1)
            ((z >> 40) as f32 / (1u32 << 23) as f32) - 1.0
        })
        .collect()
}

/// Manda `hola` y despues `pasos` mensajes `activaciones` de `dim` floats; verifica cada `id`.
pub async fn cliente(
    red: &Red,
    peer: PeerId,
    pasos: u32,
    dim: u32,
    semilla: u64,
) -> Result<Informe, ErrorRed> {
    let mut c = red.abrir(peer).await?;
    c.enviar(hola(&["terminal"])).await?;
    match c.recibir().await? {
        Some(Mensaje::Hola(_)) => {}
        Some(Mensaje::Error(e)) => {
            return Err(ErrorRed::Remoto {
                codigo: e.codigo,
                detalle: e.detalle,
            });
        }
        otro => {
            return Err(ErrorRed::Inesperado(format!(
                "se esperaba hola, llego {otro:?}"
            )));
        }
    }
    let mut errores = 0;
    let mut tiempos = Vec::with_capacity(pasos as usize);
    for paso in 0..pasos {
        let datos: Vec<u8> = floats(semilla.wrapping_add(u64::from(paso)), dim as usize)
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let esperado = suma_de_control(&datos);
        let t = std::time::Instant::now();
        c.enviar(Mensaje::Activaciones(Activaciones {
            sesion: SESION.to_vec(),
            paso: u64::from(paso),
            posicion: paso,
            n_tokens: 1,
            dim,
            formato: "f32".into(),
            datos,
            ultimo: None,
        }))
        .await?;
        let resp = c.recibir().await?;
        tiempos.push(t.elapsed().as_secs_f64() * 1000.0);
        match resp {
            Some(Mensaje::Token(t)) if t.id == esperado && t.paso == u64::from(paso) => {}
            _ => errores += 1,
        }
    }
    c.cerrar().await?;
    tiempos.sort_by(f64::total_cmp);
    Ok(Informe {
        pasos,
        errores,
        dim,
        rtt_ms: Rtt {
            mediana: percentil(&tiempos, 0.5),
            p95: percentil(&tiempos, 0.95),
        },
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::mensajes::{Sobre, VERSION_MAYOR};
    use crate::transporte::cargar_o_crear_clave;

    async fn par() -> (Red, Red, PeerId) {
        let dir = tempfile::tempdir().unwrap();
        let a = Red::iniciar(cargar_o_crear_clave(&dir.path().join("a")).unwrap(), false).unwrap();
        let b = Red::iniciar(cargar_o_crear_clave(&dir.path().join("b")).unwrap(), false).unwrap();
        let dir_a = a
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap();
        servir_en_segundo_plano(&a);
        let peer = b.conectar(dir_a).await.unwrap();
        assert_eq!(peer, a.peer_id);
        (a, b, peer)
    }

    fn servir_en_segundo_plano(red: &Red) {
        tokio::spawn(servir(red.aceptar().unwrap()));
    }

    #[tokio::test]
    async fn cien_activaciones_de_2048_floats_coinciden() {
        let (_a, b, peer) = par().await;
        let inf = cliente(&b, peer, 100, 2048, 1).await.unwrap();
        assert_eq!((inf.pasos, inf.errores), (100, 0));
    }

    #[tokio::test]
    async fn version_distinta_da_error_y_cierra() {
        let (_a, b, peer) = par().await;
        let mut c = b.abrir(peer).await.unwrap();
        c.enviar_sobre(&Sobre {
            v: VERSION_MAYOR + 1,
            mensaje: hola(&["terminal"]),
        })
        .await
        .unwrap();
        match c.recibir().await.unwrap() {
            Some(Mensaje::Error(e)) => assert_eq!(e.codigo, "version"),
            otro => panic!("se esperaba error de version, llego {otro:?}"),
        }
        assert!(
            c.recibir().await.unwrap().is_none(),
            "la conexion debia cerrarse"
        );
    }

    #[test]
    fn percentiles_y_suma() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentil(&v, 0.5), 50.0);
        assert_eq!(percentil(&v, 0.95), 95.0);
        assert_eq!(suma_de_control(&[1, 0, 0, 0, 2, 0, 0, 0]), 3);
    }
}
