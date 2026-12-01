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

/// Como se verifico un archivo (T2.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verificacion {
    /// Coincidian sha256, tamano y fecha guardados en `<archivo>.verificado`: no se releyo.
    Recordada,
    /// Se leyo entero; segundos que tardo.
    Leida(f64),
}

fn ruta_verificado(ruta: &Path) -> PathBuf {
    let mut o = ruta.as_os_str().to_owned();
    o.push(".verificado");
    PathBuf::from(o)
}

/// (tamano en bytes, fecha de modificacion en ns desde la epoca Unix).
fn huella(ruta: &Path) -> Result<(u64, u128), ErrorCarga> {
    let m = std::fs::metadata(ruta).map_err(|fuente| ErrorCarga::Lectura {
        ruta: ruta.to_path_buf(),
        fuente,
    })?;
    let ns = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Ok((m.len(), ns))
}

/// Guarda `<ruta>.verificado` (sha256, tamano, fecha) para no releer el archivo en el proximo arranque.
/// Es una optimizacion: si no se puede escribir, se ignora.
pub fn registrar_verificado(ruta: &Path, sha256: &str) {
    if let Ok((tam, ns)) = huella(ruta) {
        let texto = format!(
            "sha256={}\ntamano={tam}\nmtime_ns={ns}\n",
            sha256.to_lowercase()
        );
        let _ = std::fs::write(ruta_verificado(ruta), texto);
    }
}

fn leer_verificado(ruta: &Path) -> Option<(String, u64, u128)> {
    let texto = std::fs::read_to_string(ruta_verificado(ruta)).ok()?;
    let campo = |k: &str| {
        texto
            .lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
    };
    Some((
        campo("sha256")?.to_string(),
        campo("tamano")?.parse().ok()?,
        campo("mtime_ns")?.parse().ok()?,
    ))
}

/// Verifica que `ruta` tenga el sha256 `esperado`. Devuelve el sha256 real (o el esperado si
/// se recordo) y como se verifico. Si `siempre` es falso y `<ruta>.verificado` coincide con
/// el sha256 pedido, el tamano y la fecha, no relee el archivo. Si la lectura entera da el
/// sha256 esperado, reescribe el `.verificado`.
pub fn verificar_sha256(
    ruta: &Path,
    esperado: &str,
    siempre: bool,
) -> Result<(String, Verificacion), ErrorCarga> {
    if !siempre
        && let Some((sha, tam, ns)) = leer_verificado(ruta)
        && sha.eq_ignore_ascii_case(esperado)
        && huella(ruta)? == (tam, ns)
    {
        return Ok((sha, Verificacion::Recordada));
    }
    let t = std::time::Instant::now();
    let real = sha256_archivo(ruta)?;
    if real.eq_ignore_ascii_case(esperado) {
        registrar_verificado(ruta, &real);
    }
    Ok((real, Verificacion::Leida(t.elapsed().as_secs_f64())))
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

    #[test]
    fn verificacion_recordada() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("b.gguf");
        std::fs::write(&r, b"contenido").unwrap();
        let sha = sha256_archivo(&r).unwrap();
        let fecha = std::fs::metadata(&r).unwrap().modified().unwrap();
        let tocar = |f: std::time::SystemTime| {
            std::fs::File::options()
                .write(true)
                .open(&r)
                .unwrap()
                .set_modified(f)
                .unwrap();
        };
        // Primera vez: se lee entero y queda el .verificado.
        let (_, v) = verificar_sha256(&r, &sha, false).unwrap();
        assert!(matches!(v, Verificacion::Leida(_)));
        assert!(d.path().join("b.gguf.verificado").exists());
        // Contenido cambiado sin cambiar tamano ni fecha: si se recuerda, no se releyo.
        std::fs::write(&r, b"CONTENIDO").unwrap();
        tocar(fecha);
        let (_, v) = verificar_sha256(&r, &sha.to_uppercase(), false).unwrap();
        assert_eq!(v, Verificacion::Recordada);
        // --verificar-siempre: lee entero y ve que cambio.
        let (real, v) = verificar_sha256(&r, &sha, true).unwrap();
        assert!(matches!(v, Verificacion::Leida(_)));
        assert_ne!(real, sha);
        // sha pedido distinto al guardado: lee entero.
        let (_, v) = verificar_sha256(&r, &"0".repeat(64), false).unwrap();
        assert!(matches!(v, Verificacion::Leida(_)));
        // Fecha distinta: lee entero.
        tocar(fecha + std::time::Duration::from_secs(5));
        let (_, v) = verificar_sha256(&r, &sha, false).unwrap();
        assert!(matches!(v, Verificacion::Leida(_)));
    }

    #[test]
    fn verificacion_recordada_cache_rota_y_tamano_distinto() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("b.gguf");
        std::fs::write(&r, b"contenido").unwrap();
        let sha = sha256_archivo(&r).unwrap();
        registrar_verificado(&r, &sha);
        assert_eq!(
            verificar_sha256(&r, &sha, false).unwrap().1,
            Verificacion::Recordada
        );
        std::fs::write(d.path().join("b.gguf.verificado"), "basura").unwrap();
        assert!(matches!(
            verificar_sha256(&r, &sha, false).unwrap().1,
            Verificacion::Leida(_)
        ));
        // Lo reescribio: vuelve a recordarse.
        assert_eq!(
            verificar_sha256(&r, &sha, false).unwrap().1,
            Verificacion::Recordada
        );
        std::fs::write(&r, b"contenido mas largo").unwrap();
        let sha2 = sha256_archivo(&r).unwrap();
        assert!(matches!(
            verificar_sha256(&r, &sha2, false).unwrap().1,
            Verificacion::Leida(_)
        ));
    }

    /// Medicion T2.2: `DEI_MODELO_PRUEBA=<bloque> cargo test -p dei-carga medir_verificacion -- --ignored --nocapture`.
    /// Deja un `.verificado` al lado del bloque; no toca el bloque.
    #[test]
    #[ignore = "necesita un bloque real en DEI_MODELO_PRUEBA"]
    fn medir_verificacion_recordada() {
        let r = PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").unwrap());
        let t = std::time::Instant::now();
        let (sha, v) = verificar_sha256(&r, "", true).unwrap();
        println!(
            "primero: {v:?} en {:.3} s, sha256 {sha}",
            t.elapsed().as_secs_f64()
        );
        registrar_verificado(&r, &sha);
        let t = std::time::Instant::now();
        let (_, v) = verificar_sha256(&r, &sha, false).unwrap();
        println!("segundo: {v:?} en {:.6} s", t.elapsed().as_secs_f64());
        assert_eq!(v, Verificacion::Recordada);
    }
}
