// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Modelos muy esparsos (T0.8d): `dei simular esparsos`. Corre los escenarios de
//! `sim/escenarios/esparsos.toml` y escribe `simulacion-esparsos.{json,md}`.
//!
//! Cuatro cosas, todas con la logica de `grande.rs`:
//! 1. Escenarios de gpt-oss-120b y Qwen3-Next con nodos de 11 GB, solos ("11gb") o con un nodo
//!    GPU supuesto en la mezcla, colocado por RAM ("gpu-ram") o por ancho de banda ("gpu-bw").
//! 2. El desglose ms/token = computo + red + otros contra el piso (bytes activos / BW de la
//!    principal).
//! 3. El hueco del simulador en Qwen3-235B y GLM-4.5-Air (las dos mezclas de T0.8b).
//! 4. El contraste de los bytes activos de Qwen3-30B-A3B con los del GGUF medido en T0.8c.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::calibracion::{leer_calibracion, ruta_por_defecto};
use super::gguf::Costos;
use super::grande::{
    self, Carga, Colocacion, Consulta, META_TOK_S, NodoGrande, RedGrande, ResultadoAnillo,
};
use super::grande_cmd::{
    ConsultaToml, EntradaArchivo, NodosToml, PerfilGguf, RedToml, armar_nodos, dispersion,
    escribir, leer_toml, sha,
};
use super::perfil::{self, Perfil};
use crate::rutas;

// ---------------------------------------------------------------- escenario

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EsparsosToml {
    /// Ids de `sim/modelos/<id>.toml`.
    pub modelos: Vec<String>,
    pub corridas: u32,
    /// Latencia fija por token, en ms (SUPUESTO: 0).
    pub a_ms: f64,
    pub consulta: ConsultaToml,
    pub nodos: NodosToml,
    pub gpu: GpuToml,
    pub red: RedToml,
    pub anillo: AnilloEsp,
    pub prediccion: PrediccionToml,
    pub hueco: HuecoToml,
    pub contraste: ContrasteToml,
}

/// Nodo con GPU (SUPUESTO: tipo RTX 3060, no medido).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuToml {
    pub ram_util_gb: f64,
    pub bw_gb_s: f64,
    pub tflops_prefill: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnilloEsp {
    /// Nodos extra sobre el minimo de cada mezcla.
    pub n_extra: Vec<usize>,
    /// Tamanos de anillo que se simulan siempre (si no entra, la fila lo dice).
    pub n_fijos: Vec<usize>,
    pub tope_busqueda: usize,
}

