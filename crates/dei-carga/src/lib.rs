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

fn hex(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// sha256 de un bloque de memoria, en hexadecimal minuscula.
pub fn sha256_bytes(datos: &[u8]) -> String {
    hex(Sha256::new_with_prefix(datos))
}

/// sha256 de `largo` bytes desde `inicio` (T3.10). Falla si el archivo termina antes.
pub fn sha256_rango(ruta: &Path, inicio: u64, largo: u64) -> Result<String, ErrorCarga> {
    use std::io::{Seek, SeekFrom};
    let lectura = |fuente| ErrorCarga::Lectura {
        ruta: ruta.to_path_buf(),
        fuente,
    };
    let mut archivo = std::fs::File::open(ruta).map_err(lectura)?;
    archivo.seek(SeekFrom::Start(inicio)).map_err(lectura)?;
    let (mut hash, mut resta) = (Sha256::new(), largo);
    let mut bloque = vec![0u8; 1 << 20];
    while resta > 0 {
        let tope = usize::try_from(resta)
            .unwrap_or(usize::MAX)
            .min(bloque.len());
        let n = archivo.read(&mut bloque[..tope]).map_err(lectura)?;
        if n == 0 {
            return Err(lectura(std::io::ErrorKind::UnexpectedEof.into()));
        }
        hash.update(&bloque[..n]);
        resta -= n as u64;
    }
    Ok(hex(hash))
}

/// sha256 del archivo entero y de cada rango `(inicio, largo)` en una sola lectura secuencial
/// (T3.10; el disco puede ser mecanico). `rangos` va ordenado y sin solaparse. `progreso` recibe los
/// bytes leidos hasta ahora tras cada bloque de 4 MiB.
pub fn sha256_archivo_y_rangos(
    ruta: &Path,
    rangos: &[(u64, u64)],
    mut progreso: impl FnMut(u64),
) -> Result<(String, Vec<String>), ErrorCarga> {
    let lectura = |fuente| ErrorCarga::Lectura {
        ruta: ruta.to_path_buf(),
        fuente,
    };
    let invalido = |m: &str| {
        lectura(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            m.to_string(),
        ))
    };
    let mut fin_previo = 0;
    for &(inicio, largo) in rangos {
        if inicio < fin_previo {
            return Err(invalido("rangos desordenados o solapados"));
        }
        fin_previo = inicio + largo;
    }
    let mut archivo = std::fs::File::open(ruta).map_err(lectura)?;
    let (mut total, mut actual) = (Sha256::new(), Sha256::new());
    let mut salida = Vec::with_capacity(rangos.len());
    let mut bloque = vec![0u8; 4 << 20];
    let mut pos = 0u64;
    loop {
        let n = archivo.read(&mut bloque).map_err(lectura)?;
        if n == 0 {
            break;
        }
        let fin = pos + n as u64;
        total.update(&bloque[..n]);
        while let Some(&(inicio, largo)) = rangos.get(salida.len()) {
            if inicio >= fin {
                break;
            }
            let (a, b) = (inicio.max(pos), (inicio + largo).min(fin));
            if a < b {
                actual.update(&bloque[(a - pos) as usize..(b - pos) as usize]);
            }
            if inicio + largo > fin {
                break;
            }
            salida.push(hex(std::mem::replace(&mut actual, Sha256::new())));
        }
        pos = fin;
        progreso(pos);
    }
    // Rangos de largo 0 pegados al final del archivo.
    while let Some(&(inicio, largo)) = rangos.get(salida.len()) {
        if largo != 0 || inicio > pos {
            return Err(invalido("un rango llega mas alla del final del archivo"));
        }
        salida.push(hex(std::mem::replace(&mut actual, Sha256::new())));
    }
    Ok((hex(total), salida))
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

/// sha256 que `registrar_verificado` guardo para `ruta`, si el tamano y la fecha siguen iguales
/// (T3.10: un bloque cortado y verificado por tensor no tiene sha256 de referencia en el manifiesto).
pub fn sha256_recordado(ruta: &Path) -> Option<String> {
    let (sha, tam, ns) = leer_verificado(ruta)?;
    (huella(ruta).ok()? == (tam, ns)).then_some(sha)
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
    fn sha256_de_rangos_en_una_pasada_coincide_con_el_de_cada_uno() {
        // 9 MiB: cruza varios bloques de 4 MiB; rangos que los cruzan, pegados, vacios y al final.
        let datos: Vec<u8> = (0..9u32 << 20).map(|i| (i % 251) as u8).collect();
        let f = archivo_con(&datos);
        let rangos = [
            (5, 10),
            (15, 0),
            (15, 6 << 20),
            ((6 << 20) + 15, 100),
            (datos.len() as u64 - 7, 7),
        ];
        let (total, v) = sha256_archivo_y_rangos(f.path(), &rangos, |_| {}).unwrap();
        assert_eq!(total, sha256_archivo(f.path()).unwrap());
        for (&(a, l), h) in rangos.iter().zip(&v) {
            assert_eq!(h, &sha256_rango(f.path(), a, l).unwrap(), "{a}+{l}");
        }
        assert!(sha256_archivo_y_rangos(f.path(), &[(10, 5), (12, 1)], |_| {}).is_err());
        assert!(sha256_archivo_y_rangos(f.path(), &[(datos.len() as u64 - 1, 5)], |_| {}).is_err());
        assert!(sha256_rango(f.path(), datos.len() as u64 - 1, 5).is_err());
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
