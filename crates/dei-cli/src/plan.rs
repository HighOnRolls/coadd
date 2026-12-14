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
//!
//! [[respaldos]]                  # (T2.1) opcional: reparto a usar si cae algun nodo
//! nombre = "sin-b"               # unico; sin `modelo` propio (usa el del plan)
//! [respaldos.primer_bloque]
//! ruta = "olmoe-0-11-sc.gguf"
//! hasta = 11
//! [[respaldos.nodos]]            # solo pares del plan principal; mismas reglas que `nodos`
//! multiaddr = "/ip4/127.0.0.1/tcp/4001/p2p/12D3Koo..."
//! ruta = "olmoe-12-15.gguf"
//! desde = 12
//! hasta = 15
//! sha256 = "..."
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
    #[serde(default)]
    pub nodos: Vec<NodoPlan>,
    /// Repartos de respaldo, en orden de preferencia (T2.1).
    #[serde(default)]
    pub respaldos: Vec<Respaldo>,
    /// R3: el modelo entero corre en este equipo (`primer_bloque.ruta` es el GGUF completo): sin nodos.
    #[serde(default)]
    pub solo: bool,
}

/// Un plan completo con menos nodos que el principal (T2.1).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Respaldo {
    pub nombre: String,
    pub primer_bloque: PrimerBloque,
    pub nodos: Vec<NodoPlan>,
}

impl Respaldo {
    /// PeerIds de los nodos del respaldo (ya validados al cargar el plan).
    fn peers(&self) -> Vec<PeerId> {
        self.nodos
            .iter()
            .filter_map(|n| n.direccion().ok().map(|(_, p)| p))
            .collect()
    }
}

/// Primer respaldo cuyos nodos estan todos vivos (T2.1; lo usa `respaldo.rs`, T2.4).
pub fn respaldo_para<'a>(plan: &'a Plan, vivos: &[PeerId]) -> Option<&'a Respaldo> {
    plan.respaldos
        .iter()
        .find(|r| r.peers().iter().all(|p| vivos.contains(p)))
}

