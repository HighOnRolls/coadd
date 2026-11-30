// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Cuadro (PROTOCOLO.md seccion 1): longitud LEB128 sin signo + cuerpo CBOR.

use libp2p::futures::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use serde::Deserialize;

use crate::error::ErrorRed;
use crate::mensajes::Sobre;

/// Limite de tamano de cuerpo por defecto: 64 MiB.
pub const LIMITE_POR_DEFECTO: usize = 64 * 1024 * 1024;

fn escribir_varint(mut n: u64, salida: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            salida.push(byte);
            return;
        }
        salida.push(byte | 0x80);
    }
}

/// Lee un varint de `datos`; devuelve (valor, bytes usados).
fn leer_varint(datos: &[u8]) -> Result<(u64, usize), ErrorRed> {
    let mut valor = 0u64;
    for (i, &b) in datos.iter().enumerate().take(10) {
        // El byte 10 solo puede aportar el bit 63.
        if i == 9 && b > 1 {
            return Err(ErrorRed::LongitudInvalida);
        }
        valor |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Ok((valor, i + 1));
        }
    }
    Err(ErrorRed::LongitudInvalida)
}

fn controlar(tamano: u64, limite: usize) -> Result<usize, ErrorRed> {
    match usize::try_from(tamano) {
        Ok(t) if t <= limite => Ok(t),
        _ => Err(ErrorRed::CuadroGrande { tamano, limite }),
    }
}

/// Cuerpo CBOR de un mensaje, sin el prefijo de longitud.
pub fn codificar_cuerpo(s: &Sobre) -> Result<Vec<u8>, ErrorRed> {
    let mut cuerpo = Vec::new();
    ciborium::into_writer(s, &mut cuerpo).map_err(|e| ErrorRed::Cbor(e.to_string()))?;
    Ok(cuerpo)
}

/// Cuadro completo (longitud + cuerpo). Error si el cuerpo pasa de `limite`.
pub fn codificar(s: &Sobre, limite: usize) -> Result<Vec<u8>, ErrorRed> {
    let cuerpo = codificar_cuerpo(s)?;
    controlar(cuerpo.len() as u64, limite)?;
    let mut cuadro = Vec::with_capacity(cuerpo.len() + 5);
    escribir_varint(cuerpo.len() as u64, &mut cuadro);
    cuadro.extend_from_slice(&cuerpo);
    Ok(cuadro)
}

/// Decodifica un cuerpo CBOR (sin prefijo). Ignora los campos desconocidos.
pub fn decodificar(cuerpo: &[u8]) -> Result<Sobre, ErrorRed> {
    ciborium::from_reader(cuerpo).map_err(|e| ErrorRed::Cbor(e.to_string()))
}

/// Decodifica un cuadro completo en memoria (prefijo + cuerpo).
pub fn decodificar_cuadro(cuadro: &[u8], limite: usize) -> Result<Sobre, ErrorRed> {
    let (len, usados) = leer_varint(cuadro)?;
    let len = controlar(len, limite)?;
    let cuerpo = cuadro
        .get(usados..usados + len)
        .ok_or_else(|| ErrorRed::Cbor("cuadro truncado".into()))?;
    decodificar(cuerpo)
}

/// Escribe un cuadro y vacia el buffer.
pub async fn escribir_cuadro<W: AsyncWrite + Unpin>(
    w: &mut W,
    s: &Sobre,
    limite: usize,
) -> Result<(), ErrorRed> {
    w.write_all(&codificar(s, limite)?).await?;
    w.flush().await?;
    Ok(())
}

