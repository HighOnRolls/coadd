// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Perfiles de modelo (T0.8b): `sim/modelos/*.toml` apuntan a un `config.json` de Hugging Face
//! guardado en `sim/modelos/fuentes/` (con URL y sha256). Cada campo se lee de ese JSON; lo que
//! falta queda `null` con el motivo. De los campos sale el conteo de parametros por capa.
//!
//! # Formula de parametros (por capa, sin sesgos ni normas salvo 2 normas de `hidden`)
//!
//! * Atencion GQA: `d*H*hd` (q) + `2*d*Hkv*hd` (k, v) + `H*hd*d` (o).
//! * Atencion MLA (DeepSeek, APROXIMADA): `d*q_lora + q_lora*H*(nope+rope) + d*(kv_lora+rope) +
//!   kv_lora*H*(nope+v) + H*v*d`. Los parametros son los de las matrices; los bytes que lee
//!   llama.cpp con la MLA absorbida pueden diferir.
//! * Router: `d*E`. Expertos: `E * 3*d*f`. Compartidos: `n_sh * 3*d*f`.
//! * Capa densa: `3*d*intermediate_size` en lugar de router, expertos y compartidos.
//! * Salida: `V*d` (nada si `tie_word_embeddings`); embedding: `V*d`.
//! * Sin la capa de prediccion multi-token (`num_nextn_predict_layers`): no se usa al inferir.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::gguf::{CapaCosto, Costos, Parte};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerfilToml {
    pub nombre: String,
    /// Ruta del `config.json`, relativa a la carpeta del TOML.
    pub fuente: String,
    pub url: String,
    pub sha256: String,
    /// "gqa" o "mla" (decision de modelado, no un dato del config.json).
    pub atencion: String,
    pub nota: Option<String>,
}

