// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K5: modelos que la app ofrece al crear una red. PCs de 16 GB y tok/s son los estimados de la
//! spec K5 (no se miden aca). `tamano_gb` va en GB decimales (1e9, como el resto de la app): los
//! 17,3 y 59 de la spec eran GiB; medidos en `D:\dev\modelos` son 18,56 GB y 63,39 GB. El 32,8 de
//! Qwen4 no se pudo verificar (no hay archivo) y queda como en la spec.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ModeloCatalogo {
    pub id: &'static str,
    pub nombre: &'static str,
    pub tamano_gb: f64,
    pub pcs_16gb: &'static str,
    pub tok_s: &'static str,
    pub nota: &'static str,
    pub recomendado: bool,
    /// `false`: se muestra pero todavia no se puede crear (marcado "proximamente").
    pub disponible: bool,
    /// Nombre del GGUF en `<datos>/modelos/`.
    pub archivo: &'static str,
    /// De donde bajarlo a mano (Hugging Face); vacio si es un GGUF repartido en partes.
    pub url: &'static str,
}

pub const CATALOGO: [ModeloCatalogo; 3] = [
    ModeloCatalogo {
        id: "qwen3-30b-a3b",
        nombre: "Qwen3-30B-A3B Q4_K_M",
        tamano_gb: 18.6,
        pcs_16gb: "2",
        tok_s: "5–7",
        nota: "recomendado",
        recomendado: true,
        disponible: true,
        archivo: "Qwen3-30B-A3B-Q4_K_M.gguf",
        url: "https://huggingface.co/Qwen/Qwen3-30B-A3B-GGUF/resolve/main/Qwen3-30B-A3B-Q4_K_M.gguf",
    },
    ModeloCatalogo {
        id: "qwen4-35b-a3b",
        nombre: "Qwen4-35B-A3B Q4_K_M",
        tamano_gb: 32.8,
        pcs_16gb: "3",
        tok_s: "1–2",
        nota: "experimental: todavía no corre repartido en Coadd (próximamente)",
        recomendado: false,
        disponible: false,
        archivo: "",
        url: "",
    },
    ModeloCatalogo {
        id: "gpt-oss-120b",
        nombre: "gpt-oss-120b MXFP4",
        tamano_gb: 63.4,
        pcs_16gb: "4–5",
        tok_s: "2–3",
        nota: "para redes grandes",
        recomendado: false,
        disponible: true,
        archivo: "gpt-oss-120b-mxfp4.gguf",
        url: "",
    },
];

/// K8: un modelo del catalogo, embebido o remoto (el JSON firmado trae este mismo molde).
#[derive(Debug, Clone, Serialize)]
pub struct Modelo {
    pub id: String,
    pub nombre: String,
    pub tamano_gb: f64,
    pub pcs_16gb: String,
    pub tok_s: String,
    pub nota: String,
    pub recomendado: bool,
    pub disponible: bool,
    /// Nombre del GGUF en `<datos>/modelos/`.
    pub archivo: String,
    pub url: String,
    /// Con `bytes` y `sha256` la app puede bajar el modelo y verificarlo.
    pub bytes: Option<u64>,
    pub sha256: Option<String>,
    pub licencia: String,
}

impl Modelo {
    /// Donde la app espera el GGUF entero de este modelo.
    pub fn ruta_local(&self, datos: &Path) -> PathBuf {
        datos.join("modelos").join(&self.archivo)
    }

    pub fn bajable(&self) -> bool {
        !self.url.is_empty() && self.bytes.is_some() && self.sha256.is_some()
    }
}

impl From<&ModeloCatalogo> for Modelo {
    fn from(m: &ModeloCatalogo) -> Self {
        Self {
            id: m.id.into(),
            nombre: m.nombre.into(),
            tamano_gb: m.tamano_gb,
            pcs_16gb: m.pcs_16gb.into(),
            tok_s: m.tok_s.into(),
            nota: m.nota.into(),
            recomendado: m.recomendado,
            disponible: m.disponible,
            archivo: m.archivo.into(),
            url: m.url.into(),
            bytes: None,
            sha256: None,
            licencia: String::new(),
        }
    }
}

/// Catalogo de respaldo (el que viene en el programa).
pub fn embebido() -> Vec<Modelo> {
    CATALOGO.iter().map(Modelo::from).collect()
}

/// Entrada del catalogo del JSON remoto firmado (`coadd-remoto.json`).
#[derive(Debug, Clone, Deserialize)]
pub struct ModeloRemoto {
    pub id: String,
    pub nombre: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
    pub pcs_16gb: String,
    pub toks_estimado: String,
    #[serde(default)]
    pub nota: String,
    #[serde(default)]
    pub licencia: String,
}

