// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Datos de `activaciones`: floats little-endian en `f32` o `f16` (PROTOCOLO seccion 5.4).

use half::f16;

use crate::error::ErrorRed;

/// Floats a bytes en `formato` (`"f32"` o `"f16"`).
pub fn a_bytes(valores: &[f32], formato: &str) -> Result<Vec<u8>, ErrorRed> {
    match formato {
        "f32" => Ok(valores.iter().flat_map(|v| v.to_le_bytes()).collect()),
        "f16" => Ok(valores
            .iter()
            .flat_map(|v| f16::from_f32(*v).to_le_bytes())
            .collect()),
        otro => Err(ErrorRed::Inesperado(format!("formato desconocido: {otro}"))),
    }
}

/// Bytes en `formato` a floats; el largo tiene que ser multiplo del tamano del valor.
pub fn de_bytes(datos: &[u8], formato: &str) -> Result<Vec<f32>, ErrorRed> {
    let malo = || ErrorRed::Inesperado(format!("{} bytes no son valores {formato}", datos.len()));
    match formato {
        "f32" => {
            let (c, resto) = datos.as_chunks::<4>();
            if !resto.is_empty() {
                return Err(malo());
            }
            Ok(c.iter().map(|b| f32::from_le_bytes(*b)).collect())
        }
        "f16" => {
            let (c, resto) = datos.as_chunks::<2>();
            if !resto.is_empty() {
                return Err(malo());
            }
            Ok(c.iter().map(|b| f16::from_le_bytes(*b).to_f32()).collect())
        }
        otro => Err(ErrorRed::Inesperado(format!("formato desconocido: {otro}"))),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn f32_es_exacto_y_f16_redondea() {
        let v = [1.5f32, -2.25, 0.0, 1000.0, 0.1];
        assert_eq!(de_bytes(&a_bytes(&v, "f32").unwrap(), "f32").unwrap(), v);
        let b = a_bytes(&v, "f16").unwrap();
        assert_eq!(b.len(), v.len() * 2);
        let r = de_bytes(&b, "f16").unwrap();
        assert_eq!(&r[..4], &v[..4]);
        assert!((r[4] - 0.1).abs() < 1e-3 && r[4] != 0.1);
    }

    #[test]
    fn largo_o_formato_malo_da_error() {
        assert!(de_bytes(&[0; 5], "f32").is_err());
        assert!(de_bytes(&[0; 3], "f16").is_err());
        assert!(a_bytes(&[1.0], "f64").is_err());
    }
}
