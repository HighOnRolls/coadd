// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Espacio en disco del bloque (T3.13): cuanto puede necesitar este equipo en el peor caso, cuanto
//! hay libre en la carpeta de datos y cuanto lleva bajado.

use std::path::Path;

use crate::manifiesto::Manifiesto;

/// Sin manifiesto, el peor caso es el modelo dividido por la cantidad minima de nodos: el
/// coordinador y este equipo.
pub const NODOS_MINIMOS: u64 = 2;

#[derive(Debug, PartialEq)]
pub struct Necesario {
    pub bytes: u64,
    /// `"manifiesto"` o `"estimado"`.
    pub origen: &'static str,
}

/// Bloque mas grande que puede tocarle a este equipo. Con manifiesto: el mayor de sus bloques;
/// sin manifiesto (todavia no se bajo del coordinador): `modelo_bytes / NODOS_MINIMOS`. Nunca mas
/// que el tope de RAM: el reparto no le da a un equipo mas de lo que puede sostener.
// shortcut: un manifiesto v2 admite cortes que no lista; el mayor bloque listado es la cota, revisar si aparecen repartos mas desparejos.
pub fn bloque_peor_caso(modelo_bytes: u64, man: Option<&Manifiesto>, tope_gb: f64) -> Necesario {
    let (bytes, origen) = match man.and_then(|m| m.bloques.iter().map(|b| b.bytes).max()) {
        Some(b) => (b, "manifiesto"),
        None => (modelo_bytes.div_ceil(NODOS_MINIMOS), "estimado"),
    };
    let tope = (tope_gb.max(0.0) * 1e9) as u64;
    Necesario {
        bytes: bytes.min(tope),
        origen,
    }
}

/// Bytes de los bloques ya bajados completos en `<carpeta>/bloques` (no hace falta bajarlos de nuevo).
pub fn ya_bajado(carpeta: &Path) -> u64 {
    std::fs::read_dir(carpeta.join("bloques"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| m.len()))
        .sum()
}

/// Bytes bajados del bloque en curso: la suma de los trozos de `progreso.txt` (lineas `pos,largo`)
/// de cada `*.parcial` de `<carpeta>/bloques`.
pub fn bajado_en_curso(carpeta: &Path) -> u64 {
    std::fs::read_dir(carpeta.join("bloques"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".parcial"))
        .filter_map(|e| std::fs::read_to_string(e.path().join("progreso.txt")).ok())
        .flat_map(|t| {
            t.lines()
                .filter_map(|l| l.split_once(',')?.1.trim().parse::<u64>().ok())
                .collect::<Vec<_>>()
        })
        .sum()
}

/// Bytes libres en el disco de `carpeta` (o del primer ancestro que exista). `None` si no se pudo medir.
pub fn espacio_libre(carpeta: &Path) -> Option<u64> {
    let mut ruta = carpeta;
    while !ruta.exists() {
        ruta = ruta.parent()?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let ruta = std::fs::canonicalize(ruta).ok()?;
        // La ruta canonica es `<prefijo>C:\...`: la letra de unidad es la que precede al primer `:`.
        let texto = ruta.to_string_lossy().into_owned();
        let unidad = texto[..texto.find(':')?]
            .chars()
            .last()
            .filter(char::is_ascii_alphabetic)?;
        let orden = format!("(Get-PSDrive -Name {unidad}).Free");
        let salida = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &orden])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        String::from_utf8(salida.stdout).ok()?.trim().parse().ok()
    }
    #[cfg(not(windows))]
    {
        let salida = std::process::Command::new("df")
            .args(["-Pk"])
            .arg(ruta)
            .output()
            .ok()?;
        let texto = String::from_utf8(salida.stdout).ok()?;
        let kib: u64 = texto
            .lines()
            .nth(1)?
            .split_whitespace()
            .nth(3)?
            .parse()
            .ok()?;
        Some(kib * 1024)
    }
}

/// `true` si `libre` cubre `necesario` (con `libre` desconocido no se bloquea nada).
pub fn alcanza(necesario: u64, libre: Option<u64>) -> bool {
    libre.is_none_or(|l| l >= necesario)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::manifiesto::{BloqueManifiesto, ModeloOrigen};

    fn manifiesto(tamanos: &[u64]) -> Manifiesto {
        Manifiesto {
            modelo: ModeloOrigen {
                nombre: "m.gguf".into(),
                sha256: "ab".repeat(32),
                bytes: tamanos.iter().sum(),
            },
            bloques: tamanos
                .iter()
                .enumerate()
                .map(|(i, b)| BloqueManifiesto {
                    archivo: format!("b{i}.gguf"),
                    desde: i as u32,
                    hasta: i as u32,
                    sin_cabeza: false,
                    bytes: *b,
                    sha256: "cd".repeat(32),
                })
                .collect(),
            cabecera: None,
            tensores: Vec::new(),
        }
    }

    #[test]
    fn con_manifiesto_vale_el_bloque_mas_grande() {
        let m = manifiesto(&[3_000_000_000, 7_000_000_000, 5_000_000_000]);
        let n = bloque_peor_caso(15_000_000_000, Some(&m), 16.0);
        assert_eq!(
            n,
            Necesario {
                bytes: 7_000_000_000,
                origen: "manifiesto"
            }
        );
    }

    #[test]
    fn sin_manifiesto_es_el_modelo_dividido_por_los_nodos_minimos() {
        let n = bloque_peor_caso(15_000_001, None, 16.0);
        assert_eq!(
            n,
            Necesario {
                bytes: 7_500_001,
                origen: "estimado"
            }
        );
    }

    #[test]
    fn el_tope_de_ram_acota_el_peor_caso() {
        let n = bloque_peor_caso(60_000_000_000, None, 8.0);
        assert_eq!(n.bytes, 8_000_000_000);
    }

    #[test]
    fn aviso_de_espacio_insuficiente() {
        assert!(!alcanza(7_000_000_000, Some(6_999_999_999)));
        assert!(alcanza(7_000_000_000, Some(7_000_000_000)));
        assert!(alcanza(7_000_000_000, None));
    }

    #[test]
    fn progreso_y_bloques_ya_bajados() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path().join("bloques");
        std::fs::create_dir_all(b.join("x.gguf.parcial")).unwrap();
        std::fs::write(
            b.join("x.gguf.parcial").join("progreso.txt"),
            "0,100\n100,50\nmal\n",
        )
        .unwrap();
        std::fs::write(b.join("listo.gguf"), vec![0u8; 40]).unwrap();
        assert_eq!(bajado_en_curso(d.path()), 150);
        assert_eq!(ya_bajado(d.path()), 40);
    }

    #[test]
    fn libre_de_una_carpeta_que_todavia_no_existe() {
        let d = tempfile::tempdir().unwrap();
        let l = espacio_libre(&d.path().join("no").join("existe"));
        assert!(l.is_some_and(|x| x > 0), "{l:?}");
    }
}