/// Nombre apto para un archivo en `modelos/`: sin barras, sin `..`, solo ASCII simple.
fn nombre_archivo_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 120
        && !n.starts_with('.')
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

impl ModeloRemoto {
    /// Valida la entrada (el JSON ya vino firmado, pero igual no se confia en rutas ni hashes).
    pub fn a_modelo(&self) -> Result<Modelo, String> {
        let mal = |que: &str| format!("modelo remoto '{}': {que}", self.id);
        if !nombre_archivo_valido(&self.id) {
            return Err(mal("id invalido"));
        }
        if !url_permitida(&self.url) {
            return Err(mal("la url tiene que ser https"));
        }
        if self.bytes == 0
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(mal("bytes o sha256 invalidos"));
        }
        // El nombre del archivo sale de la url (asi encuentra un GGUF ya bajado a mano).
        let ultimo = self.url.split(['?', '#']).next().unwrap_or("");
        let ultimo = ultimo.rsplit('/').next().unwrap_or("");
        let archivo = if nombre_archivo_valido(ultimo) && ultimo.ends_with(".gguf") {
            ultimo.to_string()
        } else {
            format!("{}.gguf", self.id)
        };
        Ok(Modelo {
            id: self.id.clone(),
            nombre: self.nombre.clone(),
            tamano_gb: self.bytes as f64 / 1e9,
            pcs_16gb: self.pcs_16gb.clone(),
            tok_s: self.toks_estimado.clone(),
            nota: self.nota.clone(),
            recomendado: false,
            disponible: true,
            archivo,
            url: self.url.clone(),
            bytes: Some(self.bytes),
            sha256: Some(self.sha256.to_ascii_lowercase()),
            licencia: self.licencia.clone(),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn hay_un_solo_recomendado_y_esta_disponible() {
        let r: Vec<_> = CATALOGO.iter().filter(|m| m.recomendado).collect();
        assert_eq!(r.len(), 1);
        assert!(r[0].disponible);
        assert!(
            embebido()
                .iter()
                .any(|m| m.id == "qwen4-35b-a3b" && !m.disponible)
        );
    }

    fn remoto(id: &str, url: &str, sha: &str) -> ModeloRemoto {
        ModeloRemoto {
            id: id.into(),
            nombre: "N".into(),
            url: url.into(),
            bytes: 10,
            sha256: sha.into(),
            pcs_16gb: "2".into(),
            toks_estimado: "5".into(),
            nota: String::new(),
            licencia: String::new(),
        }
    }

    #[test]
    fn modelo_remoto_se_valida() {
        let sha = "a".repeat(64);
        let m = remoto("m1", "https://h/x/M-Q4.gguf?download=1", &sha)
            .a_modelo()
            .unwrap();
        assert_eq!((m.archivo.as_str(), m.bajable()), ("M-Q4.gguf", true));
        // sin .gguf en la url: usa el id
        let m = remoto("m1", "https://h/x/descarga", &sha)
            .a_modelo()
            .unwrap();
        assert_eq!(m.archivo, "m1.gguf");
        assert!(remoto("../m", "https://h/a.gguf", &sha).a_modelo().is_err());
        assert!(remoto("m", "file:///a.gguf", &sha).a_modelo().is_err());
        assert!(remoto("m", "https://h/a.gguf", "abc").a_modelo().is_err());
        // un nombre con barras en la url no sale del directorio de modelos
        let m = remoto("m", "https://h/..%2Fa.gguf", &sha)
            .a_modelo()
            .unwrap();
        assert_eq!(m.archivo, "m.gguf");
    }
}

/// `http://` hacia esta misma PC (pruebas y servidores locales).
pub fn es_loopback(url: &str) -> bool {
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|h| {
        url.strip_prefix("http://")
            .and_then(|r| r.strip_prefix(h))
            .is_some_and(|r| r.is_empty() || r.starts_with([':', '/']))
    })
}

/// S1: las bajadas son por HTTPS; `http` solo hacia loopback.
pub fn url_permitida(url: &str) -> bool {
    url.starts_with("https://") || es_loopback(url)
}

#[cfg(test)]
mod pruebas_url {
    use super::*;

    #[test]
    fn solo_https_o_loopback() {
        assert!(url_permitida("https://huggingface.co/x.gguf"));
        assert!(url_permitida("http://127.0.0.1:8080/m.gguf"));
        assert!(url_permitida("http://localhost/m"));
        assert!(!url_permitida("http://example.com/m.gguf"));
        assert!(!url_permitida("http://127.0.0.1.malo.com/m"));
        assert!(!url_permitida("ftp://x/y"));
    }
}