/// Prediccion registrada antes de simular (ver docs/specs/T0.8d-perfiles-esparsos.md).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrediccionToml {
    pub modelo: String,
    pub n: usize,
    pub rtt_ms: f64,
    pub ancho_banda_mbps: f64,
    /// tok/s p50 minimo con nodos de 11 GB.
    pub tok_s_minimo_cpu: f64,
    /// tok/s p50 minimo con 1 nodo GPU y colocacion por BW.
    pub tok_s_minimo_gpu_bw: f64,
    /// Debajo de esto (tok/s) el problema esta en el simulador, no en el modelo.
    pub tok_s_umbral_simulador: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HuecoToml {
    pub modelos: Vec<String>,
    pub rtt_ms: f64,
    pub ancho_banda_mbps: f64,
    /// Prediccion: red + otros explican al menos esta fraccion de la diferencia con el piso.
    pub explicado_minimo: f64,
    /// Prediccion: si el computo solo queda por debajo de esta fraccion del piso hay un error de
    /// bytes o de BW.
    pub computo_sobre_piso_minimo: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContrasteToml {
    /// Id del perfil de `sim/modelos/`.
    pub perfil: String,
    /// Cabecera del GGUF leida con `dei simular gguf --destino`.
    pub gguf: String,
    /// JSON de T0.8c con los bytes activos medidos.
    pub medido: String,
    pub umbral_pct: f64,
}

// ---------------------------------------------------------------- informe

#[derive(Debug, Serialize)]
pub struct InformeEsparsos {
    pub tarea: String,
    pub semilla: u64,
    pub corridas: u32,
    pub commit: String,
    pub entradas: Vec<EntradaArchivo>,
    pub meta_tok_s: f64,
    pub nodos: Vec<NodoGrande>,
    pub dispersion_rtt_p95_sobre_mediana: f64,
    pub piso_bw_gb_s: f64,
    pub contraste_qwen30b: Contraste,
    pub perfiles: Vec<PerfilEsparso>,
    pub minimos: Vec<Minimo>,
    pub filas: Vec<FilaEsparsa>,
    pub prediccion: PrediccionResultado,
    pub hueco: Vec<FilaHueco>,
    pub supuestos: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PerfilEsparso {
    pub nombre: String,
    pub url: String,
    pub sha256_config: String,
    pub capas: u32,
    pub expertos: u32,
    pub usados: u32,
    pub parametros: f64,
    pub parametros_activos: f64,
    pub bytes_totales: f64,
    pub bytes_activos: f64,
    pub bits_expertos: f64,
    pub bits_resto: f64,
    /// "supuesto", "medido: ..." o "supuesto: el del GGUF de OLMoE".
    pub bits_origen: String,
    pub kv_por_pedido_bytes: f64,
    pub nota: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Minimo {
    pub modelo: String,
    pub mezcla: String,
    pub n_minimo: Option<usize>,
    pub capas_en_gpu: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Compacto {
    pub tok_s_p50: f64,
    pub tok_s_p95: f64,
    pub margen_p50_tok_s: f64,
    pub ms_token_p50: f64,
    pub computo_ms: f64,
    pub rtt_ms: f64,
    pub bytes_ms: f64,
    pub otros_ms: f64,
    pub piso_ms: f64,
    pub computo_sobre_piso: f64,
    pub saltos: u32,
    pub prefill_ms: f64,
    pub consulta_ms: f64,
}

impl Compacto {
    fn de(r: &ResultadoAnillo) -> Self {
        Self {
            tok_s_p50: r.tok_s_p50,
            tok_s_p95: r.tok_s_p95,
            margen_p50_tok_s: r.margen_p50_tok_s,
            ms_token_p50: r.ms_por_token.p50,
            computo_ms: r.computo_ms,
            rtt_ms: r.rtt_ms,
            bytes_ms: r.bytes_ms,
            otros_ms: r.otros_ms,
            piso_ms: r.piso_ms,
            computo_sobre_piso: r.computo_ms / r.piso_ms,
            saltos: r.saltos,
            prefill_ms: r.prefill_ms,
            consulta_ms: r.consulta_ms,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct FilaEsparsa {
    pub modelo: String,
    /// "11gb", "gpu-ram" o "gpu-bw".
    pub mezcla: String,
    pub n: usize,
    pub n_minimo: Option<usize>,
    pub rtt_ms: f64,
    pub ancho_banda_mbps: f64,
    pub capas_en_gpu: Option<u32>,
    pub resultado: Option<Compacto>,
    pub motivo: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PrediccionResultado {
    pub modelo: String,
    pub n: usize,
    pub rtt_ms: f64,
    pub ancho_banda_mbps: f64,
    pub tok_s_cpu: Option<f64>,
    pub tok_s_gpu_bw: Option<f64>,
    pub tok_s_minimo_cpu: f64,
    pub tok_s_minimo_gpu_bw: f64,
    pub cumple_cpu: bool,
    pub cumple_gpu_bw: bool,
    pub tok_s_umbral_simulador: f64,
    /// `tok/s` con nodos de 11 GB por debajo del umbral: el problema seria del simulador.
    pub bajo_el_umbral: bool,
}

/// Hueco entre el tok/s simulado y el piso en un escenario de T0.8b.
#[derive(Debug, Serialize)]
pub struct FilaHueco {
    pub modelo: String,
    /// "mixta" (principal, MELINA y chicos) o "11gb".
    pub mezcla: String,
    pub n: usize,
    pub tok_s_p50: f64,
    pub tok_s_piso: f64,
    pub piso_ms: f64,
    pub computo_ms: f64,
    pub red_ms: f64,
    pub otros_ms: f64,
    pub total_ms: f64,
    pub hueco_ms: f64,
    pub exceso_computo_ms: f64,
    pub explicado_por_red_y_otros: f64,
    pub computo_sobre_piso: f64,
    /// BW efectiva del computo: bytes activos / computo, en GB/s.
    pub bw_efectiva_gb_s: f64,
    pub cumple_explicado: bool,
    pub cumple_computo: bool,
}

#[derive(Debug, Serialize)]
pub struct Contraste {
    pub perfil: String,
    pub gguf_archivo: String,
    pub gguf_sha256: String,
    /// Bytes activos por token que tenia el perfil en T0.8b (bits del GGUF de OLMoE en todo).
    pub perfil_t08b_bytes: f64,
    /// Con los bits por clase del perfil actual (medidos en el GGUF).
    pub perfil_actual_bytes: f64,
    /// Lo medido en T0.8c: todos los tensores salvo expertos + k/E de expertos (cuenta toda la
    /// tabla de embedding y las normas).
    pub gguf_t08c_bytes: f64,
    /// Lo mismo con la convencion del perfil: sin embedding ni normas.
    pub gguf_convencion_perfil_bytes: f64,
    pub embedding_bytes: f64,
    pub dif_t08b_vs_t08c_pct: f64,
    pub dif_t08b_vs_convencion_pct: f64,
    pub dif_actual_vs_convencion_pct: f64,
    pub umbral_pct: f64,
    /// Con la comparacion literal (T0.8b contra T0.8c).
    pub supera_umbral_literal: bool,
    /// Con la misma convencion en los dos lados.
    pub supera_umbral_misma_convencion: bool,
}

// ---------------------------------------------------------------- calculo

const GB: f64 = 1e9;

fn bits_de(p: &Perfil, bits_por_defecto: f64) -> (f64, f64, String) {
    match &p.bits {
        Some(b) => (b.expertos, b.resto, b.origen.clone()),
        None => (
            bits_por_defecto,
            bits_por_defecto,
            "supuesto: el del GGUF de OLMoE en todos los tensores".to_string(),
        ),
    }
}

/// Bytes activos de un GGUF leido (convencion del perfil: sin embedding ni normas) y con ellos
/// (como T0.8c).
fn bytes_activos_gguf(c: &Costos, k: u32, e: u32) -> (f64, f64) {
    let convencion = grande::bytes_activos(c, k, e);
    let otros: f64 = c.capas.iter().map(|l| l.otros.bytes).sum::<f64>() + c.otros.bytes;
    (convencion, convencion + c.embedding.bytes + otros)
}

fn contraste(
    raiz: &Path,
    t: &ContrasteToml,
    g: &PerfilGguf,
    entradas: &mut Vec<EntradaArchivo>,
) -> Result<Contraste, String> {
    let ruta_perfil = raiz.join("sim/modelos").join(format!("{}.toml", t.perfil));
    let p = perfil::cargar(&ruta_perfil)?;
    let ruta_gguf = raiz.join(&t.gguf);
    let q: PerfilGguf = serde_json::from_str(
        &std::fs::read_to_string(&ruta_gguf)
            .map_err(|e| format!("{}: {e}", ruta_gguf.display()))?,
    )
    .map_err(|e| format!("{}: {e}", ruta_gguf.display()))?;
    let ruta_medido = raiz.join(&t.medido);
    let medido: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&ruta_medido)
            .map_err(|e| format!("{}: {e}", ruta_medido.display()))?,
    )
    .map_err(|e| format!("{}: {e}", ruta_medido.display()))?;
    let t08c = medido["bytes_activos_por_token"]["activos"]
        .as_f64()
        .ok_or("T0.8c: falta bytes_activos_por_token.activos")?;
    entradas.push(sha(&ruta_gguf, raiz)?);
    entradas.push(sha(&ruta_medido, raiz)?);
    let (convencion, con_embedding) = bytes_activos_gguf(&q.costos, p.usados, p.expertos);
    // El numero que dejo T0.8c se reconstruye desde la cabecera: si no coincide, algo cambio.
    if (con_embedding - t08c).abs() / t08c > 1e-3 {
        return Err(format!(
            "la cabecera da {con_embedding} bytes activos con embedding y T0.8c midio {t08c}"
        ));
    }
    let antes = grande::bytes_activos(
        &p.costos_con_bits(g.bits_por_peso, g.bits_por_peso),
        p.usados,
        p.expertos,
    );
    let ahora = grande::bytes_activos(&p.costos(g.bits_por_peso), p.usados, p.expertos);
    let pct = |a: f64, b: f64| (a - b) / b * 100.0;
    let (d_c, d_k, d_a) = (
        pct(antes, t08c),
        pct(antes, convencion),
        pct(ahora, convencion),
    );
    Ok(Contraste {
        perfil: p.nombre.clone(),
        gguf_archivo: q.archivo.clone(),
        gguf_sha256: q.sha256.clone(),
        perfil_t08b_bytes: antes,
        perfil_actual_bytes: ahora,
        gguf_t08c_bytes: t08c,
        gguf_convencion_perfil_bytes: convencion,
        embedding_bytes: q.costos.embedding.bytes,
        dif_t08b_vs_t08c_pct: d_c,
        dif_t08b_vs_convencion_pct: d_k,
        dif_actual_vs_convencion_pct: d_a,
        umbral_pct: t.umbral_pct,
        supera_umbral_literal: d_c.abs() > t.umbral_pct,
        supera_umbral_misma_convencion: d_k.abs() > t.umbral_pct,
    })
}

/// Nodos de una mezcla con `n` nodos. "11gb": todos iguales; "gpu-*": el GPU primero.
fn armar_mezcla(mezcla: &str, n: usize, n11: &NodoGrande, gpu: &NodoGrande) -> Vec<NodoGrande> {
    (0..n)
        .map(|i| {
            if mezcla != "11gb" && i == 0 {
                gpu.clone()
            } else {
                let mut c = n11.clone();
                c.nombre = format!("nodo11_{i}");
                c
            }
        })
        .collect()
}

fn colocacion_de(mezcla: &str) -> Colocacion {
    if mezcla == "gpu-bw" {
        Colocacion::PorBw
    } else {
        Colocacion::PorRam
    }
}

pub fn esparsos_comando(
    escenario: Option<std::path::PathBuf>,
    docs: Option<std::path::PathBuf>,
    semilla: u64,
) -> Result<(), String> {
    let raiz = rutas::raiz_repo()?;
    let ruta_esc = escenario.unwrap_or_else(|| raiz.join("sim/escenarios/esparsos.toml"));
    let docs = rutas::carpeta_docs(docs.as_deref())?;
    let informe = generar(&raiz, &ruta_esc, semilla)?;
    let json = serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())? + "\n";
    let md = markdown(&informe);
    for (ext, texto) in [("json", json), ("md", md)] {
        let ruta = docs.join(format!("simulacion-esparsos.{ext}"));
        escribir(&ruta, &texto)?;
        println!("escrito {}", ruta.display());
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub fn generar(raiz: &Path, ruta_esc: &Path, semilla: u64) -> Result<InformeEsparsos, String> {
    let t: EsparsosToml = leer_toml(ruta_esc)?;
    let ruta_cal = ruta_por_defecto(raiz);
    let cal = leer_calibracion(&ruta_cal)?;
    let ruta_gguf = raiz.join("sim/modelos/olmoe-gguf.json");
    let g: PerfilGguf = serde_json::from_str(
        &std::fs::read_to_string(&ruta_gguf)
            .map_err(|e| format!("{}: {e}", ruta_gguf.display()))?,
    )
    .map_err(|e| format!("{}: {e}", ruta_gguf.display()))?;
    let k_cal = cal
        .modelo
        .expertos_usados
        .valor
        .ok_or("la calibracion no tiene expertos_usados")?;
    let e_cal = cal
        .modelo
        .expertos
        .valor
        .ok_or("la calibracion no tiene expertos")?;
    let nodos = armar_nodos(&cal, &g.costos, k_cal, e_cal, &t.nodos, t.a_ms)?;
    let (disp, _) = dispersion(&cal);
    let consulta = Consulta {
        prompt: t.consulta.prompt,
        respuesta: t.consulta.respuesta,
    };
    let contexto = t.consulta.prompt + t.consulta.respuesta;
    let n11 = NodoGrande {
        nombre: "nodo11".to_string(),
        ram_util_bytes: t.nodos.ram_total_gb_principal * t.nodos.ram_util_fraccion * GB,
        ..nodos.principal.clone()
    };
    let gpu = grande::nodo_gpu(
        "gpu",
        t.gpu.ram_util_gb,
        t.gpu.bw_gb_s,
        t.gpu.tflops_prefill,
    );
    // Piso: bytes activos / BW de la principal (el nodo de 11 GB sin GPU), en todas las mezclas.
    let bw_piso = n11.bw_bytes_ms;

    let mut entradas = vec![
        sha(ruta_esc, raiz)?,
        sha(&ruta_cal, raiz)?,
        sha(&ruta_gguf, raiz)?,
    ];
    let contraste_qwen = contraste(raiz, &t.contraste, &g, &mut entradas)?;

    let cargar = |id: &str, entradas: &mut Vec<EntradaArchivo>| -> Result<Perfil, String> {
        let ruta = raiz.join("sim/modelos").join(format!("{id}.toml"));
        let p = perfil::cargar(&ruta)?;
        entradas.push(sha(&ruta, raiz)?);
        entradas.push(sha(&ruta.parent().unwrap_or(raiz).join(&p.fuente), raiz)?);
        Ok(p)
    };
    let mut perfiles = Vec::new();
    let mut informe_perfiles = Vec::new();
    for id in &t.modelos {
        let p = cargar(id, &mut entradas)?;
        let c = p.costos(g.bits_por_peso);
        let (be, br, origen) = bits_de(&p, g.bits_por_peso);
        informe_perfiles.push(PerfilEsparso {
            nombre: p.nombre.clone(),
            url: p.url.clone(),
            sha256_config: p.sha256.clone(),
            capas: p.capas,
            expertos: p.expertos,
            usados: p.usados,
            parametros: c.parametros(),
            parametros_activos: grande::params_activos(&c, p.usados, p.expertos),
            bytes_totales: c.bytes(),
            bytes_activos: grande::bytes_activos(&c, p.usados, p.expertos),
            bits_expertos: be,
            bits_resto: br,
            bits_origen: origen,
            kv_por_pedido_bytes: p.kv_bytes_token_capa() * f64::from(contexto) * p.capas as f64,
            nota: p.nota.clone(),
        });
        perfiles.push((p, c));
    }

    // Escenarios: modelo x mezcla x N x red.
    let mezclas = ["11gb", "gpu-ram", "gpu-bw"];
    let mut minimos = Vec::new();
    let mut filas = Vec::new();
    for (p, c) in &perfiles {
        let carga = Carga {
            contexto,
            pedidos: 1,
            kv_token_capa: p.kv_bytes_token_capa(),
        };
        for mezcla in mezclas {
            let col = colocacion_de(mezcla);
            let ring = |n: usize| armar_mezcla(mezcla, n, &n11, &gpu);
            let minimo = (1..=t.anillo.tope_busqueda)
                .find(|&n| grande::colocar(c, &ring(n), &carga, col).is_ok());
            let capas_gpu = |a: &grande::Anillo| {
                (mezcla != "11gb").then(|| {
                    a.nodos
                        .iter()
                        .position(|x| x.nombre == "gpu")
                        .map_or(0, |i| a.reparto[i])
                })
            };
            minimos.push(Minimo {
                modelo: p.nombre.clone(),
                mezcla: mezcla.to_string(),
                n_minimo: minimo,
                capas_en_gpu: minimo
                    .and_then(|n| grande::colocar(c, &ring(n), &carga, col).ok())
                    .and_then(|a| capas_gpu(&a)),
            });
            let mut tamanos: Vec<usize> = t
                .anillo
                .n_extra
                .iter()
                .filter_map(|e| minimo.map(|m| m + e))
                .chain(t.anillo.n_fijos.iter().copied())
                .collect();
            tamanos.sort_unstable();
            tamanos.dedup();
            for n in tamanos {
                let asign = grande::colocar(c, &ring(n), &carga, col);
                for &rtt in &t.red.rtt_ms {
                    for &bw in &t.red.ancho_banda_mbps {
                        let (resultado, motivo, gpu_capas) = match &asign {
                            Err(m) => (None, Some(m.clone()), None),
                            Ok(a) => {
                                let comp = grande::computo_anillo(
                                    c, &a.nodos, &a.reparto, p.usados, p.expertos, t.a_ms,
                                )
                                .con_piso(bw_piso);
                                let red = RedGrande {
                                    rtt_ms: rtt,
                                    dispersion_p95: disp,
                                    ancho_banda_mbps: bw,
                                };
                                let r = grande::simular_anillo(
                                    &comp,
                                    grande::saltos_anillo(&a.reparto),
                                    p.hidden,
                                    &red,
                                    &consulta,
                                    t.corridas,
                                    semilla,
                                );
                                (Some(Compacto::de(&r)), None, capas_gpu(a))
                            }
                        };
                        filas.push(FilaEsparsa {
                            modelo: p.nombre.clone(),
                            mezcla: mezcla.to_string(),
                            n,
                            n_minimo: minimo,
                            rtt_ms: rtt,
                            ancho_banda_mbps: bw,
                            capas_en_gpu: gpu_capas,
                            resultado,
                            motivo,
                        });
                    }
                }
            }
        }
    }

    let prediccion = evaluar_prediccion(&t.prediccion, &filas);
    let hueco = hueco(raiz, &t, &nodos, &g, disp, semilla, &mut entradas)?;
    Ok(InformeEsparsos {
        tarea: "T0.8d".to_string(),
        semilla,
        corridas: t.corridas,
        commit: super::commit_del_repo(raiz),
        entradas,
        meta_tok_s: META_TOK_S,
        nodos: vec![
            nodos.principal.clone(),
            nodos.melina.clone(),
            nodos.chico.clone(),
            n11,
            gpu,
        ],
        dispersion_rtt_p95_sobre_mediana: disp,
        piso_bw_gb_s: bw_piso / 1e6,
        contraste_qwen30b: contraste_qwen,
        perfiles: informe_perfiles,
        minimos,
        filas,
        prediccion,
        hueco,
        supuestos: supuestos(),
    })
}

fn evaluar_prediccion(p: &PrediccionToml, filas: &[FilaEsparsa]) -> PrediccionResultado {
    let buscar = |mezcla: &str| {
        filas
            .iter()
            .find(|f| {
                f.modelo.eq_ignore_ascii_case(&p.modelo)
                    && f.mezcla == mezcla
                    && f.n == p.n
                    && f.rtt_ms == p.rtt_ms
                    && f.ancho_banda_mbps == p.ancho_banda_mbps
            })
            .and_then(|f| f.resultado.as_ref())
            .map(|r| r.tok_s_p50)
    };
    let (cpu, gpu_bw) = (buscar("11gb"), buscar("gpu-bw"));
    PrediccionResultado {
        modelo: p.modelo.clone(),
        n: p.n,
        rtt_ms: p.rtt_ms,
        ancho_banda_mbps: p.ancho_banda_mbps,
        tok_s_cpu: cpu,
        tok_s_gpu_bw: gpu_bw,
        tok_s_minimo_cpu: p.tok_s_minimo_cpu,
        tok_s_minimo_gpu_bw: p.tok_s_minimo_gpu_bw,
        cumple_cpu: cpu.is_some_and(|x| x >= p.tok_s_minimo_cpu),
        cumple_gpu_bw: gpu_bw.is_some_and(|x| x >= p.tok_s_minimo_gpu_bw),
        tok_s_umbral_simulador: p.tok_s_umbral_simulador,
        bajo_el_umbral: cpu.is_some_and(|x| x < p.tok_s_umbral_simulador),
    }
}

/// Reproduce, con `grande.rs`, los escenarios de T0.8b de los modelos con hueco (N minimo, mezcla
/// y 11 GB iguales, `rtt` y `ancho_banda` del escenario) y reparte la diferencia con el piso.
fn hueco(
    raiz: &Path,
    t: &EsparsosToml,
    nodos: &super::grande_cmd::Nodos,
    g: &PerfilGguf,
    disp: f64,
    semilla: u64,
    entradas: &mut Vec<EntradaArchivo>,
) -> Result<Vec<FilaHueco>, String> {
    let contexto = t.consulta.prompt + t.consulta.respuesta;
    let consulta = Consulta {
        prompt: t.consulta.prompt,
        respuesta: t.consulta.respuesta,
    };
    let n11 = NodoGrande {
        nombre: "nodo11".to_string(),
        ram_util_bytes: t.nodos.ram_total_gb_principal * t.nodos.ram_util_fraccion * GB,
        ..nodos.principal.clone()
    };
    let red = RedGrande {
        rtt_ms: t.hueco.rtt_ms,
        dispersion_p95: disp,
        ancho_banda_mbps: t.hueco.ancho_banda_mbps,
    };
    let mut filas = Vec::new();
    for id in &t.hueco.modelos {
        let ruta = raiz.join("sim/modelos").join(format!("{id}.toml"));
        let p = perfil::cargar(&ruta)?;
        entradas.push(sha(&ruta, raiz)?);
        entradas.push(sha(&ruta.parent().unwrap_or(raiz).join(&p.fuente), raiz)?);
        let c = p.costos(g.bits_por_peso);
        let carga = Carga {
            contexto,
            pedidos: 1,
            kv_token_capa: p.kv_bytes_token_capa(),
        };
        let (pr, me, ch) = (&nodos.principal, &nodos.melina, &nodos.chico);
        for mezcla in ["mixta", "11gb"] {
            let (a, b, d) = if mezcla == "mixta" {
                (pr, me, ch)
            } else {
                (&n11, &n11, &n11)
            };
            let Some(minimo) = grande::nodos_minimos(&c, a, b, d, &carga, t.anillo.tope_busqueda)
            else {
                continue;
            };
            // Como T0.8b: N = max(minimo, 3).
            let n = minimo.max(3);
            let ring = grande::mezcla(n, a, b, d);
            let rep = grande::asignar(&c, &ring, &carga)?;
            let comp = grande::computo_anillo(&c, &ring, &rep, p.usados, p.expertos, t.a_ms)
                .con_piso(n11.bw_bytes_ms);
            let r = grande::simular_anillo(
                &comp,
                grande::saltos_anillo(&rep),
                p.hidden,
                &red,
                &consulta,
                t.corridas,
                semilla,
            );
            let total = r.ms_por_token.media;
            let hueco_ms = total - r.piso_ms;
            let red_ms = r.rtt_ms + r.bytes_ms;
            let explicado = (red_ms + r.otros_ms) / hueco_ms;
            filas.push(FilaHueco {
                modelo: p.nombre.clone(),
                mezcla: mezcla.to_string(),
                n,
                tok_s_p50: r.tok_s_p50,
                tok_s_piso: 1000.0 / r.piso_ms,
                piso_ms: r.piso_ms,
                computo_ms: r.computo_ms,
                red_ms,
                otros_ms: r.otros_ms,
                total_ms: total,
                hueco_ms,
                exceso_computo_ms: r.computo_ms - r.piso_ms,
                explicado_por_red_y_otros: explicado,
                computo_sobre_piso: r.computo_ms / r.piso_ms,
                bw_efectiva_gb_s: comp.bytes_activos / r.computo_ms / 1e6,
                cumple_explicado: explicado >= t.hueco.explicado_minimo,
                cumple_computo: r.computo_ms / r.piso_ms >= t.hueco.computo_sobre_piso_minimo,
            });
        }
    }
    Ok(filas)
}

fn supuestos() -> Vec<String> {
    [
        "Nodo GPU (RTX 3060): 11 GB utiles, 360 GB/s, 12 TFLOPS de prefill. SUPUESTO, no medido.",
        "gpt-oss-120b: expertos a 4,25 bits (MXFP4 nativo) y resto a 8,5 bits (Q8_0). SUPUESTO.",
        "Qwen3-Next: bits del GGUF de OLMoE en todo (SUPUESTO). Es el piso ideal: llama.cpp en CPU rinde hoy ~5x menos (issue ggml-org/llama.cpp#19480) y la atencion lineal pide operaciones nuevas.",
        "Los nodos de 11 GB tienen la velocidad de la principal (ajustada con T0.7/T0.4); el chico de 8 GB es 0,5x MELINA (SUPUESTO de T0.8b).",
        "La salida va en el ultimo nodo del anillo (tambien con colocacion por BW): un nodo lento puede cargar con la matriz de salida.",
        "Anillo de capas: N saltos de RTT/2 por token (SUPUESTO de T0.8b). Sin pipeline entre tokens de un mismo pedido.",
        "Sin calidad medida, sin saltear expertos, un solo pedido.",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect()
}

// ---------------------------------------------------------------- markdown

fn f1(x: f64) -> String {
    format!("{x:.1}")
}

pub fn markdown(i: &InformeEsparsos) -> String {
    use std::fmt::Write as _;
    let mut m = String::new();
    let _ = writeln!(m, "# Simulación de modelos muy esparsos (T0.8d)\n");
    let _ = writeln!(
        m,
        "Semilla {} · {} corridas · commit `{}` · meta {} tok/s por pedido. Solo hechos y supuestos marcados; la interpretación va en docs/reportes/T0.8d.md.\n",
        i.semilla, i.corridas, i.commit, i.meta_tok_s
    );
    let _ = writeln!(m, "## Entradas (sha256)\n\n| archivo | sha256 |\n|---|---|");
    for e in &i.entradas {
        let _ = writeln!(
            m,
            "| `{}` | `{}` |",
            e.ruta,
            &e.sha256[..16.min(e.sha256.len())]
        );
    }
    let _ = writeln!(
        m,
        "\n## Nodos\n\nPiso = bytes activos / BW de la principal ({:.2} GB/s), en todas las mezclas.\n\n| nodo | BW (GB/s) | GFLOPS | RAM útil (GB) | origen |\n|---|---|---|---|---|",
        i.piso_bw_gb_s
    );
    for n in &i.nodos {
        let _ = writeln!(
            m,
            "| {} | {:.2} | {:.1} | {:.2} | {} |",
            n.nombre,
            n.bw_bytes_ms / 1e6,
            n.flops_ms / 1e6,
            n.ram_util_bytes / 1e9,
            n.origen
        );
    }
    let c = &i.contraste_qwen30b;
    let _ = writeln!(
        m,
        "\n## Contraste: bytes activos de {} contra el GGUF medido\n\nGGUF `{}` (sha256 `{}`), leído de la cabecera.\n\n| cifra | bytes activos (GB) | diferencia |\n|---|---|---|\n| perfil de T0.8b (bits de OLMoE en todo) | {:.4} | {:+.1} % contra T0.8c; {:+.1} % contra la convención del perfil |\n| GGUF según T0.8c (cuenta la tabla de embedding, {:.3} GB, y las normas) | {:.4} | — |\n| GGUF con la convención del perfil (sin embedding ni normas) | {:.4} | — |\n| perfil actual (bits por clase medidos en el GGUF) | {:.4} | {:+.2} % contra la convención del perfil |\n\nUmbral {} %: comparación literal (T0.8b contra T0.8c) **{}**; con la misma convención en los dos lados **{}**.",
        c.perfil,
        c.gguf_archivo,
        c.gguf_sha256,
        c.perfil_t08b_bytes / GB,
        c.dif_t08b_vs_t08c_pct,
        c.dif_t08b_vs_convencion_pct,
        c.embedding_bytes / GB,
        c.gguf_t08c_bytes / GB,
        c.gguf_convencion_perfil_bytes / GB,
        c.perfil_actual_bytes / GB,
        c.dif_actual_vs_convencion_pct,
        c.umbral_pct,
        if c.supera_umbral_literal {
            "lo supera"
        } else {
            "no lo supera"
        },
        if c.supera_umbral_misma_convencion {
            "lo supera"
        } else {
            "no lo supera"
        },
    );
    let _ = writeln!(
        m,
        "\n## Perfiles\n\n| modelo | capas | expertos (usados) | parámetros (B) | activos (B) | bytes totales (GB) | bytes activos (GB) | bits expertos / resto | origen de los bits |\n|---|---|---|---|---|---|---|---|---|"
    );
    for p in &i.perfiles {
        let _ = writeln!(
            m,
            "| {} | {} | {} ({}) | {:.2} | {:.2} | {:.1} | {:.3} | {} / {} | {} |",
            p.nombre,
            p.capas,
            p.expertos,
            p.usados,
            p.parametros / 1e9,
            p.parametros_activos / 1e9,
            p.bytes_totales / GB,
            p.bytes_activos / GB,
            p.bits_expertos,
            p.bits_resto,
            p.bits_origen
        );
    }
    let _ = writeln!(
        m,
        "\n## Nodos mínimos\n\n| modelo | mezcla | nodos mínimos | capas en el GPU |\n|---|---|---|---|"
    );
    for x in &i.minimos {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} |",
            x.modelo,
            x.mezcla,
            x.n_minimo.map_or("no entra".into(), |n| n.to_string()),
            x.capas_en_gpu.map_or("—".into(), |n| n.to_string())
        );
    }
    for mezcla in ["11gb", "gpu-ram", "gpu-bw"] {
        let _ = writeln!(
            m,
            "\n## Mezcla «{mezcla}» (tok/s por pedido p50 a 20/50/100 Mbps; desglose en ms/token a 50 Mbps)\n\n| modelo | N | N mín | RTT | tok/s @20 | tok/s @50 | tok/s @100 | p95 @50 | margen p50 @50 | cómputo | red (RTT + bytes) | otros | piso | cómputo / piso | capas GPU | prefill s | nota |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
        );
        let filas: Vec<&FilaEsparsa> = i.filas.iter().filter(|f| f.mezcla == mezcla).collect();
        let mut vistos: Vec<(String, usize, u64)> = Vec::new();
        for f in &filas {
            let clave = (f.modelo.clone(), f.n, f.rtt_ms.to_bits());
            if vistos.contains(&clave) {
                continue;
            }
            vistos.push(clave);
            let con = |bw: f64| {
                filas
                    .iter()
                    .find(|x| {
                        x.modelo == f.modelo
                            && x.n == f.n
                            && x.rtt_ms == f.rtt_ms
                            && x.ancho_banda_mbps == bw
                    })
                    .and_then(|x| x.resultado.as_ref())
            };
            let tok = |r: Option<&Compacto>| {
                r.map_or("—".to_string(), |r| format!("{:.3}", r.tok_s_p50))
            };
            let c50 = con(50.0);
            let _ = writeln!(
                m,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                f.modelo,
                f.n,
                f.n_minimo.map_or("no entra".into(), |n| n.to_string()),
                f.rtt_ms,
                tok(con(20.0)),
                tok(c50),
                tok(con(100.0)),
                c50.map_or("—".into(), |r| format!("{:.3}", r.tok_s_p95)),
                c50.map_or("—".into(), |r| format!("{:+.3}", r.margen_p50_tok_s)),
                c50.map_or("—".into(), |r| f1(r.computo_ms)),
                c50.map_or("—".into(), |r| f1(r.rtt_ms + r.bytes_ms)),
                c50.map_or("—".into(), |r| f1(r.otros_ms)),
                c50.map_or("—".into(), |r| f1(r.piso_ms)),
                c50.map_or("—".into(), |r| format!("{:.2}", r.computo_sobre_piso)),
                f.capas_en_gpu.map_or("—".into(), |n| n.to_string()),
                c50.map_or("—".into(), |r| f1(r.prefill_ms / 1000.0)),
                f.motivo.clone().unwrap_or_default()
            );
        }
    }
    let p = &i.prediccion;
    let _ = writeln!(
        m,
        "\n## Predicción registrada (antes de simular)\n\n{} con {} nodos, RTT {} ms y {} Mbps. Si con nodos de 11 GB da menos de {} tok/s, el problema está en el simulador.\n\n| caso | predicho | simulado (p50) | ¿cumple? |\n|---|---|---|---|\n| nodos de 11 GB | ≥ {} | {} | {} |\n| 1 nodo GPU, colocación por BW | ≥ {} | {} | {} |\n\nPor debajo del umbral del simulador: {}.",
        p.modelo,
        p.n,
        p.rtt_ms,
        p.ancho_banda_mbps,
        p.tok_s_umbral_simulador,
        p.tok_s_minimo_cpu,
        p.tok_s_cpu
            .map_or("no hay fila".into(), |x| format!("{x:.3}")),
        if p.cumple_cpu { "sí" } else { "no" },
        p.tok_s_minimo_gpu_bw,
        p.tok_s_gpu_bw
            .map_or("no hay fila".into(), |x| format!("{x:.3}")),
        if p.cumple_gpu_bw { "sí" } else { "no" },
        if p.bajo_el_umbral { "sí" } else { "no" },
    );
    let _ = writeln!(
        m,
        "\n## Hueco del simulador contra el piso (T0.8b; mismo escenario, RTT y Mbps del TOML)\n\nhueco = ms/token total − piso; red y otros explican `(red + otros) / hueco`; el exceso de cómputo es `cómputo − piso`.\n\n| modelo | mezcla | N | tok/s p50 | tok/s del piso | piso ms | cómputo ms | red ms | otros ms | hueco ms | exceso de cómputo ms | explicado por red + otros | cómputo / piso | BW efectiva (GB/s) |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for h in &i.hueco {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {:.3} | {:.3} | {} | {} | {} | {} | {} | {} | {:.0} % | {:.2} | {:.2} |",
            h.modelo,
            h.mezcla,
            h.n,
            h.tok_s_p50,
            h.tok_s_piso,
            f1(h.piso_ms),
            f1(h.computo_ms),
            f1(h.red_ms),
            f1(h.otros_ms),
            f1(h.hueco_ms),
            f1(h.exceso_computo_ms),
            h.explicado_por_red_y_otros * 100.0,
            h.computo_sobre_piso,
            h.bw_efectiva_gb_s
        );
    }
    let _ = writeln!(m, "\n## Supuestos\n");
    for s in &i.supuestos {
        let _ = writeln!(m, "- {s}");
    }
    m
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// Los archivos del repo con 4 corridas. El mismo archivo de escenario en todas las llamadas:
    /// su ruta entra al JSON.
    fn informes(semillas: &[u64]) -> Vec<InformeEsparsos> {
        let raiz = rutas::raiz_repo().unwrap();
        let t = std::fs::read_to_string(raiz.join("sim/escenarios/esparsos.toml")).unwrap();
        assert!(t.contains("corridas = 2000"));
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("esparsos.toml");
        std::fs::write(&ruta, t.replace("corridas = 2000", "corridas = 4")).unwrap();
        semillas
            .iter()
            .map(|&s| generar(&raiz, &ruta, s).unwrap())
            .collect()
    }

    fn informe(semilla: u64) -> InformeEsparsos {
        informes(&[semilla]).remove(0)
    }

    #[test]
    fn el_desglose_suma_el_total_y_misma_semilla_da_el_mismo_json() {
        let v = informes(&[8, 8, 9]);
        let json = |i: &InformeEsparsos| serde_json::to_string(i).unwrap();
        assert_eq!(json(&v[0]), json(&v[1]));
        assert_ne!(json(&v[0]), json(&v[2]));
        let a = &v[0];
        let r = a.filas.iter().find_map(|f| f.resultado.as_ref()).unwrap();
        let total = 1000.0 / r.tok_s_p50;
        // p50 y media no son iguales con RTT aleatorio: el desglose es de la media.
        assert!(r.computo_ms > 0.0 && r.piso_ms > 0.0 && total > 0.0);
        assert!(!a.hueco.is_empty());
        for h in &a.hueco {
            let suma = h.computo_ms + h.red_ms + h.otros_ms;
            assert!(
                (suma - h.total_ms).abs() < 1e-6,
                "{suma} contra {}",
                h.total_ms
            );
        }
    }

    #[test]
    fn los_escenarios_traen_las_tres_mezclas_y_el_gpu_por_bw_no_pierde_contra_por_ram() {
        let a = informe(8);
        for modelo in ["gpt-oss-120b", "Qwen3-Next-80B-A3B-Instruct"] {
            for mezcla in ["11gb", "gpu-ram", "gpu-bw"] {
                assert!(
                    a.minimos
                        .iter()
                        .any(|x| x.modelo == modelo && x.mezcla == mezcla && x.n_minimo.is_some()),
                    "{modelo} {mezcla}"
                );
            }
            // Con N extra, por BW deja nodos vacios (menos saltos): nunca mas saltos que por RAM.
            for f in a
                .filas
                .iter()
                .filter(|f| f.modelo == modelo && f.mezcla == "gpu-bw")
            {
                let ram = a
                    .filas
                    .iter()
                    .find(|x| {
                        x.modelo == modelo
                            && x.mezcla == "gpu-ram"
                            && x.n == f.n
                            && x.rtt_ms == f.rtt_ms
                            && x.ancho_banda_mbps == f.ancho_banda_mbps
                    })
                    .unwrap();
                if let (Some(b), Some(r)) = (&f.resultado, &ram.resultado) {
                    assert!(b.saltos <= r.saltos, "{modelo} N={}", f.n);
                }
            }
        }
    }

    #[test]
    fn el_contraste_con_el_gguf_reproduce_los_bytes_de_t08c() {
        let a = informe(8);
        let c = &a.contraste_qwen30b;
        assert!((c.gguf_t08c_bytes - 2_094_626_816.0).abs() < 1.0);
        // La tabla de embedding explica la diferencia entre las dos convenciones.
        assert!(c.gguf_t08c_bytes > c.gguf_convencion_perfil_bytes);
        // Con los bits medidos, el perfil queda a menos de 1 % del GGUF (misma convencion).
        assert!(
            c.dif_actual_vs_convencion_pct.abs() < 1.0,
            "{}",
            c.dif_actual_vs_convencion_pct
        );
    }
}
