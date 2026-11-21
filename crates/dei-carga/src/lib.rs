// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Modulo 06 (Model Loading Toolkit). Por ahora solo valida archivos GGUF.

use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum ErrorCarga {
    #[error("no se pudo leer {ruta}: {fuente}")]
    Lectura {
        ruta: PathBuf,
        #[source]
        fuente: std::io::Error,
    },
    #[error("{0} no es un archivo GGUF (faltan los bytes mágicos)")]
    NoEsGguf(PathBuf),
}

/// Verifica que el archivo exista y empiece con los 4 bytes magicos b"GGUF".
/// Devuelve la version del formato GGUF (u32 little-endian que sigue a los bytes magicos).
pub fn validar_gguf(ruta: &Path) -> Result<u32, ErrorCarga> {
    let lectura = |fuente| ErrorCarga::Lectura {
        ruta: ruta.to_path_buf(),
        fuente,
    };
    let archivo = std::fs::File::open(ruta).map_err(lectura)?;
    // Se leen como mucho 8 bytes: el archivo puede pesar decenas de GB.
    let mut cabecera = Vec::with_capacity(8);
    archivo
        .take(8)
        .read_to_end(&mut cabecera)
        .map_err(lectura)?;
    match cabecera.as_slice() {
        [m @ .., v0, v1, v2, v3] if m == b"GGUF" => Ok(u32::from_le_bytes([*v0, *v1, *v2, *v3])),
        _ => Err(ErrorCarga::NoEsGguf(ruta.to_path_buf())),
    }
}

/// sha256 en hexadecimal minuscula, leyendo en bloques de 1 MB (el archivo puede pesar decenas de GB).
pub fn sha256_archivo(ruta: &Path) -> Result<String, ErrorCarga> {
    let lectura = |fuente| ErrorCarga::Lectura {
        ruta: ruta.to_path_buf(),
        fuente,
    };
    let mut archivo = std::fs::File::open(ruta).map_err(lectura)?;
    let mut hash = Sha256::new();
    let mut bloque = vec![0u8; 1 << 20];
    loop {
        let n = archivo.read(&mut bloque).map_err(lectura)?;
        if n == 0 {
            break;
        }
        hash.update(&bloque[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archivo_con(bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(bytes).unwrap();
        f
    }

    #[test]
    fn gguf_valido_devuelve_la_version() {
        let f = archivo_con(&[b"GGUF".as_slice(), &3u32.to_le_bytes()].concat());
        assert_eq!(validar_gguf(f.path()).unwrap(), 3);
    }

    #[test]
    fn otros_bytes_no_son_gguf() {
        let f = archivo_con(b"no soy un gguf, para nada");
        assert!(matches!(
            validar_gguf(f.path()),
            Err(ErrorCarga::NoEsGguf(_))
        ));
    }

    #[test]
    fn ruta_inexistente_es_error_de_lectura() {
        let r = validar_gguf(Path::new("no/existe.gguf"));
        assert!(matches!(r, Err(ErrorCarga::Lectura { .. })));
    }

    #[test]
    fn menos_de_8_bytes_no_es_gguf() {
        let f = archivo_con(b"GGUF\x03");
        assert!(matches!(
            validar_gguf(f.path()),
            Err(ErrorCarga::NoEsGguf(_))
        ));
    }

    #[test]
    fn sha256_de_abc_es_el_conocido() {
        let f = archivo_con(b"abc");
        assert_eq!(
            sha256_archivo(f.path()).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_de_archivo_mayor_a_un_bloque() {
        // 1 MB + 1 byte: cruza el limite del bloque. Valor de referencia: sha256 de 1048577 ceros.
        let f = archivo_con(&vec![0u8; (1 << 20) + 1]);
        let esperado = {
            let mut h = Sha256::new();
            h.update(vec![0u8; (1 << 20) + 1]);
            format!("{:x}", h.finalize())
        };
        assert_eq!(sha256_archivo(f.path()).unwrap(), esperado);
    }
}
