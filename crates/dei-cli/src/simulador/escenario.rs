// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Escenarios en TOML (`sim/escenarios/*.toml`) y su armado sobre la calibracion.
//!
//! Los tiempos de los nodos, el modelo y los RTT salen siempre de `calibracion.json`; el TOML
//! solo dice que repartir, como es la red y que barrer.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::calibracion::{Calibracion, Rtt};
use super::motor::{
    Adivinar, Bloque, Consulta, Dist, Escenario, ModeloSim, Nodo, Prefill, Rafagas, Red, Reparto,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archivo {
    pub escenario: Vec<EscToml>,
}

/// Numero o palabra clave ("rpc", "ajustado").
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum NumOTexto {
    Numero(f64),
    Texto(String),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EscToml {
    /// Numero del escenario en la spec de T0.8 (varios ids pueden compartirlo).
    pub numero: u32,
    pub id: String,
    pub descripcion: String,
    /// `normal` (por defecto), `ajuste_viajes`, `ajuste_p_despertar`, `validacion` o `control`
    /// (fila de comparacion sin criterio).
    pub rol: Option<String>,
    /// Clave de otra config medida: agrega la fila del modelo nulo ("tg de esta config = tg de
    /// aquella") contra lo medido aqui (T0.8j).
    pub nulo: Option<String>,
    /// Texto para el informe (p. ej. "no independiente").
    pub nota: Option<String>,
    /// Config medida a comparar: clave de `configs` o de `nodos` de la calibracion.
    pub medido: Option<String>,
    /// Tolerancia de la validacion (%).
    pub criterio_pct: Option<f64>,
    pub prompt_tokens: Option<u32>,
    pub respuesta_tokens: Option<u32>,
    pub bytes_por_valor: Option<u32>,
    pub reparto: RepartoToml,
    pub red: Option<RedToml>,
    pub prefill: Option<PrefillToml>,
    pub adivinar: Option<AdivinarToml>,
    pub barrido: Option<BarridoToml>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepartoToml {
    /// Todo en este nodo, sin red.
    pub local: Option<String>,
    pub origen: Option<String>,
    #[serde(default)]
    pub capas: Vec<Bloque>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedToml {
    /// Numero, o "rpc" = valor ajustado en la calibracion.
    pub viajes_por_token: NumOTexto,
    /// Con `condicion = "sesion"` el valor por defecto sale de la calibracion, no de 50.
    pub ancho_banda_mbps: Option<f64>,
    /// Bytes que vuelven al origen por token (logits). Por defecto 0.
    pub bytes_retorno_por_token: Option<f64>,
    /// "original" (ahorro de energia del Wi-Fi como estaba), "maximo" o "sesion" (RTT y ancho de
    /// banda de la sesion del 2026-11-24, de la calibracion).
    pub condicion: Option<String>,
    /// Numero, o "ajustado" = valor ajustado con B en Wi-Fi original.
    pub p_despertar: Option<NumOTexto>,
    pub latido_ms: Option<f64>,
    pub pausa_s: Option<f64>,
    pub rafagas: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrefillToml {
    /// "sin_pipeline" o "pipeline".
    pub modo: String,
    pub trozo: Option<u32>,
    pub ubatch: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdivinarToml {
    pub d: Vec<u32>,
    pub tokens_por_pasada: Vec<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarridoToml {
    /// Los dos nodos del corte: `[primero, segundo]`; se prueban todos los cortes 1..capas-1.
    pub cortes: Option<Vec<String>>,
    pub escala_rtt: Option<Vec<f64>>,
    pub ancho_banda_mbps: Option<Vec<f64>>,
}

/// Valores ajustados con los datos de la calibracion.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ajustes {
    pub viajes_rpc: Option<f64>,
    pub p_despertar: Option<f64>,
}

/// Un punto de un escenario (o el escenario solo, si no hay barrido).
#[derive(Debug, Clone)]
pub struct Variante {
    pub etiqueta: String,
    pub parametros: BTreeMap<String, f64>,
    pub escenario: Escenario,
}

pub fn leer_archivo(ruta: &Path) -> Result<Vec<EscToml>, String> {
    let t = std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let a: Archivo = toml::from_str(&t).map_err(|e| format!("{}: {e}", ruta.display()))?;
    Ok(a.escenario)
}

fn requerido<T: Clone>(v: &super::calibracion::Valor<T>, que: &str) -> Result<T, String> {
    v.valor.clone().ok_or_else(|| {
        format!(
            "falta {que} en la calibracion: {}",
            v.motivo.as_deref().unwrap_or("sin motivo")
        )
    })
}

pub fn nodos(cal: &Calibracion) -> Result<Vec<Nodo>, String> {
    cal.nodos
        .iter()
        .map(|(clave, r)| {
            let t_lote = cal.lote.get(clave).and_then(|puntos| {
                let v: Option<Vec<(u32, f64)>> = puntos
                    .iter()
                    .filter(|p| p.tokens > 0)
                    .map(|p| Some((p.tokens, p.ms.valor?)))
                    .collect();
                v.filter(|v| v.len() >= 2)
            });
            Ok(Nodo {
                nombre: clave.clone(),
                ms_token_tg: requerido(&r.ms_token_tg, &format!("ms_token_tg de {clave}"))?,
                ms_token_pp: requerido(&r.ms_token_pp, &format!("ms_token_pp de {clave}"))?,
                t_lote,
            })
        })
        .collect()
}

fn dist(r: &Rtt, que: &str) -> Result<Dist, String> {
    if let Some(l) = r.lista_ms.valor.as_ref().filter(|l| !l.is_empty()) {
        return Ok(Dist::Lista(l.clone()));
    }
    Ok(Dist::lognormal_de(
        requerido(&r.mediana_ms, &format!("mediana de {que}"))?,
        requerido(&r.p95_ms, &format!("p95 de {que}"))?,
    ))
}

/// Rafagas de los pings en caliente de la condicion (las dos direcciones); `None` si no hay.
fn rafagas(cal: &Calibracion, condicion: &str) -> Option<Rafagas> {
    ["principal_a_melina", "melina_a_principal"]
        .iter()
        .filter_map(|d| cal.rtt.get(&format!("{d}__{condicion}_caliente")))
        .filter_map(|r| {
            let rs = r.rafagas.valor.as_ref().filter(|v| !v.is_empty())?;
            let mayor = rs.iter().max_by_key(|x| x.duracion_paquetes)?;
            Some((
                rs.len(),
                Rafagas {
                    tasa_por_s: r.rafagas_por_s.valor?,
                    muestras_ms: mayor.muestras_ms.clone(),
                },
            ))
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, r)| r)
}

fn resolver(
    v: Option<&NumOTexto>,
    palabra: &str,
    ajustado: Option<f64>,
    defecto: f64,
    id: &str,
) -> Result<f64, String> {
    match v {
        None => Ok(defecto),
        Some(NumOTexto::Numero(x)) => Ok(*x),
        Some(NumOTexto::Texto(t)) if t == palabra => ajustado.ok_or_else(|| {
            format!(
                "el escenario {id} usa \"{palabra}\" pero ningun escenario de ajuste lo calcula"
            )
        }),
        Some(NumOTexto::Texto(t)) => Err(format!(
            "escenario {id}: se esperaba un numero o \"{palabra}\", no \"{t}\""
        )),
    }
}

/// Arma el escenario base (sin barridos). `viajes` y `p` pisan lo que diga el TOML (los usan
/// los ajustes).
pub fn construir(
    t: &EscToml,
    cal: &Calibracion,
    ajustes: &Ajustes,
    viajes: Option<f64>,
    p: Option<f64>,
) -> Result<Escenario, String> {
    let nodos = nodos(cal)?;
    let modelo = ModeloSim {
        capas: requerido(&cal.modelo.capas, "capas del modelo")?,
        n_embd: requerido(&cal.modelo.n_embd, "n_embd del modelo")?,
        bytes_por_valor: t.bytes_por_valor.unwrap_or(4),
    };
    let reparto = match (&t.reparto.local, t.reparto.capas.is_empty()) {
        (Some(n), true) => Reparto {
            origen: None,
            bloques: vec![Bloque {
                nodo: n.clone(),
                desde: 0,
                hasta: modelo.capas.saturating_sub(1),
            }],
        },
        (None, false) => Reparto {
            origen: t.reparto.origen.clone(),
            bloques: t.reparto.capas.clone(),
        },
        _ if t.reparto.capas.is_empty()
            && t.barrido.as_ref().is_some_and(|b| b.cortes.is_some()) =>
        {
            // Los cortes arman su propio reparto; este es solo un lugar.
            Reparto {
                origen: None,
                bloques: vec![Bloque {
                    nodo: nodos.first().map(|n| n.nombre.clone()).unwrap_or_default(),
                    desde: 0,
                    hasta: modelo.capas.saturating_sub(1),
                }],
            }
        }
        _ => {
            return Err(format!(
                "escenario {}: el reparto lleva `local` o `capas`, no ambos ni ninguno",
                t.id
            ));
        }
    };
    let rt = t.red.clone();
    let condicion = rt
        .as_ref()
        .and_then(|r| r.condicion.clone())
        .unwrap_or_else(|| "original".to_string());
    if !["original", "maximo", "sesion"].contains(&condicion.as_str()) {
        return Err(format!(
            "escenario {}: condicion `{condicion}` desconocida",
            t.id
        ));
    }
    let clave = match condicion.as_str() {
        "original" => "a",
        "maximo" => "b",
        _ => "sesion",
    };
    let rtt_de = |estado: &str| {
        if clave == "sesion" {
            // shortcut: un solo ping (mediana) para despierto y dormido; la sesion no midio el RTT
            // en frio, asi que no admite despertares; mejorar si se mide.
            let k = "principal_a_melina__sesion";
            let r = cal
                .rtt
                .get(k)
                .ok_or_else(|| format!("la calibracion no tiene el RTT {k}"))?;
            return Ok(Dist::Constante(requerido(&r.mediana_ms, k)?));
        }
        let k = format!("principal_a_melina__{clave}_{estado}");
        let r = cal
            .rtt
            .get(&k)
            .ok_or_else(|| format!("la calibracion no tiene el RTT {k}"))?;
        dist(r, &k)
    };
    let red = match &rt {
        // Sin red declarada: solo vale para repartos locales.
        None => Red {
            viajes_por_token: 0.0,
            ancho_banda_mbps: 50.0,
            bytes_retorno_por_token: 0.0,
            despierto: Dist::Constante(0.0),
            dormido: Dist::Constante(0.0),
            p_despertar: 0.0,
            latido_ms: None,
            pausa_s: 0.0,
            rafagas: None,
        },
        Some(r) => Red {
            viajes_por_token: match viajes {
                Some(v) => v,
                None => resolver(
                    Some(&r.viajes_por_token),
                    "rpc",
                    ajustes.viajes_rpc,
                    1.0,
                    &t.id,
                )?,
            },
            ancho_banda_mbps: match (r.ancho_banda_mbps, clave) {
                (Some(a), _) => a,
                (None, "sesion") => requerido(
                    &cal.ancho_banda_mbps
                        .get("sesion_nodo_a_principal")
                        .cloned()
                        .unwrap_or_else(|| {
                            super::calibracion::Valor::nulo(
                                "la calibracion no tiene el ancho de banda de la sesion",
                            )
                        }),
                    "ancho de banda de la sesion",
                )?,
                (None, _) => 50.0,
            },
            bytes_retorno_por_token: r.bytes_retorno_por_token.unwrap_or(0.0),
            despierto: rtt_de("caliente")?,
            dormido: rtt_de("frio")?,
            p_despertar: match p {
                Some(p) => p,
                None => resolver(
                    r.p_despertar.as_ref(),
                    "ajustado",
                    ajustes.p_despertar,
                    0.0,
                    &t.id,
                )?,
            },
            latido_ms: r.latido_ms,
            pausa_s: r.pausa_s.unwrap_or(10.0),
            rafagas: if r.rafagas.unwrap_or(false) {
                rafagas(cal, clave)
            } else {
                None
            },
        },
    };
    let pf = t.prefill.as_ref();
    let prefill = match pf.map(|p| p.modo.as_str()) {
        None | Some("sin_pipeline") => Prefill::SinPipeline,
        Some("pipeline") => Prefill::Pipeline {
            trozo: pf.and_then(|p| p.trozo).unwrap_or(64),
        },
        Some(otro) => return Err(format!("escenario {}: prefill `{otro}` desconocido", t.id)),
    };
    let adivinar = t.adivinar.as_ref().and_then(|a| {
        Some(Adivinar {
            d: *a.d.first()?,
            tokens_por_pasada: *a.tokens_por_pasada.first()?,
        })
    });
    let e = Escenario {
        nodos,
        modelo,
        reparto,
        red,
        prefill,
        adivinar,
        consulta: Consulta {
            prompt: t.prompt_tokens.unwrap_or(300),
            respuesta: t.respuesta_tokens.unwrap_or(128),
            ubatch: pf.and_then(|p| p.ubatch).unwrap_or(512),
        },
    };
    if t.barrido.as_ref().is_none_or(|b| b.cortes.is_none()) {
        e.validar()
            .map_err(|m| format!("escenario {}: {m}", t.id))?;
    }
    Ok(e)
}

/// Expande los barridos del escenario en variantes.
pub fn variantes(t: &EscToml, base: &Escenario) -> Result<Vec<Variante>, String> {
    let mut v = Vec::new();
    if let Some(cortes) = t.barrido.as_ref().and_then(|b| b.cortes.as_ref()) {
        let [primero, segundo] = cortes.as_slice() else {
            return Err(format!(
                "escenario {}: `cortes` lleva exactamente dos nodos",
                t.id
            ));
        };
        for k in 1..base.modelo.capas {
            let mut e = base.clone();
            e.reparto = Reparto {
                origen: Some(primero.clone()),
                bloques: vec![
                    Bloque {
                        nodo: primero.clone(),
                        desde: 0,
                        hasta: k - 1,
                    },
                    Bloque {
                        nodo: segundo.clone(),
                        desde: k,
                        hasta: base.modelo.capas - 1,
                    },
                ],
            };
            e.validar()
                .map_err(|m| format!("escenario {}: {m}", t.id))?;
            let mut p = BTreeMap::new();
            p.insert(format!("capas_{primero}"), f64::from(k));
            v.push(Variante {
                etiqueta: format!("{k} capas en {primero}"),
                parametros: p,
                escenario: e,
            });
        }
        return Ok(v);
    }
    // Combinaciones de adivinar (tokens por pasada x D), RTT y ancho de banda.
    let combos_adivinar: Vec<Option<(f64, u32)>> = match &t.adivinar {
        None => vec![None],
        Some(a) => a
            .tokens_por_pasada
            .iter()
            .flat_map(|&tpp| a.d.iter().map(move |&d| Some((tpp, d))))
            .collect(),
    };
    let b = t.barrido.as_ref();
    let opciones = |l: Option<&Vec<f64>>| -> Vec<Option<f64>> {
        l.map_or_else(|| vec![None], |l| l.iter().map(|&x| Some(x)).collect())
    };
    let escalas_it = opciones(b.and_then(|b| b.escala_rtt.as_ref()));
    let anchos_it = opciones(b.and_then(|b| b.ancho_banda_mbps.as_ref()));
    for combo in &combos_adivinar {
        for escala in &escalas_it {
            for ancho in &anchos_it {
                let mut e = match escala {
                    Some(k) => base.con_rtt_escalado(*k),
                    None => base.clone(),
                };
                let mut p = BTreeMap::new();
                let mut partes = Vec::new();
                if let Some((tpp, d)) = combo {
                    e.adivinar = Some(Adivinar {
                        d: *d,
                        tokens_por_pasada: *tpp,
                    });
                    p.insert("tokens_por_pasada".to_string(), *tpp);
                    p.insert("d".to_string(), f64::from(*d));
                    partes.push(format!("tokens/pasada {tpp}, D {d}"));
                }
                if let Some(k) = escala {
                    p.insert("escala_rtt".to_string(), *k);
                    partes.push(format!("RTT x{k}"));
                }
                if let Some(a) = ancho {
                    e.red.ancho_banda_mbps = *a;
                    partes.push(format!("{a} Mbps"));
                }
                p.insert("ancho_banda_mbps".to_string(), e.red.ancho_banda_mbps);
                v.push(Variante {
                    etiqueta: if partes.is_empty() {
                        t.id.clone()
                    } else {
                        partes.join(", ")
                    },
                    parametros: p,
                    escenario: e,
                });
            }
        }
    }
    Ok(v)
}
