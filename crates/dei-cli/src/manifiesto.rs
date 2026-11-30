// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei bloque manifiesto` (T1.11): modelo de origen y, por bloque de capas, tamano y sha256 del
//! archivo cortado. Los bloques se regeneran de forma determinista desde el GGUF (ADR 0015).
//!
//! ```toml
//! [modelo]
//! nombre = "OLMoE.gguf"
//! sha256 = "..."
//! bytes = 4000000000
//! [[bloques]]
//! archivo = "OLMoE-0-7-sc.gguf"
//! desde = 0
//! hasta = 7
//! sin_cabeza = true
//! bytes = 1000000000
//! sha256 = "..."
//! ```

use std::path::{Path, PathBuf};

use dei_ggml::cortar_bloque;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifiesto {
    pub modelo: ModeloOrigen,
    pub bloques: Vec<BloqueManifiesto>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModeloOrigen {
    pub nombre: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BloqueManifiesto {
    pub archivo: String,
    pub desde: u32,
    pub hasta: u32,
    pub sin_cabeza: bool,
    pub bytes: u64,
    pub sha256: String,
}

fn es_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Manifiesto {
    /// Lee y valida un manifiesto (lo usan las pruebas; el nodo todavia no lo consume).
    #[cfg(test)]
    pub fn desde_texto(texto: &str) -> Result<Manifiesto, String> {
        let m: Manifiesto = toml::from_str(texto).map_err(|e| e.to_string())?;
        m.validar()?;
        Ok(m)
    }

    /// Los bloques cubren capas contiguas desde 0 y todos los sha256 son validos.
    pub fn validar(&self) -> Result<(), String> {
        if !es_sha256(&self.modelo.sha256) {
            return Err("el sha256 del modelo no son 64 digitos hexadecimales".into());
        }
        if self.bloques.is_empty() {
            return Err("el manifiesto no tiene bloques".into());
        }
        let mut siguiente = 0;
        for (i, b) in self.bloques.iter().enumerate() {
            if b.desde != siguiente || b.hasta < b.desde {
                return Err(format!(
                    "el bloque {i} cubre {}..={} y se esperaba que empezara en la capa {siguiente}",
                    b.desde, b.hasta
                ));
            }
            if !es_sha256(&b.sha256) {
                return Err(format!("el sha256 del bloque {i} no es valido"));
            }
            siguiente = b.hasta + 1;
        }
        Ok(())
    }
}

/// "0-17,18-47": rangos contiguos desde la capa 0; un sufijo `s` (`0-17s`) corta ese bloque sin
/// cabeza de salida (solo para los que no son el ultimo).
pub fn parsear_cortes(texto: &str) -> Result<Vec<(u32, u32, bool)>, String> {
    let mut v = Vec::new();
    let mut siguiente = 0;
    for parte in texto.split(',') {
        let parte = parte.trim();
        let (rango, sc) = parte
            .strip_suffix('s')
            .map_or((parte, false), |r| (r, true));
        let (d, h) = rango
            .split_once('-')
            .ok_or_else(|| format!("corte {parte:?}: se esperaba desde-hasta"))?;
        let num = |t: &str| {
            t.parse::<u32>()
                .map_err(|_| format!("corte {parte:?}: {t:?} no es un numero de capa"))
        };
        let (d, h) = (num(d)?, num(h)?);
        if d != siguiente || h < d {
            return Err(format!(
                "corte {parte:?}: tenia que empezar en la capa {siguiente} y terminar en una capa >= {d}"
            ));
        }
        siguiente = h + 1;
        v.push((d, h, sc));
    }
    if v.last().is_some_and(|c| c.2) {
        return Err("el ultimo bloque no puede ser sin cabeza".into());
    }
    Ok(v)
}

/// Corta cada bloque (en `carpeta`, o en una temporal que se borra), mide tamano y sha256 y
/// escribe el manifiesto en `salida`.
pub fn generar(
    modelo: &Path,
    cortes: &str,
    salida: &Path,
    carpeta: Option<&Path>,
) -> Result<(), String> {
    let cortes = parsear_cortes(cortes)?;
    let nombre = modelo
        .file_stem()
        .map_or_else(|| "modelo".into(), |n| n.to_string_lossy().into_owned());
    let dir: PathBuf = carpeta.map_or_else(
        || std::env::temp_dir().join(format!("dei-manifiesto-{}", std::process::id())),
        Path::to_path_buf,
    );
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let sha_modelo = dei_carga::sha256_archivo(modelo).map_err(|e| e.to_string())?;
    let bytes_modelo = std::fs::metadata(modelo)
        .map_err(|e| format!("{}: {e}", modelo.display()))?
        .len();
    let mut bloques = Vec::new();
    let mut resultado = Ok(());
    let n = cortes.len();
    for (i, (desde, hasta, sin_cabeza)) in cortes.into_iter().enumerate() {
        let archivo = format!(
            "{nombre}-{desde}-{hasta}{}.gguf",
            if sin_cabeza { "-sc" } else { "" }
        );
        let ruta = dir.join(&archivo);
        let r = cortar_bloque(modelo, desde, hasta, &ruta, sin_cabeza)
            .map_err(|e| e.to_string())
            .and_then(|inf| {
                // El ultimo corte tiene que llegar a la ultima capa del modelo.
                if hasta >= inf.capas_originales
                    || (i + 1 == n && hasta + 1 != inf.capas_originales)
                {
                    return Err(format!(
                        "el corte {desde}-{hasta} no encaja con las {} capas del modelo",
                        inf.capas_originales
                    ));
                }
                let sha256 = dei_carga::sha256_archivo(&ruta).map_err(|e| e.to_string())?;
                eprintln!("{archivo}: {} bytes, {sha256}", inf.bytes_archivo);
                bloques.push(BloqueManifiesto {
                    archivo: archivo.clone(),
                    desde,
                    hasta,
                    sin_cabeza,
                    bytes: inf.bytes_archivo,
                    sha256,
                });
                Ok(())
            });
        if carpeta.is_none() {
            let _ = std::fs::remove_file(&ruta);
        }
        if r.is_err() {
            resultado = r;
            break;
        }
    }
    if carpeta.is_none() {
        let _ = std::fs::remove_dir(&dir);
    }
    resultado?;
    let m = Manifiesto {
        modelo: ModeloOrigen {
            nombre: modelo
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            sha256: sha_modelo,
            bytes: bytes_modelo,
        },
        bloques,
    };
    m.validar()?;
    let texto = toml::to_string_pretty(&m).map_err(|e| e.to_string())?;
    std::fs::write(salida, texto).map_err(|e| format!("{}: {e}", salida.display()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn cortes_validos_y_con_sufijo() {
        assert_eq!(
            parsear_cortes("0-17s, 18-47").unwrap(),
            vec![(0, 17, true), (18, 47, false)]
        );
        assert_eq!(parsear_cortes("0-0").unwrap(), vec![(0, 0, false)]);
    }

    #[test]
    fn cortes_invalidos() {
        for t in ["", "0-17,19-47", "1-5", "5-3", "a-b", "0-17s", "0_17"] {
            assert!(parsear_cortes(t).is_err(), "{t:?}");
        }
    }

    #[test]
    fn manifiesto_ida_y_vuelta_y_validacion() {
        let h = "ab".repeat(32);
        let bloque = |archivo: &str, desde, hasta, sin_cabeza| BloqueManifiesto {
            archivo: archivo.into(),
            desde,
            hasta,
            sin_cabeza,
            bytes: 5,
            sha256: h.clone(),
        };
        let m = Manifiesto {
            modelo: ModeloOrigen {
                nombre: "m.gguf".into(),
                sha256: h.clone(),
                bytes: 10,
            },
            bloques: vec![
                bloque("m-0-3-sc.gguf", 0, 3, true),
                bloque("m-4-7.gguf", 4, 7, false),
            ],
        };
        let t = toml::to_string_pretty(&m).unwrap();
        assert_eq!(Manifiesto::desde_texto(&t).unwrap(), m);
        assert!(Manifiesto::desde_texto(&t.replace("desde = 4", "desde = 5")).is_err());
        assert!(Manifiesto::desde_texto(&t.replacen(&h, "zz", 1)).is_err());
    }
}
