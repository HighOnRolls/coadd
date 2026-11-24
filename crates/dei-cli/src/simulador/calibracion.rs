// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei simular calibrar`: lee los archivos originales del repo y arma `sim/calibracion.json`.
//! Cada valor lleva la ruta del archivo de donde sale y su sha256. Nada se tipea: si un valor
//! no esta en ningun archivo queda `null` con el motivo.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

const CRUDOS: &str = "docs/benchmarks/crudos-rpc";
const ARCHIVO_RPC: &str = "docs/benchmarks/rpc-DESKTOP-3HOB43F.json";
const ARCHIVO_T05: &str = "docs/benchmarks/tiempos-capa-DESKTOP-3HOB43F.json";
const ARCHIVO_LOTE: &str = "docs/benchmarks/lote-DESKTOP-3HOB43F.json";
const ARCHIVO_SESION: &str = "docs/benchmarks/sesion-DESKTOP-3HOB43F.json";
/// Umbral (ms) y hueco maximo (paquetes) para agrupar muestras altas en una rafaga.
pub const UMBRAL_RAFAGA_MS: f64 = 50.0;
pub const HUECO_RAFAGA: usize = 5;

/// Un dato con su procedencia.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Valor<T> {
    pub valor: Option<T>,
    pub archivo: Option<String>,
    pub sha256: Option<String>,
    /// "crudo", "resumen", "gguf", "calculo" o "supuesto".
    pub origen: Option<String>,
    pub nota: Option<String>,
    /// Solo si `valor` es null: por que falta.
    pub motivo: Option<String>,
}

impl<T> Valor<T> {
    pub fn nulo(motivo: impl Into<String>) -> Self {
        Valor {
            valor: None,
            archivo: None,
            sha256: None,
            origen: None,
            nota: None,
            motivo: Some(motivo.into()),
        }
    }

    fn de(valor: T, f: &Fuente, origen: &str, nota: Option<&str>) -> Self {
        Valor {
            valor: Some(valor),
            archivo: Some(f.archivo.clone()),
            sha256: Some(f.sha256.clone()),
            origen: Some(origen.to_string()),
            nota: nota.map(str::to_string),
            motivo: None,
        }
    }
}