pub(crate) fn contexto_por_defecto() -> u32 {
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
    /// Otras direcciones del mismo nodo (por otros relays, T3.19), en orden de preferencia.
    #[serde(default)]
    pub alternativas: Vec<String>,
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

    /// `multiaddr` y despues las `alternativas`; todas tienen que terminar en el mismo PeerId.
    pub fn direcciones(&self) -> Result<Vec<Multiaddr>, String> {
        let (primera, peer) = self.direccion()?;
        let mut v = vec![primera];
        for t in &self.alternativas {
            let alt = NodoPlan {
                multiaddr: t.clone(),
                alternativas: Vec::new(),
                ruta: None,
                origen: None,
                desde: 0,
                hasta: 0,
                sha256: String::new(),
            };
            let (dir, p) = alt.direccion()?;
            if p != peer {
                return Err(format!(
                    "la alternativa {t:?} es de otro nodo ({p}) que {:?} ({peer})",
                    self.multiaddr
                ));
            }
            v.push(dir);
        }
        Ok(v)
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

    pub(crate) fn validar(&self) -> Result<(), String> {
        if self.solo {
            if !self.nodos.is_empty() || !self.respaldos.is_empty() {
                return Err("un plan `solo` no lleva nodos ni respaldos".into());
            }
            return Ok(());
        }
        validar_reparto(&self.primer_bloque, &self.nodos, "plan")?;
        let ultima = self.nodos.last().map_or(0, |n| n.hasta);
        let peers: Vec<PeerId> = self
            .nodos
            .iter()
            .filter_map(|n| n.direccion().ok().map(|(_, p)| p))
            .collect();
        let mut vistos: Vec<&str> = Vec::new();
        for r in &self.respaldos {
            let donde = format!("respaldo {:?}", r.nombre);
            if vistos.contains(&r.nombre.as_str()) {
                return Err(format!("nombre de respaldo repetido: {:?}", r.nombre));
            }
            vistos.push(&r.nombre);
            validar_reparto(&r.primer_bloque, &r.nodos, &donde)?;
            if r.nodos.last().map(|n| n.hasta) != Some(ultima) {
                return Err(format!(
                    "el {donde} no termina en la capa {ultima}, la ultima del plan: no cubre todas las capas"
                ));
            }
            for n in &r.nodos {
                let (_, p) = n.direccion()?;
                if !peers.contains(&p) {
                    return Err(format!(
                        "el {donde} usa el nodo {p}, que no esta en el plan principal: un respaldo no puede sumar nodos"
                    ));
                }
            }
            if r.nodos.len() >= self.nodos.len() {
                return Err(format!(
                    "el {donde} tiene {} nodos y el plan principal {}: debe tener al menos uno menos",
                    r.nodos.len(),
                    self.nodos.len()
                ));
            }
        }
        Ok(())
    }
}

/// Capas contiguas desde la siguiente al primer bloque; direccion, ruta/origen y sha256 validos.
fn validar_reparto(primer: &PrimerBloque, nodos: &[NodoPlan], donde: &str) -> Result<(), String> {
    if nodos.is_empty() {
        return Err(format!("el {donde} no tiene nodos"));
    }
    let mut siguiente_capa = primer.hasta + 1;
    for (i, n) in nodos.iter().enumerate() {
        n.direcciones()?;
        if n.ruta.is_none() && n.origen.is_none() {
            return Err(format!(
                "el nodo {i} del {donde} necesita `ruta` o `origen`"
            ));
        }
        if n.desde != siguiente_capa || n.hasta < n.desde {
            return Err(format!(
                "el nodo {i} del {donde} cubre {}..={} y se esperaba que empezara en la capa {siguiente_capa}",
                n.desde, n.hasta
            ));
        }
        let hex = n.sha256.len() == 64 && n.sha256.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex {
            return Err(format!(
                "el sha256 del nodo {i} del {donde} no son 64 digitos hexadecimales: {:?}",
                n.sha256
            ));
        }
        siguiente_capa = n.hasta + 1;
    }
    Ok(())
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
    fn alternativas_del_nodo_van_despues_y_son_del_mismo_peer() {
        let sha = "ab".repeat(32);
        let rel = |n: u16| format!("/ip4/127.0.0.1/tcp/{n}/p2p/{PEER}");
        let con = |alt: &str| {
            plan(&format!(
                "{}alternativas = [{alt}]
",
                nodo(&format!("{}/p2p-circuit/p2p/{PEER}", rel(1)), &sha)
            ))
        };
        // Sin `alternativas` (planes viejos) queda solo la primera.
        let sola = Plan::desde_texto(&plan(&nodo(&rel(1), &sha))).unwrap();
        assert_eq!(sola.nodos[0].direcciones().unwrap().len(), 1);
        let p = Plan::desde_texto(&con(&format!("\"{}/p2p-circuit/p2p/{PEER}\"", rel(2)))).unwrap();
        let d = p.nodos[0].direcciones().unwrap();
        assert_eq!(d.len(), 2);
        assert!(d[1].to_string().starts_with("/ip4/127.0.0.1/tcp/2/"));
        // Una alternativa de otro nodo, o sin PeerId, es un error del plan.
        let otro = dei_red::PeerId::random();
        let e =
            Plan::desde_texto(&con(&format!("\"/ip4/127.0.0.1/tcp/2/p2p/{otro}\""))).unwrap_err();
        assert!(e.contains("otro nodo"), "{e}");
        assert!(Plan::desde_texto(&con("\"/ip4/127.0.0.1/tcp/2\"")).is_err());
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

    fn nodo_t(peer: &PeerId, d: u32, h: u32) -> String {
        format!(
            "multiaddr = \"/ip4/127.0.0.1/tcp/4001/p2p/{peer}\"\nruta = \"x.gguf\"\ndesde = {d}\nhasta = {h}\nsha256 = \"{}\"\n",
            "ab".repeat(32)
        )
    }

    fn resp(nombre: &str, hasta: u32, nodos: &[(&PeerId, u32, u32)]) -> String {
        let mut t = format!(
            "[[respaldos]]\nnombre = \"{nombre}\"\n[respaldos.primer_bloque]\nruta = \"p.gguf\"\nhasta = {hasta}\n"
        );
        for (p, d, h) in nodos {
            t += &format!("[[respaldos.nodos]]\n{}", nodo_t(p, *d, *h));
        }
        t
    }

    // Principal: primer bloque 0..=7, A 8..=15, B 16..=23; los respaldos van al final.
    fn tres(a: &PeerId, b: &PeerId, respaldos: &str) -> String {
        format!(
            "modelo = \"m.gguf\"\n[primer_bloque]\nruta = \"a.gguf\"\nhasta = 7\n[[nodos]]\n{}[[nodos]]\n{}{respaldos}",
            nodo_t(a, 8, 15),
            nodo_t(b, 16, 23)
        )
    }

    #[test]
    fn tres_nodos_con_dos_respaldos_cargan_y_respaldo_para_elige() {
        let (a, b) = (PeerId::random(), PeerId::random());
        let txt = tres(
            &a,
            &b,
            &format!(
                "{}{}",
                resp("sin-b", 7, &[(&a, 8, 23)]),
                resp("sin-a", 15, &[(&b, 16, 23)])
            ),
        );
        let p = Plan::desde_texto(&txt).unwrap();
        assert_eq!(p.respaldos.len(), 2);
        let nom = |v: &[PeerId]| respaldo_para(&p, v).map(|r| r.nombre.clone());
        assert_eq!(nom(&[a, b]), Some("sin-b".into()));
        assert_eq!(nom(&[a]), Some("sin-b".into()));
        assert_eq!(nom(&[b]), Some("sin-a".into()));
        assert_eq!(nom(&[]), None);
    }

    #[test]
    fn respaldo_con_hueco_o_sin_cubrir_todo_da_error() {
        let (a, b) = (PeerId::random(), PeerId::random());
        let e = Plan::desde_texto(&tres(&a, &b, &resp("r", 7, &[(&a, 9, 23)]))).unwrap_err();
        assert!(e.contains("respaldo \"r\"") && e.contains("capa 8"), "{e}");
        let e = Plan::desde_texto(&tres(&a, &b, &resp("r", 7, &[(&a, 8, 20)]))).unwrap_err();
        assert!(e.contains("no cubre todas las capas"), "{e}");
    }

    #[test]
    fn respaldo_con_nodo_nuevo_da_error() {
        let (a, b, otro) = (PeerId::random(), PeerId::random(), PeerId::random());
        let e = Plan::desde_texto(&tres(&a, &b, &resp("r", 7, &[(&otro, 8, 23)]))).unwrap_err();
        assert!(e.contains("no puede sumar nodos"), "{e}");
    }

    #[test]
    fn respaldo_sin_un_nodo_menos_da_error() {
        let (a, b) = (PeerId::random(), PeerId::random());
        let r = resp("r", 7, &[(&a, 8, 15), (&b, 16, 23)]);
        let e = Plan::desde_texto(&tres(&a, &b, &r)).unwrap_err();
        assert!(e.contains("al menos uno menos"), "{e}");
    }

    #[test]
    fn nombres_de_respaldo_repetidos_dan_error() {
        let (a, b) = (PeerId::random(), PeerId::random());
        let r = format!(
            "{}{}",
            resp("r", 7, &[(&a, 8, 23)]),
            resp("r", 15, &[(&b, 16, 23)])
        );
        let e = Plan::desde_texto(&tres(&a, &b, &r)).unwrap_err();
        assert!(e.contains("repetido"), "{e}");
    }

    #[test]
    fn planes_viejos_commiteados_cargan() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reportes");
        for f in [
            "T1.35-crudos/A/plan-q6.toml",
            "T1.35-crudos/B/plan-g.toml",
            "T1.36-crudos/plan-g.toml",
        ] {
            let p = Plan::leer(&raiz.join(f)).unwrap();
            assert!(p.respaldos.is_empty(), "{f}");
        }
    }
}
