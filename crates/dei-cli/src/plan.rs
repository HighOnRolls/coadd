// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Plan de `dei red generar` (TOML): el GGUF entero, el primer bloque (local) y los nodos.
//!
//! ```toml
//! modelo = "OLMoE.gguf"          # GGUF entero: tokeniza y da la tabla de embedding
//! contexto_max = 2048            # opcional
//! [primer_bloque]                # capas 0..=hasta, corre en este proceso
//! ruta = "olmoe-0-7-sc.gguf"
//! hasta = 7
//! [[nodos]]                      # en orden de capas
//! multiaddr = "/ip4/127.0.0.1/tcp/4001/p2p/12D3Koo..."
//! ruta = "olmoe-8-15.gguf"       # ruta del bloque EN ese nodo
//! origen = "bloques/olmoe-8-15.gguf" # (T1.11) sin `ruta`: el nodo lo baja de aca con --bloques
//! desde = 8
//! hasta = 15
//! sha256 = "..."                 # del archivo del bloque
//! ```

use std::path::{Path, PathBuf};

use dei_red::mensajes::ModeloRef;
use dei_red::{Multiaddr, PeerId};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub modelo: PathBuf,
    #[serde(default = "contexto_por_defecto")]
    pub contexto_max: u32,
    pub primer_bloque: PrimerBloque,
    pub nodos: Vec<NodoPlan>,
}

fn contexto_por_defecto() -> u32 {
    2048
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimerBloque {
    pub ruta: PathBuf,
    pub hasta: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodoPlan {
    pub multiaddr: String,
    /// Ruta del bloque EN el nodo (fase 1). Si falta, el nodo lo baja con `--bloques` (T1.11).
    #[serde(default)]
    pub ruta: Option<String>,
    /// Archivo del bloque EN el coordinador, desde donde se lo sirve al nodo (T1.11).
    #[serde(default)]
    pub origen: Option<String>,
    pub desde: u32,
    pub hasta: u32,
    pub sha256: String,
}

impl NodoPlan {
    /// Direccion y PeerId (el `/p2p/<id>` del final de la multiaddr).
    pub fn direccion(&self) -> Result<(Multiaddr, PeerId), String> {
        let dir: Multiaddr = self
            .multiaddr
            .parse()
            .map_err(|e| format!("multiaddr invalida {:?}: {e}", self.multiaddr))?;
        let peer = dir
            .iter()
            // El ultimo /p2p/ es el nodo; en un circuito el primero es el relay (T1.10).
            .filter_map(|p| match p {
                dei_red::multiaddr::Protocol::P2p(id) => Some(id),
                _ => None,
            })
            .last()
            .ok_or_else(|| {
                format!(
                    "el nodo {:?} no trae PeerId: falta /p2p/<PeerId> al final",
                    self.multiaddr
                )
            })?;
        Ok((dir, peer))
    }

    pub fn modelo_ref(&self) -> ModeloRef {
        // Con `origen` el nombre es el del archivo que se sirve; si no, el de `ruta`.
        let base = self.origen.as_ref().or(self.ruta.as_ref());
        ModeloRef {
            id: base.map_or_else(String::new, |b| {
                Path::new(b)
                    .file_name()
                    .map_or_else(|| b.clone(), |n| n.to_string_lossy().into_owned())
            }),
            sha256: self.sha256.clone(),
        }
    }
}

impl Plan {
    pub fn leer(ruta: &Path) -> Result<Plan, String> {
        let texto = std::fs::read_to_string(ruta)
            .map_err(|e| format!("no se pudo leer el plan {}: {e}", ruta.display()))?;
        Self::desde_texto(&texto).map_err(|e| format!("plan {}: {e}", ruta.display()))
    }

    pub fn desde_texto(texto: &str) -> Result<Plan, String> {
        let plan: Plan = toml::from_str(texto).map_err(|e| e.to_string())?;
        plan.validar()?;
        Ok(plan)
    }

    fn validar(&self) -> Result<(), String> {
        if self.nodos.is_empty() {
            return Err("el plan no tiene nodos".into());
        }
        let mut siguiente_capa = self.primer_bloque.hasta + 1;
        for (i, n) in self.nodos.iter().enumerate() {
            n.direccion()?;
            if n.ruta.is_none() && n.origen.is_none() {
                return Err(format!("el nodo {i} necesita `ruta` o `origen`"));
            }
            if n.desde != siguiente_capa || n.hasta < n.desde {
                return Err(format!(
                    "el nodo {i} cubre {}..={} y se esperaba que empezara en la capa {siguiente_capa}",
                    n.desde, n.hasta
                ));
            }
            let hex = n.sha256.len() == 64 && n.sha256.bytes().all(|b| b.is_ascii_hexdigit());
            if !hex {
                return Err(format!(
                    "el sha256 del nodo {i} no son 64 digitos hexadecimales: {:?}",
                    n.sha256
                ));
            }
            siguiente_capa = n.hasta + 1;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const PEER: &str = "12D3KooWDpJ7As7BWAwRMfu1VU2WCqNjvq387JEYKDBj4kx6nXTN";

    fn plan(nodo: &str) -> String {
        format!(
            "modelo = \"m.gguf\"\n[primer_bloque]\nruta = \"a.gguf\"\nhasta = 7\n[[nodos]]\n{nodo}"
        )
    }

    fn nodo(dir: &str, sha: &str) -> String {
        format!(
            "multiaddr = \"{dir}\"\nruta = \"b.gguf\"\ndesde = 8\nhasta = 15\nsha256 = \"{sha}\"\n"
        )
    }

    #[test]
    fn plan_valido() {
        let sha = "ab".repeat(32);
        let p = Plan::desde_texto(&plan(&nodo(
            &format!("/ip4/127.0.0.1/tcp/4001/p2p/{PEER}"),
            &sha,
        )))
        .unwrap();
        assert_eq!(p.contexto_max, 2048);
        let (dir, peer) = p.nodos[0].direccion().unwrap();
        assert_eq!(peer.to_string(), PEER);
        assert!(dir.to_string().starts_with("/ip4/127.0.0.1/tcp/4001"));
        assert_eq!(p.nodos[0].modelo_ref().id, "b.gguf");
    }

    #[test]
    fn nodo_sin_peer_id_da_error_claro() {
        let e = Plan::desde_texto(&plan(&nodo("/ip4/127.0.0.1/tcp/4001", &"ab".repeat(32))))
            .unwrap_err();
        assert!(e.contains("no trae PeerId"), "{e}");
    }

    #[test]
    fn sha256_mal_formado_o_capas_salteadas_dan_error() {
        let dir = format!("/ip4/127.0.0.1/tcp/4001/p2p/{PEER}");
        let e = Plan::desde_texto(&plan(&nodo(&dir, "123"))).unwrap_err();
        assert!(e.contains("sha256"), "{e}");
        let salteado = nodo(&dir, &"ab".repeat(32)).replace("desde = 8", "desde = 9");
        let e = Plan::desde_texto(&plan(&salteado)).unwrap_err();
        assert!(e.contains("capa 8"), "{e}");
    }
}