/// Lee un cuadro. `Ok(None)` si el otro lado cerro limpio antes de empezar uno.
/// La version mayor se mira antes de interpretar el resto (seccion 8).
pub async fn leer_cuadro<R: AsyncRead + Unpin>(
    r: &mut R,
    limite: usize,
    version_local: u32,
) -> Result<Option<Sobre>, ErrorRed> {
    let mut valor = 0u64;
    let mut i = 0usize;
    loop {
        let mut b = [0u8; 1];
        if r.read(&mut b).await? == 0 {
            return if i == 0 {
                Ok(None)
            } else {
                Err(ErrorRed::Cerrada)
            };
        }
        if i == 9 && b[0] > 1 {
            return Err(ErrorRed::LongitudInvalida);
        }
        valor |= u64::from(b[0] & 0x7f) << (7 * i);
        i += 1;
        if b[0] & 0x80 == 0 {
            break;
        }
        if i == 10 {
            return Err(ErrorRed::LongitudInvalida);
        }
    }
    // Se controla antes de reservar memoria.
    let len = controlar(valor, limite)?;
    let mut cuerpo = vec![0u8; len];
    r.read_exact(&mut cuerpo)
        .await
        .map_err(|_| ErrorRed::Cerrada)?;
    #[derive(Deserialize)]
    struct SoloV {
        v: u32,
    }
    let solo: SoloV =
        ciborium::from_reader(cuerpo.as_slice()).map_err(|e| ErrorRed::Cbor(e.to_string()))?;
    if solo.v != version_local {
        return Err(ErrorRed::Version {
            remota: solo.v,
            local: version_local,
        });
    }
    decodificar(&cuerpo).map(Some)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::mensajes::{Mensaje, Token};

    fn token(n: usize) -> Sobre {
        Sobre::nuevo(Mensaje::Token(Token {
            sesion: vec![0; n],
            paso: 1,
            id: 1,
        }))
    }

    #[test]
    fn cuadro_mas_grande_que_el_limite_da_error() {
        let r = codificar(&token(1000), 100);
        assert!(matches!(r, Err(ErrorRed::CuadroGrande { limite: 100, .. })));
    }

    #[test]
    fn varint_ida_y_vuelta() {
        for n in [0u64, 1, 127, 128, 300, u32::MAX as u64, u64::MAX] {
            let mut v = Vec::new();
            escribir_varint(n, &mut v);
            assert_eq!(leer_varint(&v).unwrap(), (n, v.len()));
        }
    }

    #[test]
    fn lectura_rechaza_longitud_enorme_sin_reservar() {
        // Longitud declarada de ~2^40 con limite de 1 KiB: error, no pánico ni OOM.
        let mut v = Vec::new();
        escribir_varint(1 << 40, &mut v);
        let r = libp2p::futures::executor::block_on(leer_cuadro(&mut v.as_slice(), 1024, 0));
        assert!(matches!(r, Err(ErrorRed::CuadroGrande { .. })));
    }

    #[test]
    fn leer_cuadro_completo_y_fin_limpio() {
        let bytes = codificar(&token(16), 1 << 20).unwrap();
        let mut lector = bytes.as_slice();
        let r = libp2p::futures::executor::block_on(leer_cuadro(&mut lector, 1 << 20, 0));
        assert_eq!(r.unwrap(), Some(token(16)));
        let r = libp2p::futures::executor::block_on(leer_cuadro(&mut lector, 1 << 20, 0));
        assert_eq!(r.unwrap(), None);
    }

    /// T1.16: el tensor va como byte string CBOR (no como arreglo de floats): el cuadro de
    /// activaciones de OLMoE (2048 f32) pesa los 8192 bytes de datos mas una cabecera chica.
    #[test]
    fn activaciones_olmoe_pesan_poco_mas_que_los_datos() {
        use crate::mensajes::Activaciones;
        let s = Sobre::nuevo(Mensaje::Activaciones(Activaciones {
            sesion: vec![9; 16],
            paso: 100,
            posicion: 100,
            n_tokens: 1,
            dim: 2048,
            formato: "f32".into(),
            datos: vec![0x5a; 2048 * 4],
            ultimo: None,
        }));
        let cuadro = codificar(&s, 1 << 20).unwrap();
        eprintln!("bytes por cuadro de activaciones: {}", cuadro.len());
        assert!(cuadro.len() < 8192 + 150, "{}", cuadro.len());
        let t = std::time::Instant::now();
        for _ in 0..1000 {
            let c = codificar(&s, 1 << 20).unwrap();
            assert_eq!(decodificar_cuadro(&c, 1 << 20).unwrap(), s);
        }
        eprintln!("codec ida y vuelta: {:?} por mensaje", t.elapsed() / 1000);
    }
}
