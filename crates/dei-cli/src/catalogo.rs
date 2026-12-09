// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K5: modelos que la app ofrece al crear una red. PCs de 16 GB y tok/s son los estimados de la
//! spec K5 (no se miden aca). `tamano_gb` va en GB decimales (1e9, como el resto de la app): los
//! 17,3 y 59 de la spec eran GiB; medidos en `D:\dev\modelos` son 18,56 GB y 63,39 GB. El 32,8 de
//! Qwen4 no se pudo verificar (no hay archivo) y queda como en la spec.

use std::path::{Path, PathBuf};

use serde::Serialize;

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
        nota: "experimental: todavía no corre repartido en Suma (próximamente)",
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

pub fn buscar(id: &str) -> Option<&'static ModeloCatalogo> {
    CATALOGO.iter().find(|m| m.id == id)
}

impl ModeloCatalogo {
    /// Donde la app espera el GGUF entero de este modelo.
    pub fn ruta_local(&self, datos: &Path) -> PathBuf {
        datos.join("modelos").join(self.archivo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hay_un_solo_recomendado_y_esta_disponible() {
        let r: Vec<_> = CATALOGO.iter().filter(|m| m.recomendado).collect();
        assert_eq!(r.len(), 1);
        assert!(r[0].disponible);
        assert!(buscar("qwen4-35b-a3b").is_some_and(|m| !m.disponible));
        assert!(buscar("no-existe").is_none());
    }
}