/// Archivo leido: ruta (relativa a la raiz si se puede) y sha256.
#[derive(Debug, Clone)]
struct Fuente {
    archivo: String,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rendimiento {
    pub equipo: String,
    pub config: String,
    pub pp512_ts: Valor<f64>,
    pub tg128_ts: Valor<f64>,
    /// `1000 / tg128_ts`.
    pub ms_token_tg: Valor<f64>,
    /// `1000 / pp512_ts`.
    pub ms_token_pp: Valor<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeloCal {
    pub capas: Valor<u32>,
    pub n_embd: Valor<u32>,
    pub expertos: Valor<u32>,
    pub expertos_usados: Valor<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaseT05 {
    pub expertos_pct: Valor<f64>,
    pub atencion_pct: Valor<f64>,
    pub router_pct: Valor<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rafaga {
    pub inicio_indice: usize,
    pub duracion_paquetes: usize,
    pub pico_ms: f64,
    pub muestras_ms: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rtt {
    pub lista_ms: Valor<Vec<f64>>,
    pub mediana_ms: Valor<f64>,
    pub p95_ms: Valor<f64>,
    pub rafagas: Valor<Vec<Rafaga>>,
    /// Rafagas por segundo de tiempo de ping (suma de las muestras).
    pub rafagas_por_s: Valor<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PuntoLote {
    pub tokens: u32,
    pub ms: Valor<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calibracion {
    pub version: u32,
    /// Definiciones usadas al derivar valores.
    pub criterios: Vec<String>,
    /// `principal` (config A) y `melina` (config D).
    pub nodos: BTreeMap<String, Rendimiento>,
    /// `B_maximo`, `B_original` y `C`.
    pub configs: BTreeMap<String, Rendimiento>,
    pub modelo: ModeloCal,
    pub t05_generada: FaseT05,
    pub t05_prompt: FaseT05,
    /// ms de una pasada de `tokens` tokens, por nodo.
    pub lote: BTreeMap<String, Vec<PuntoLote>>,
    /// `<direccion>__<condicion>`, p. ej. `principal_a_melina__a_frio`; la sesion de T0.8j es
    /// `principal_a_melina__sesion` (solo mediana y p95: el JSON de la sesion no trae la lista).
    pub rtt: BTreeMap<String, Rtt>,
    /// Anchos de banda medidos (Mbps); `sesion_nodo_a_principal` = iperf3 `mediana_inverso`.
    #[serde(default)]
    pub ancho_banda_mbps: BTreeMap<String, Valor<f64>>,
}

/// Datos del GGUF leidos por `dei modelo` (el codigo de T0.3).
#[derive(Debug, Clone)]
pub struct InfoGguf {
    pub ruta: String,
    pub sha256: String,
    pub capas: u32,
    pub n_embd: u32,
    pub expertos: Option<u32>,
    pub expertos_usados: Option<u32>,
}

// ---------------------------------------------------------------- lectura

fn decodificar(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(bytes)
        .trim_start_matches('\u{feff}')
        .to_string()
}

fn leer(raiz: &Path, rel: &str) -> Result<(String, Fuente), String> {
    let ruta = raiz.join(rel);
    let bytes = std::fs::read(&ruta).map_err(|e| format!("no se pudo leer {rel}: {e}"))?;
    let sha256 = dei_carga::sha256_archivo(&ruta).map_err(|e| e.to_string())?;
    Ok((
        decodificar(&bytes),
        Fuente {
            archivo: rel.to_string(),
            sha256,
        },
    ))
}

fn json(texto: &str, rel: &str) -> Result<Json, String> {
    serde_json::from_str(texto).map_err(|e| format!("{rel} no es JSON valido: {e}"))
}

// ---------------------------------------------------------------- rendimiento

enum Tipo {
    Bench,
    Resumen(&'static str),
}

/// `(pp512, tg128)` de una salida de `llama-bench -o json`.
fn de_bench(j: &Json) -> (Option<f64>, Option<f64>) {
    let filas = j.as_array().map_or(&[][..], Vec::as_slice);
    let buscar = |p: u64, g: u64| {
        filas
            .iter()
            .find(|f| f["n_prompt"].as_u64() == Some(p) && f["n_gen"].as_u64() == Some(g))
            .and_then(|f| f["avg_ts"].as_f64())
    };
    (buscar(512, 0), buscar(0, 128))
}

/// `(pp512, tg128)` de un resumen del script de T0.7 (`configs[]`).
fn de_resumen(j: &Json, config: &str) -> (Option<f64>, Option<f64>) {
    let c = j["configs"]
        .as_array()
        .and_then(|v| v.iter().find(|c| c["config"].as_str() == Some(config)));
    (
        c.and_then(|c| c["pp512_ts"].as_f64()),
        c.and_then(|c| c["tg128_ts"].as_f64()),
    )
}

fn rendimiento(
    raiz: &Path,
    equipo: &str,
    config: &str,
    candidatos: &[(&str, Tipo)],
) -> Rendimiento {
    let mut motivos = Vec::new();
    for (nombre, tipo) in candidatos {
        let rel = format!("{CRUDOS}/{nombre}");
        let hallado = leer(raiz, &rel).and_then(|(t, f)| {
            let j = json(&t, &rel)?;
            let (pp, tg) = match tipo {
                Tipo::Bench => de_bench(&j),
                Tipo::Resumen(c) => de_resumen(&j, c),
            };
            if pp.is_none() || tg.is_none() {
                return Err(format!("{rel} no trae pp512 y tg128 de la config {config}"));
            }
            Ok((pp, tg, f))
        });
        match hallado {
            Ok((Some(pp), Some(tg), f)) => {
                let origen = match tipo {
                    Tipo::Bench => "crudo",
                    Tipo::Resumen(_) => "resumen",
                };
                let nota = (origen == "resumen").then_some(
                    "el crudo de esta config no esta en el repo: el valor sale del resumen del script",
                );
                return Rendimiento {
                    equipo: equipo.to_string(),
                    config: config.to_string(),
                    pp512_ts: Valor::de(pp, &f, origen, nota),
                    tg128_ts: Valor::de(tg, &f, origen, nota),
                    ms_token_tg: Valor::de(1000.0 / tg, &f, origen, Some("1000 / tg128_ts")),
                    ms_token_pp: Valor::de(1000.0 / pp, &f, origen, Some("1000 / pp512_ts")),
                };
            }
            Ok(_) => {}
            Err(m) => motivos.push(m),
        }
    }
    let motivo = motivos.join("; ");
    Rendimiento {
        equipo: equipo.to_string(),
        config: config.to_string(),
        pp512_ts: Valor::nulo(motivo.clone()),
        tg128_ts: Valor::nulo(motivo.clone()),
        ms_token_tg: Valor::nulo(motivo.clone()),
        ms_token_pp: Valor::nulo(motivo),
    }
}

// ---------------------------------------------------------------- RTT

/// Muestras de un archivo de ping: JSON con `muestras_ms`, salida de `ping` (`tiempo=NNms`,
/// `tiempo<1m`) o lineas `Success N` del script de ping en caliente.
pub fn parsear_ping(texto: &str) -> Vec<f64> {
    if texto.trim_start().starts_with('{') {
        return serde_json::from_str::<Json>(texto)
            .ok()
            .and_then(|j| {
                j["muestras_ms"]
                    .as_array()
                    .map(|v| v.iter().filter_map(Json::as_f64).collect())
            })
            .unwrap_or_default();
    }
    texto
        .lines()
        .filter_map(|l| {
            let numero = |resto: &str| {
                let d: String = resto.chars().take_while(char::is_ascii_digit).collect();
                d.parse::<f64>().ok()
            };
            if let Some(i) = l.find("tiempo=").or_else(|| l.find("time=")) {
                let resto = &l[i..];
                return numero(&resto[resto.find('=')? + 1..]);
            }
            if l.contains("tiempo<") || l.contains("time<") {
                return Some(1.0);
            }
            l.trim().strip_prefix("Success ").and_then(numero)
        })
        .collect()
}

/// Agrupa las muestras mayores que `umbral` separadas por `hueco` paquetes o menos.
pub fn detectar_rafagas(lista: &[f64], umbral: f64, hueco: usize) -> Vec<Rafaga> {
    let altos: Vec<usize> = (0..lista.len()).filter(|&i| lista[i] > umbral).collect();
    let mut grupos: Vec<(usize, usize)> = Vec::new();
    for i in altos {
        match grupos.last_mut() {
            Some(g) if i - g.1 <= hueco => g.1 = i,
            _ => grupos.push((i, i)),
        }
    }
    grupos
        .into_iter()
        .map(|(a, b)| Rafaga {
            inicio_indice: a,
            duracion_paquetes: b - a + 1,
            pico_ms: lista[a..=b].iter().copied().fold(0.0, f64::max),
            muestras_ms: lista[a..=b].to_vec(),
        })
        .collect()
}

/// Mediana (promedio de los dos centrales si n es par) y p95 en la posicion `round(0,95*(n-1))`.
pub fn mediana_y_p95(lista: &[f64]) -> Option<(f64, f64)> {
    if lista.is_empty() {
        return None;
    }
    let mut v = lista.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let mediana = if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    };
    Some((
        mediana,
        v[((0.95 * (n - 1) as f64).round() as usize).min(n - 1)],
    ))
}

fn rtt(raiz: &Path, archivo: &str, direccion: &str, condicion: &str) -> Rtt {
    // Las rafagas solo tienen sentido en caliente: en frio casi todas las muestras son altas.
    let en_caliente = condicion.ends_with("caliente");
    let rel = format!("{CRUDOS}/{archivo}");
    let lista = leer(raiz, &rel).map(|(t, f)| (parsear_ping(&t), f));
    if let Ok((l, f)) = &lista
        && let Some((mediana, p95)) = mediana_y_p95(l)
    {
        let rafagas = if en_caliente {
            detectar_rafagas(l, UMBRAL_RAFAGA_MS, HUECO_RAFAGA)
        } else {
            Vec::new()
        };
        let segundos = l.iter().sum::<f64>() / 1000.0;
        let nota_p = "calculado de la lista; p95 = valor ordenado en round(0,95*(n-1))";
        let criterio = format!(
            "rafaga = muestras > {UMBRAL_RAFAGA_MS} ms separadas por {HUECO_RAFAGA} paquetes o menos"
        );
        if !en_caliente {
            return Rtt {
                lista_ms: Valor::de(l.clone(), f, "crudo", None),
                mediana_ms: Valor::de(mediana, f, "calculo", Some(nota_p)),
                p95_ms: Valor::de(p95, f, "calculo", Some(nota_p)),
                rafagas: Valor::nulo(
                    "no aplica: lista en frio (casi todas las muestras son altas)",
                ),
                rafagas_por_s: Valor::nulo("no aplica: lista en frio"),
            };
        }
        return Rtt {
            lista_ms: Valor::de(l.clone(), f, "crudo", None),
            mediana_ms: Valor::de(mediana, f, "calculo", Some(nota_p)),
            p95_ms: Valor::de(p95, f, "calculo", Some(nota_p)),
            rafagas_por_s: Valor::de(
                rafagas.len() as f64 / segundos.max(f64::MIN_POSITIVE),
                f,
                "calculo",
                Some("rafagas / (suma de las muestras en s); con pocas rafagas es solo indicativo"),
            ),
            rafagas: Valor::de(rafagas, f, "calculo", Some(&criterio)),
        };
    }
    let motivo_lista = match lista {
        Ok(_) => format!("{rel} no trae muestras"),
        Err(m) => m,
    };
    // Sin lista cruda: mediana y p95 del resumen de T0.7.
    let resumen = leer(raiz, ARCHIVO_RPC).and_then(|(t, f)| Ok((json(&t, ARCHIVO_RPC)?, f)));
    let pares = resumen.as_ref().ok().and_then(|(j, f)| {
        let c = &j["ping"][direccion][condicion];
        Some((c["mediana_ms"].as_f64()?, c["p95_ms"].as_f64()?, f.clone()))
    });
    let sin_rafagas = "sin la lista cruda no se pueden detectar rafagas";
    match pares {
        Some((mediana, p95, f)) => Rtt {
            lista_ms: Valor::nulo(motivo_lista),
            mediana_ms: Valor::de(mediana, &f, "resumen", None),
            p95_ms: Valor::de(p95, &f, "resumen", None),
            rafagas: Valor::nulo(sin_rafagas),
            rafagas_por_s: Valor::nulo(sin_rafagas),
        },
        None => Rtt {
            lista_ms: Valor::nulo(motivo_lista.clone()),
            mediana_ms: Valor::nulo(format!(
                "{motivo_lista}; tampoco hay resumen en {ARCHIVO_RPC}"
            )),
            p95_ms: Valor::nulo(format!(
                "{motivo_lista}; tampoco hay resumen en {ARCHIVO_RPC}"
            )),
            rafagas: Valor::nulo(sin_rafagas),
            rafagas_por_s: Valor::nulo(sin_rafagas),
        },
    }
}

// ---------------------------------------------------------------- sesion (T0.8j)

/// `M3_sesion`/`M4_sesion` (tg y pp medianas de la sesion), RTT de `ping-200` y ancho de banda
/// `m5/mediana_inverso` (nodo -> principal: el sentido por el que vuelven los logits).
fn sesion(raiz: &Path) -> (Vec<(String, Rendimiento)>, Rtt, Valor<f64>) {
    let leido = leer(raiz, ARCHIVO_SESION).and_then(|(t, f)| Ok((json(&t, ARCHIVO_SESION)?, f)));
    let faltante = |m: String| {
        let nulo = |clave: &str| {
            (
                clave.to_string(),
                Rendimiento {
                    equipo: "DESKTOP-3HOB43F".to_string(),
                    config: clave.to_string(),
                    pp512_ts: Valor::nulo(m.clone()),
                    tg128_ts: Valor::nulo(m.clone()),
                    ms_token_tg: Valor::nulo(m.clone()),
                    ms_token_pp: Valor::nulo(m.clone()),
                },
            )
        };
        (
            vec![nulo("M3_sesion"), nulo("M4_sesion")],
            Rtt {
                lista_ms: Valor::nulo(m.clone()),
                mediana_ms: Valor::nulo(m.clone()),
                p95_ms: Valor::nulo(m.clone()),
                rafagas: Valor::nulo(m.clone()),
                rafagas_por_s: Valor::nulo(m.clone()),
            },
            Valor::nulo(m),
        )
    };
    let (j, f) = match leido {
        Ok(x) => x,
        Err(m) => return faltante(m),
    };
    let p = &j["principal"];
    let campo = |v: &Json, ruta: &str, nota: &str| match v.as_f64() {
        Some(x) => Valor::de(x, &f, "resumen", Some(nota)),
        None => Valor::nulo(format!("{ARCHIVO_SESION} no trae {ruta}")),
    };
    let rendimientos = [("m3", "M3_sesion"), ("m4", "M4_sesion")]
        .iter()
        .map(|&(m, clave)| {
            let nota =
                format!("principal/{m}: mediana de 5 repeticiones de la sesion del 2026-11-24");
            let pp = campo(
                &p[m]["pp_mediana_tok_s"],
                &format!("principal/{m}/pp_mediana_tok_s"),
                &nota,
            );
            let tg = campo(
                &p[m]["tg_mediana_tok_s"],
                &format!("principal/{m}/tg_mediana_tok_s"),
                &nota,
            );
            let ms = |v: &Valor<f64>, n: &str| match v.valor {
                Some(x) => Valor::de(1000.0 / x, &f, "resumen", Some(n)),
                None => Valor::nulo(v.motivo.clone().unwrap_or_default()),
            };
            (
                clave.to_string(),
                Rendimiento {
                    equipo: "DESKTOP-3HOB43F".to_string(),
                    config: clave.to_string(),
                    ms_token_tg: ms(&tg, "1000 / tg128_ts"),
                    ms_token_pp: ms(&pp, "1000 / pp512_ts"),
                    pp512_ts: pp,
                    tg128_ts: tg,
                },
            )
        })
        .collect();
    let ping = &p["ping-200"];
    let rtt = Rtt {
        lista_ms: Valor::nulo("el JSON de la sesion solo trae mediana y p95 de ping-200"),
        mediana_ms: campo(
            &ping["mediana_ms"],
            "principal/ping-200/mediana_ms",
            "ping principal -> nodo, 200 paquetes",
        ),
        p95_ms: campo(
            &ping["p95_ms"],
            "principal/ping-200/p95_ms",
            "ping principal -> nodo, 200 paquetes",
        ),
        rafagas: Valor::nulo("no aplica: la sesion no trae la lista"),
        rafagas_por_s: Valor::nulo("no aplica: la sesion no trae la lista"),
    };
    let bw = campo(
        &p["m5"]["mediana_inverso"],
        "principal/m5/mediana_inverso",
        "iperf3 nodo -> principal (Mbps)",
    );
    (rendimientos, rtt, bw)
}

// ---------------------------------------------------------------- T0.5 y lote

fn fase_t05(raiz: &Path, fase: &str) -> FaseT05 {
    let campo = |nombre: &str| -> Valor<f64> {
        let leido = leer(raiz, ARCHIVO_T05).and_then(|(t, f)| Ok((json(&t, ARCHIVO_T05)?, f)));
        match leido {
            Err(m) => Valor::nulo(m),
            Ok((j, f)) => match j[fase][nombre].as_f64() {
                Some(v) => Valor::de(v, &f, "crudo", Some(&format!("{fase}.{nombre}"))),
                None => Valor::nulo(format!("{ARCHIVO_T05} no trae {fase}.{nombre}")),
            },
        }
    };
    FaseT05 {
        expertos_pct: campo("expertos_pct"),
        atencion_pct: campo("atencion_pct"),
        router_pct: campo("router_pct"),
    }
}

/// `(tokens, ms de la pasada)` de la salida de `llama-bench -p 1,2,... -n 0`.
fn puntos_de_lote(j: &Json) -> Vec<(u32, f64)> {
    let mut v: Vec<(u32, f64)> = j
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|f| f["n_gen"].as_u64() == Some(0))
        .filter_map(|f| {
            Some((
                u32::try_from(f["n_prompt"].as_u64()?).ok()?,
                f["avg_ns"].as_f64()? / 1e6,
            ))
        })
        .collect();
    v.sort_by_key(|p| p.0);
    v
}

fn lote(raiz: &Path, tg_melina: &Valor<f64>) -> BTreeMap<String, Vec<PuntoLote>> {
    let mut salida = BTreeMap::new();
    let leido = leer(raiz, ARCHIVO_LOTE).and_then(|(t, f)| Ok((json(&t, ARCHIVO_LOTE)?, f)));
    let (j, f) = match leido {
        Ok(x) => x,
        Err(m) => {
            for nodo in ["principal", "melina"] {
                salida.insert(
                    nodo.to_string(),
                    vec![PuntoLote {
                        tokens: 0,
                        ms: Valor::nulo(m.clone()),
                    }],
                );
            }
            return salida;
        }
    };
    let puntos = puntos_de_lote(&j);
    salida.insert(
        "principal".to_string(),
        puntos
            .iter()
            .map(|&(b, ms)| PuntoLote {
                tokens: b,
                ms: Valor::de(
                    ms,
                    &f,
                    "crudo",
                    Some("avg_ns / 1e6 de llama-bench con n_prompt = tokens"),
                ),
            })
            .collect(),
    );
    let t1 = puntos.iter().find(|p| p.0 == 1).map(|p| p.1);
    let melina = puntos
        .iter()
        .map(|&(b, ms)| {
            let ms = match (t1, tg_melina.valor) {
                (Some(t1), Some(tg)) => Valor::de(
                    tg * ms / t1,
                    &f,
                    "supuesto",
                    Some("SUPUESTO: no se midio en MELINA; ms_token_tg(MELINA) * t_lote_principal(b) / t_lote_principal(1)"),
                ),
                _ => Valor::nulo("falta t_lote(1) de la principal o ms_token_tg de MELINA"),
            };
            PuntoLote { tokens: b, ms }
        })
        .collect();
    salida.insert("melina".to_string(), melina);
    salida
}

// ---------------------------------------------------------------- calibrar

fn modelo(gguf: Result<InfoGguf, String>) -> ModeloCal {
    match gguf {
        Err(m) => ModeloCal {
            capas: Valor::nulo(m.clone()),
            n_embd: Valor::nulo(m.clone()),
            expertos: Valor::nulo(m.clone()),
            expertos_usados: Valor::nulo(m),
        },
        Ok(g) => {
            let f = Fuente {
                archivo: g.ruta.clone(),
                sha256: g.sha256.clone(),
            };
            let de = |v: Option<u32>, nombre: &str| match v {
                Some(v) => Valor::de(v, &f, "gguf", Some(nombre)),
                None => Valor::nulo(format!("el GGUF no trae {nombre}")),
            };
            ModeloCal {
                capas: de(Some(g.capas), "block_count"),
                n_embd: de(Some(g.n_embd), "embedding_length"),
                expertos: de(g.expertos, "expert_count"),
                expertos_usados: de(g.expertos_usados, "expert_used_count"),
            }
        }
    }
}

/// Arma la calibracion desde los archivos bajo `raiz`.
pub fn calibrar(raiz: &Path, gguf: Result<InfoGguf, String>) -> Calibracion {
    let mut nodos = BTreeMap::new();
    nodos.insert(
        "principal".to_string(),
        rendimiento(
            raiz,
            "DESKTOP-3HOB43F",
            "A",
            &[
                ("principal-A.json", Tipo::Bench),
                ("principal-resumen-a.json", Tipo::Resumen("A")),
            ],
        ),
    );
    nodos.insert(
        "melina".to_string(),
        rendimiento(raiz, "MELINA", "D", &[("melina-D.json", Tipo::Bench)]),
    );
    let mut configs = BTreeMap::new();
    for (clave, config, candidatos) in [
        (
            "B_maximo",
            "B",
            vec![
                ("principal-B-b.json", Tipo::Bench),
                ("principal-resumen-b.json", Tipo::Resumen("B")),
            ],
        ),
        (
            "B_original",
            "B",
            vec![
                ("principal-B-a.json", Tipo::Bench),
                ("principal-resumen-a.json", Tipo::Resumen("B")),
            ],
        ),
        (
            "C",
            "C",
            vec![
                ("principal-C.json", Tipo::Bench),
                ("principal-resumen-a.json", Tipo::Resumen("C")),
            ],
        ),
    ] {
        configs.insert(
            clave.to_string(),
            rendimiento(raiz, "DESKTOP-3HOB43F", config, &candidatos),
        );
    }
    let mut rtts = BTreeMap::new();
    for (direccion, prefijo) in [
        ("principal_a_melina", "principal"),
        ("melina_a_principal", "melina"),
    ] {
        for (condicion, archivo) in [
            ("a_frio", "ping-frio-a"),
            ("a_caliente", "ping-caliente-a"),
            ("b_frio", "ping-frio-b"),
            ("b_caliente", "ping-caliente-b"),
        ] {
            // Los calientes de la principal son JSON; los demas, texto.
            let ext = if prefijo == "principal" && condicion.ends_with("caliente") {
                "json"
            } else {
                "txt"
            };
            rtts.insert(
                format!("{direccion}__{condicion}"),
                rtt(
                    raiz,
                    &format!("{prefijo}-{archivo}.{ext}"),
                    direccion,
                    condicion,
                ),
            );
        }
    }
    let (rend_sesion, rtt_sesion, bw_sesion) = sesion(raiz);
    configs.extend(rend_sesion);
    rtts.insert("principal_a_melina__sesion".to_string(), rtt_sesion);
    let tg_melina = nodos["melina"].ms_token_tg.clone();
    Calibracion {
        version: 1,
        criterios: vec![
            format!(
                "rafaga: muestras de RTT > {UMBRAL_RAFAGA_MS} ms separadas por {HUECO_RAFAGA} paquetes o menos"
            ),
            "p95: valor ordenado en la posicion round(0,95*(n-1)) (definicion de T0.7)".to_string(),
            "ms por token: 1000 / (tokens por segundo medidos)".to_string(),
        ],
        nodos,
        configs,
        modelo: modelo(gguf),
        t05_generada: fase_t05(raiz, "fase_generada"),
        t05_prompt: fase_t05(raiz, "fase_prompt"),
        lote: lote(raiz, &tg_melina),
        rtt: rtts,
        ancho_banda_mbps: BTreeMap::from([("sesion_nodo_a_principal".to_string(), bw_sesion)]),
    }
}

/// Escribe `calibracion.json` en `ruta` y devuelve los valores nulos con su motivo.
pub fn escribir(cal: &Calibracion, ruta: &Path) -> Result<Vec<String>, String> {
    let texto = serde_json::to_string_pretty(cal).map_err(|e| e.to_string())?;
    if let Some(p) = ruta.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    std::fs::write(ruta, format!("{texto}\n")).map_err(|e| format!("{}: {e}", ruta.display()))?;
    Ok(nulos(
        &serde_json::to_value(cal).map_err(|e| e.to_string())?,
    ))
}

/// Recorre el JSON y lista cada `valor: null` con su ruta y su motivo.
pub fn nulos(j: &Json) -> Vec<String> {
    fn rec(j: &Json, ruta: &str, salida: &mut Vec<String>) {
        if let Json::Object(m) = j {
            if m.contains_key("valor") && m.contains_key("motivo") {
                let motivo = m["motivo"].as_str().unwrap_or("sin motivo");
                // "no aplica" no es un dato que falte.
                if m["valor"].is_null() && !motivo.starts_with("no aplica") {
                    salida.push(format!("{ruta}: {motivo}"));
                }
                return;
            }
            for (k, v) in m {
                rec(v, &format!("{ruta}/{k}"), salida);
            }
        } else if let Json::Array(a) = j {
            for (i, v) in a.iter().enumerate() {
                rec(v, &format!("{ruta}[{i}]"), salida);
            }
        }
    }
    let mut v = Vec::new();
    rec(j, "", &mut v);
    v
}

pub fn leer_calibracion(ruta: &Path) -> Result<Calibracion, String> {
    let t = std::fs::read_to_string(ruta).map_err(|e| {
        format!(
            "no se pudo leer {}: {e}; correr antes `dei simular calibrar`",
            ruta.display()
        )
    })?;
    serde_json::from_str(&t)
        .map_err(|e| format!("{} no es una calibracion valida: {e}", ruta.display()))
}

/// Ruta por defecto de la calibracion.
pub fn ruta_por_defecto(raiz: &Path) -> PathBuf {
    raiz.join("sim").join("calibracion.json")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn escribir_archivo(raiz: &Path, rel: &str, contenido: &str) {
        let ruta = raiz.join(rel);
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(ruta, contenido).unwrap();
    }

    fn bench(pp: f64, tg: f64) -> String {
        format!(
            r#"[{{"n_prompt":512,"n_gen":0,"avg_ts":{pp}}},{{"n_prompt":0,"n_gen":128,"avg_ts":{tg}}}]"#
        )
    }

    #[test]
    fn calibrar_con_archivos_sinteticos_trae_ruta_y_sha256_y_deja_null_lo_que_falta() {
        let d = tempfile::tempdir().unwrap();
        escribir_archivo(
            d.path(),
            "docs/benchmarks/crudos-rpc/principal-A.json",
            &bench(80.0, 20.0),
        );
        escribir_archivo(
            d.path(),
            "docs/benchmarks/crudos-rpc/principal-resumen-a.json",
            r#"{"configs":[{"config":"B","pp512_ts":70.0,"tg128_ts":10.0}]}"#,
        );
        escribir_archivo(
            d.path(),
            "docs/benchmarks/crudos-rpc/principal-ping-caliente-b.json",
            r#"{"muestras_ms":[5,6,7,8,300,250,6,5]}"#,
        );
        let cal = calibrar(d.path(), Err("sin modelo".to_string()));
        let a = &cal.nodos["principal"];
        assert_eq!(a.pp512_ts.valor, Some(80.0));
        assert_eq!(a.ms_token_tg.valor, Some(50.0));
        assert_eq!(
            a.pp512_ts.archivo.as_deref(),
            Some("docs/benchmarks/crudos-rpc/principal-A.json")
        );
        assert_eq!(a.pp512_ts.sha256.as_ref().map(String::len), Some(64));
        // B original sale del resumen y lo dice.
        let b = &cal.configs["B_original"];
        assert_eq!(b.tg128_ts.valor, Some(10.0));
        assert_eq!(b.tg128_ts.origen.as_deref(), Some("resumen"));
        // MELINA no tiene archivo: null con motivo.
        let m = &cal.nodos["melina"];
        assert_eq!(m.pp512_ts.valor, None);
        assert!(
            m.pp512_ts
                .motivo
                .as_deref()
                .unwrap()
                .contains("melina-D.json")
        );
        assert!(cal.modelo.capas.valor.is_none());
        // Ping en caliente: lista, mediana y una rafaga con su pico y duracion.
        let r = &cal.rtt["principal_a_melina__b_caliente"];
        assert_eq!(r.lista_ms.valor.as_ref().map(Vec::len), Some(8));
        let rafagas = r.rafagas.valor.as_ref().unwrap();
        assert_eq!(rafagas.len(), 1);
        assert_eq!(
            (rafagas[0].pico_ms, rafagas[0].duracion_paquetes),
            (300.0, 2)
        );
        // Todo valor con dato trae sha256; todo null trae motivo.
        let j = serde_json::to_value(&cal).unwrap();
        assert!(!nulos(&j).is_empty());
        fn revisar(j: &Json) {
            if let Json::Object(m) = j {
                if m.contains_key("valor") && m.contains_key("sha256") {
                    if m["valor"].is_null() {
                        assert!(m["motivo"].is_string());
                    } else {
                        assert!(m["archivo"].is_string() && m["sha256"].is_string());
                    }
                } else {
                    m.values().for_each(revisar);
                }
            } else if let Json::Array(a) = j {
                a.iter().for_each(revisar);
            }
        }
        revisar(&j);
    }

    #[test]
    fn calibrar_lee_m3_m4_ping_e_iperf3_de_la_sesion_con_ruta_y_sha256() {
        let d = tempfile::tempdir().unwrap();
        escribir_archivo(
            d.path(),
            ARCHIVO_SESION,
            r#"{"principal":{"m3":{"tg_mediana_tok_s":16.0,"pp_mediana_tok_s":80.0},
                "m4":{"tg_mediana_tok_s":20.0,"pp_mediana_tok_s":100.0},
                "m5":{"mediana_inverso":170.8},
                "ping-200":{"mediana_ms":5,"p95_ms":7}}}"#,
        );
        let cal = calibrar(d.path(), Err("sin modelo".to_string()));
        let m3 = &cal.configs["M3_sesion"];
        assert_eq!(m3.tg128_ts.valor, Some(16.0));
        assert_eq!(m3.pp512_ts.valor, Some(80.0));
        assert!((m3.ms_token_tg.valor.unwrap() - 62.5).abs() < 1e-9);
        assert_eq!(cal.configs["M4_sesion"].tg128_ts.valor, Some(20.0));
        assert_eq!(m3.tg128_ts.archivo.as_deref(), Some(ARCHIVO_SESION));
        assert_eq!(m3.tg128_ts.sha256.as_ref().map(String::len), Some(64));
        let r = &cal.rtt["principal_a_melina__sesion"];
        assert_eq!(r.mediana_ms.valor, Some(5.0));
        assert_eq!(r.p95_ms.sha256.as_ref().map(String::len), Some(64));
        let bw = &cal.ancho_banda_mbps["sesion_nodo_a_principal"];
        assert_eq!(bw.valor, Some(170.8));
        assert_eq!(bw.archivo.as_deref(), Some(ARCHIVO_SESION));
        // sin el archivo: null con motivo, no un error
        let vacio = tempfile::tempdir().unwrap();
        let c = calibrar(vacio.path(), Err("sin modelo".to_string()));
        assert!(c.configs["M3_sesion"].tg128_ts.motivo.is_some());
        assert!(
            c.ancho_banda_mbps["sesion_nodo_a_principal"]
                .valor
                .is_none()
        );
    }

    #[test]
    fn sin_lista_cruda_el_rtt_sale_del_resumen() {
        let d = tempfile::tempdir().unwrap();
        escribir_archivo(
            d.path(),
            ARCHIVO_RPC,
            r#"{"ping":{"principal_a_melina":{"a_frio":{"mediana_ms":75,"p95_ms":141}}}}"#,
        );
        let r = rtt(d.path(), "no-existe.txt", "principal_a_melina", "a_frio");
        assert_eq!(r.mediana_ms.valor, Some(75.0));
        assert_eq!(r.mediana_ms.origen.as_deref(), Some("resumen"));
        assert!(r.lista_ms.valor.is_none() && r.lista_ms.motivo.is_some());
    }

    #[test]
    fn parsea_los_formatos_de_ping() {
        let es = "Respuesta desde 1.2.3.4: bytes=32 tiempo=72ms TTL=128\nRespuesta desde 1.2.3.4: bytes=32 tiempo<1m TTL=128\nTiempo de espera agotado.\n";
        assert_eq!(parsear_ping(es), vec![72.0, 1.0]);
        assert_eq!(
            parsear_ping("Success 8\nTimedOut\nSuccess 12\n"),
            vec![8.0, 12.0]
        );
        assert_eq!(parsear_ping(r#"{"muestras_ms":[1,2]}"#), vec![1.0, 2.0]);
    }

    #[test]
    fn decodifica_utf16_con_bom() {
        let mut b = vec![0xFF, 0xFE];
        for u in "tiempo=9ms".encode_utf16() {
            b.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(parsear_ping(&decodificar(&b)), vec![9.0]);
    }

    #[test]
    fn rafagas_agrupan_con_hueco_y_separan_las_lejanas() {
        let mut l = vec![5.0; 40];
        for (i, v) in [(2, 259.0), (7, 60.0), (8, 70.0), (30, 80.0)] {
            l[i] = v;
        }
        let r = detectar_rafagas(&l, 50.0, 5);
        assert_eq!(r.len(), 2);
        assert_eq!(
            (r[0].inicio_indice, r[0].duracion_paquetes, r[0].pico_ms),
            (2, 7, 259.0)
        );
        assert_eq!(r[1].duracion_paquetes, 1);
    }

    #[test]
    fn mediana_y_p95_siguen_la_definicion_de_t07() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(mediana_y_p95(&v), Some((50.5, 95.0)));
        assert_eq!(mediana_y_p95(&[]), None);
    }
}