/// Un campo leido del `config.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Campo {
    pub valor: Option<f64>,
    pub clave_hf: String,
    /// "config.json", "derivado" o "supuesto".
    pub origen: String,
    pub motivo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Perfil {
    pub nombre: String,
    pub fuente: String,
    pub url: String,
    pub sha256: String,
    pub atencion_mla: bool,
    pub nota: Option<String>,
    pub capas: u32,
    pub hidden: u32,
    pub vocab: u32,
    pub heads: u32,
    pub kv_heads: u32,
    pub head_dim: u32,
    pub expertos: u32,
    pub usados: u32,
    pub moe_inter: u32,
    pub dense_inter: u32,
    pub compartidos: u32,
    pub densas: u32,
    pub tied: bool,
    pub mla: Option<Mla>,
    pub campos: BTreeMap<String, Campo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Mla {
    pub q_lora: u32,
    pub kv_lora: u32,
    pub nope: u32,
    pub rope: u32,
    pub v_dim: u32,
}

pub fn leer_toml(ruta: &Path) -> Result<PerfilToml, String> {
    let t = std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    toml::from_str(&t).map_err(|e| format!("{}: {e}", ruta.display()))
}

/// Lee el perfil: verifica el sha256 de la fuente y saca cada campo del JSON.
pub fn cargar(ruta_toml: &Path) -> Result<Perfil, String> {
    let t = leer_toml(ruta_toml)?;
    let carpeta = ruta_toml.parent().unwrap_or_else(|| Path::new("."));
    let ruta_json = carpeta.join(&t.fuente);
    let sha = dei_carga::sha256_archivo(&ruta_json)
        .map_err(|e| format!("{}: {e}", ruta_json.display()))?;
    if sha != t.sha256 {
        return Err(format!(
            "{}: el sha256 de {} es {sha} y el perfil dice {}",
            t.nombre,
            ruta_json.display(),
            t.sha256
        ));
    }
    let texto = std::fs::read_to_string(&ruta_json).map_err(|e| e.to_string())?;
    let json: serde_json::Value =
        serde_json::from_str(&texto).map_err(|e| format!("{}: {e}", ruta_json.display()))?;
    desde_json(&t, &json)
}

pub fn desde_json(t: &PerfilToml, json: &serde_json::Value) -> Result<Perfil, String> {
    let mut campos = BTreeMap::new();
    let mut tomar = |nombre: &str, clave: &str| -> Option<f64> {
        let v = json.get(clave).and_then(serde_json::Value::as_f64);
        campos.insert(
            nombre.to_string(),
            Campo {
                valor: v,
                clave_hf: clave.to_string(),
                origen: "config.json".to_string(),
                motivo: v
                    .is_none()
                    .then(|| format!("`{clave}` no esta en el config.json")),
            },
        );
        v
    };
    let hidden = tomar("hidden", "hidden_size");
    let capas = tomar("capas", "num_hidden_layers");
    let vocab = tomar("vocab", "vocab_size");
    let heads = tomar("heads", "num_attention_heads");
    let kv_heads = tomar("kv_heads", "num_key_value_heads");
    let head_dim = tomar("head_dim", "head_dim");
    let e1 = tomar("expertos", "num_experts");
    let e2 = tomar("expertos_n_routed", "n_routed_experts");
    let usados = tomar("usados", "num_experts_per_tok");
    let moe_inter = tomar("moe_inter", "moe_intermediate_size");
    let dense_inter = tomar("dense_inter", "intermediate_size");
    let compartidos = tomar("compartidos", "n_shared_experts");
    let first_dense = tomar("densas_iniciales", "first_k_dense_replace");
    let q_lora = tomar("q_lora", "q_lora_rank");
    let kv_lora = tomar("kv_lora", "kv_lora_rank");
    let nope = tomar("qk_nope", "qk_nope_head_dim");
    let rope = tomar("qk_rope", "qk_rope_head_dim");
    let v_dim = tomar("v_head", "v_head_dim");
    let falta = |v: Option<f64>, que: &str| {
        v.ok_or_else(|| format!("{}: falta `{que}` en el config.json", t.nombre))
    };
    let hidden = falta(hidden, "hidden_size")?;
    let heads = falta(heads, "num_attention_heads")?;
    let expertos = falta(e1.or(e2), "num_experts / n_routed_experts")?;
    // Derivados y supuestos, marcados.
    let mut marca = |nombre: &str, clave: &str, valor: f64, origen: &str, motivo: &str| {
        campos.insert(
            nombre.to_string(),
            Campo {
                valor: Some(valor),
                clave_hf: clave.to_string(),
                origen: origen.to_string(),
                motivo: Some(motivo.to_string()),
            },
        );
        valor
    };
    let head_dim = match head_dim {
        Some(h) => h,
        None => marca(
            "head_dim",
            "head_dim",
            hidden / heads,
            "derivado",
            "hidden_size / num_attention_heads (head_dim no esta en el config.json)",
        ),
    };
    let kv_heads = match kv_heads {
        Some(h) => h,
        None => marca(
            "kv_heads",
            "num_key_value_heads",
            heads,
            "supuesto",
            "no esta en el config.json: se supone igual a num_attention_heads",
        ),
    };
    let compartidos = match compartidos {
        Some(c) => c,
        None => marca(
            "compartidos",
            "n_shared_experts",
            0.0,
            "supuesto",
            "n_shared_experts no esta en el config.json: se supone 0",
        ),
    };
    let densas = match first_dense {
        Some(d) => d,
        None => {
            let n = json
                .get("mlp_only_layers")
                .and_then(serde_json::Value::as_array)
                .map(|a| a.len() as f64);
            marca(
                "densas_iniciales",
                "first_k_dense_replace / mlp_only_layers",
                n.unwrap_or(0.0),
                if n.is_some() { "derivado" } else { "supuesto" },
                if n.is_some() {
                    "cantidad de elementos de mlp_only_layers (first_k_dense_replace no esta)"
                } else {
                    "ni first_k_dense_replace ni mlp_only_layers estan en el config.json: se supone 0"
                },
            )
        }
    };
    let tied = json
        .get("tie_word_embeddings")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let mla = if t.atencion == "mla" {
        Some(Mla {
            q_lora: falta(q_lora, "q_lora_rank")? as u32,
            kv_lora: falta(kv_lora, "kv_lora_rank")? as u32,
            nope: falta(nope, "qk_nope_head_dim")? as u32,
            rope: falta(rope, "qk_rope_head_dim")? as u32,
            v_dim: falta(v_dim, "v_head_dim")? as u32,
        })
    } else if t.atencion == "gqa" {
        None
    } else {
        return Err(format!(
            "{}: atencion `{}` desconocida (gqa o mla)",
            t.nombre, t.atencion
        ));
    };
    let entero =
        |v: Option<f64>, que: &str| -> Result<u32, String> { falta(v, que).map(|x| x as u32) };
    Ok(Perfil {
        nombre: t.nombre.clone(),
        fuente: t.fuente.clone(),
        url: t.url.clone(),
        sha256: t.sha256.clone(),
        atencion_mla: mla.is_some(),
        nota: t.nota.clone(),
        capas: entero(capas, "num_hidden_layers")?,
        hidden: hidden as u32,
        vocab: entero(vocab, "vocab_size")?,
        heads: heads as u32,
        kv_heads: kv_heads as u32,
        head_dim: head_dim as u32,
        expertos: expertos as u32,
        usados: entero(usados, "num_experts_per_tok")?,
        moe_inter: entero(moe_inter, "moe_intermediate_size")
            .or_else(|_| entero(dense_inter, "intermediate_size"))?,
        dense_inter: dense_inter.unwrap_or(0.0) as u32,
        compartidos: compartidos as u32,
        densas: densas as u32,
        tied,
        mla,
        campos,
    })
}

impl Perfil {
    fn params_atencion(&self) -> f64 {
        let d = f64::from(self.hidden);
        let h = f64::from(self.heads);
        match self.mla {
            None => {
                let hd = f64::from(self.head_dim);
                let hkv = f64::from(self.kv_heads);
                d * h * hd + 2.0 * d * hkv * hd + h * hd * d
            }
            Some(m) => {
                let (ql, kl) = (f64::from(m.q_lora), f64::from(m.kv_lora));
                let (nope, rope, v) = (f64::from(m.nope), f64::from(m.rope), f64::from(m.v_dim));
                d * ql + ql * h * (nope + rope) + d * (kl + rope) + kl * h * (nope + v) + h * v * d
            }
        }
    }

    /// Costos por capa con `bits` bits por peso (el mismo en todos los tensores: SUPUESTO).
    pub fn costos(&self, bits: f64) -> Costos {
        let d = f64::from(self.hidden);
        let parte = |p: f64| Parte {
            params: p,
            bytes: p * bits / 8.0,
        };
        let experto = 3.0 * d * f64::from(self.moe_inter);
        let capas = (0..self.capas)
            .map(|i| {
                let mut c = CapaCosto {
                    atencion: parte(self.params_atencion()),
                    otros: parte(2.0 * d),
                    ..CapaCosto::default()
                };
                if i < self.densas {
                    c.fijo = parte(3.0 * d * f64::from(self.dense_inter));
                } else {
                    c.router = parte(d * f64::from(self.expertos));
                    c.expertos = parte(f64::from(self.expertos) * experto);
                    c.fijo = parte(f64::from(self.compartidos) * experto);
                }
                c
            })
            .collect();
        Costos {
            capas,
            salida: parte(if self.tied {
                0.0
            } else {
                f64::from(self.vocab) * d
            }),
            embedding: parte(f64::from(self.vocab) * d),
            otros: parte(d),
        }
    }

    /// Bytes de KV por token y por capa (f16). MLA: cache comprimida (aproximacion: la de
    /// llama.cpp con MLA puede ser mayor).
    pub fn kv_bytes_token_capa(&self) -> f64 {
        match self.mla {
            None => 2.0 * f64::from(self.kv_heads) * f64::from(self.head_dim) * 2.0,
            Some(m) => f64::from(m.kv_lora + m.rope) * 2.0,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn toml_de(atencion: &str) -> PerfilToml {
        PerfilToml {
            nombre: "x".into(),
            fuente: "x.json".into(),
            url: "u".into(),
            sha256: "s".into(),
            atencion: atencion.into(),
            nota: None,
        }
    }

    #[test]
    fn campo_ausente_queda_marcado_y_no_se_inventa() {
        let j = serde_json::json!({
            "hidden_size": 8, "num_hidden_layers": 2, "vocab_size": 10, "num_attention_heads": 2,
            "num_experts": 4, "num_experts_per_tok": 2, "moe_intermediate_size": 3
        });
        let p = desde_json(&toml_de("gqa"), &j).unwrap();
        assert_eq!(p.head_dim, 4);
        assert_eq!(p.campos["head_dim"].origen, "derivado");
        assert_eq!(p.campos["compartidos"].origen, "supuesto");
        assert!(p.campos["q_lora"].valor.is_none());
        assert!(
            p.campos["q_lora"]
                .motivo
                .as_deref()
                .unwrap()
                .contains("no esta")
        );
    }

    #[test]
    fn falta_un_campo_obligatorio_es_un_error() {
        let j = serde_json::json!({"hidden_size": 8});
        assert!(desde_json(&toml_de("gqa"), &j).is_err());
    }

    #[test]
    fn parametros_de_un_modelo_chico_a_mano() {
        // d=8, H=2, hd=4, Hkv=2, L=1, E=4, f=3, V=10, sin compartidos ni densas.
        let j = serde_json::json!({
            "hidden_size": 8, "num_hidden_layers": 1, "vocab_size": 10, "num_attention_heads": 2,
            "num_key_value_heads": 2, "head_dim": 4,
            "num_experts": 4, "num_experts_per_tok": 2, "moe_intermediate_size": 3
        });
        let p = desde_json(&toml_de("gqa"), &j).unwrap();
        let c = p.costos(8.0);
        // atencion 8*8 + 2*8*8 + 8*8 = 256; router 32; expertos 4*3*8*3 = 288; normas 16;
        // salida y embedding 80 cada uno; norma final 8.
        assert_eq!(c.parametros(), 256.0 + 32.0 + 288.0 + 16.0 + 160.0 + 8.0);
        assert_eq!(c.bytes(), c.parametros());
    }
}
