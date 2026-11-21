// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Raiz del repo y carpetas de salida: los comandos no dependen del directorio actual.

use std::fs;
use std::path::{Path, PathBuf};

use crate::bench::nombre_equipo;

/// `true` si el texto de un Cargo.toml declara un workspace (tabla `[workspace]`).
fn es_raiz_workspace(cargo_toml: &str) -> bool {
    cargo_toml.lines().any(|l| l.trim() == "[workspace]")
}

/// Sube desde `inicio` hasta el primer directorio cuyo Cargo.toml tiene `[workspace]`.
fn raiz_desde(inicio: &Path) -> Option<PathBuf> {
    inicio.ancestors().find_map(|dir| {
        let texto = fs::read_to_string(dir.join("Cargo.toml")).ok()?;
        es_raiz_workspace(&texto).then(|| dir.to_path_buf())
    })
}

/// Raiz del repo, buscada desde el directorio actual.
pub fn raiz_repo() -> Result<PathBuf, String> {
    let actual = std::env::current_dir().map_err(|e| format!("directorio actual: {e}"))?;
    raiz_desde(&actual).ok_or_else(|| {
        format!(
            "no se encontro la raiz del repo (un Cargo.toml con [workspace]) subiendo desde {}; \
             pasar la carpeta con --docs / --salida / --trazas",
            actual.display()
        )
    })
}

/// Carpeta de los resumenes que se commitean: la forzada, o `<raiz>/docs/benchmarks`.
pub fn carpeta_docs(forzada: Option<&Path>) -> Result<PathBuf, String> {
    let carpeta = match forzada {
        Some(c) => c.to_path_buf(),
        None => raiz_repo()?.join("docs").join("benchmarks"),
    };
    if carpeta.is_dir() {
        Ok(carpeta)
    } else {
        Err(format!("no existe la carpeta {}", carpeta.display()))
    }
}

/// Carpeta de las trazas: la forzada, o `<raiz>/trazas`. No se exige que exista.
pub fn carpeta_trazas(forzada: Option<&Path>) -> Result<PathBuf, String> {
    match forzada {
        Some(c) => Ok(c.to_path_buf()),
        None => Ok(raiz_repo()?.join("trazas")),
    }
}

/// Nombre del equipo para nombres de archivo; "desconocido" si el entorno no lo da.
pub fn equipo() -> String {
    let nombre = nombre_equipo();
    if nombre.is_empty() {
        "desconocido".to_string()
    } else {
        nombre
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_la_tabla_workspace() {
        assert!(es_raiz_workspace("[workspace]\nmembers = [\"crates/*\"]\n"));
        assert!(es_raiz_workspace(
            "[package]\nname = \"x\"\n\n  [workspace]  \n"
        ));
        assert!(!es_raiz_workspace("[package]\nname = \"x\"\n"));
        assert!(!es_raiz_workspace("# [workspace] comentado\n[package]\n"));
        assert!(!es_raiz_workspace("[workspace.package]\nversion = \"1\"\n"));
    }

    #[test]
    fn encuentra_la_raiz_desde_un_subdirectorio() {
        // CARGO_MANIFEST_DIR es crates/dei-cli: la raiz esta dos niveles arriba.
        let desde = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let raiz = raiz_desde(&desde).unwrap();
        assert!(raiz.join("crates").join("dei-cli").is_dir());
    }

    #[test]
    fn carpeta_forzada_que_no_existe_da_error_claro() {
        let e = carpeta_docs(Some(Path::new("no/existe/de/verdad"))).unwrap_err();
        assert!(e.contains("no existe la carpeta"));
    }
}
