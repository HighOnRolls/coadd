// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Comandos de T0.8b: `simular gguf`, `simular ruteo` y `simular grande` (lectura de archivos,
//! armado de los escenarios de `sim/escenarios/grande.toml` y escritura del informe).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::calibracion::{Calibracion, leer_calibracion, ruta_por_defecto};
use super::gguf::{self, Costos};
use super::grande::{self, Carga, Consulta, META_TOK_S, NodoGrande, RedGrande, ResultadoAnillo};
use super::perfil::{self, Perfil};
use super::ruteo::{self, FilaRuteo};
use crate::analisis;
use crate::rutas;

// ---------------------------------------------------------------- escenario

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrandeToml {
    /// Ids de `sim/modelos/<id>.toml`.
    pub modelos: Vec<String>,
    pub corridas: u32,
    pub consulta: ConsultaToml,
    /// Latencia fija por token, en ms (SUPUESTO: 0).
    pub a_ms: f64,
    pub nodos: NodosToml,
    pub red: RedToml,
    pub anillo: AnilloToml,
    pub d5: D5Toml,
    pub fragilidad: FragilidadToml,
    pub pedidos: PedidosToml,
    /// Opcional (T0.8h): red del dia para la prediccion de Qwen3-30B-A3B entre las dos maquinas.
    #[serde(default)]
    pub dos_maquinas: Option<DosMaquinasToml>,
}

/// Lee un escenario. Si tiene `base = "<ruta relativa al archivo>"` (T0.12), se lee la base
/// entera y cada seccion de primer nivel presente en el archivo la reemplaza completa (sin mezcla
/// campo por campo). Una sola base: si la base tiene `base`, es error. Devuelve tambien la ruta
/// de la base, para que entre al sha de las entradas.
pub(super) fn leer_grande(ruta: &Path) -> Result<(GrandeToml, Option<PathBuf>), String> {
    let mut propio: toml::Table = leer_toml(ruta)?;
    let Some(base) = propio.remove("base") else {
        return Ok((leer_toml(ruta)?, None));
    };
    let rel = base
        .as_str()
        .ok_or_else(|| format!("{}: `base` tiene que ser un texto", ruta.display()))?;
    let ruta_base = ruta.parent().unwrap_or(Path::new("")).join(rel);
    let mut t: toml::Table = leer_toml(&ruta_base)?;
    if t.contains_key("base") {
        return Err(format!(
            "{}: la base {} tiene `base`; solo se admite una base (sin encadenar)",
            ruta.display(),
            ruta_base.display()
        ));
    }
    t.extend(propio);
    let g = t
        .try_into()
        .map_err(|e| format!("{} (con base {}): {e}", ruta.display(), ruta_base.display()))?;
    Ok((g, Some(ruta_base)))
}

/// Sin esta seccion la prediccion usa el RTT calibrado, 50 Mbps (supuesto) y nada de retorno.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DosMaquinasToml {
    pub rtt_ms: Option<f64>,
    pub ancho_banda_mbps: Option<f64>,
    /// Bytes que vuelven a la principal por token (hipotesis de los logits: n_vocab x 4 si la
    /// capa de salida esta en MELINA). Por defecto 0: no cambia nada.
    #[serde(default)]
    pub bytes_retorno_por_token: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsultaToml {
    pub prompt: u32,
    pub respuesta: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodosToml {
    pub ram_total_gb_principal: f64,
    pub ram_total_gb_melina: f64,
    pub ram_total_gb_chico: f64,
    /// RAM util = total * fraccion (16 GB -> 11 por defecto).
    pub ram_util_fraccion: f64,
    /// BW y FLOPS del chico respecto de MELINA (SUPUESTO).
    pub chico_vs_melina: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedToml {
    pub rtt_ms: Vec<f64>,
    pub ancho_banda_mbps: Vec<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnilloToml {
    pub n_minimo_simulado: usize,
    pub n_maximo_de_la_spec: usize,
    pub n_extra: Vec<usize>,
    pub tope_busqueda: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct D5Toml {
    pub m_olmoe: Vec<u32>,
    pub ram_util_gb: Vec<f64>,
    pub ancho_banda_mbps: f64,
    pub tope_m: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FragilidadToml {
    pub m: Vec<u32>,
    pub u: Vec<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PedidosToml {
    pub k: Vec<u32>,
    pub rtt_ms: f64,
    pub ancho_banda_mbps: f64,
}

// ---------------------------------------------------------------- gguf y ruteo (entradas derivadas)

#[derive(Debug, Serialize, Deserialize)]
pub struct PerfilGguf {
    pub archivo: String,
    pub sha256: String,
    pub parametros: f64,
    pub bytes: f64,
    pub bits_por_peso: f64,
    pub costos: Costos,
}

/// `dei simular gguf <ruta>`: bytes por categoria y por capa de un GGUF (por defecto, el de
/// OLMoE en sim/modelos/olmoe-gguf.json; `--destino` para otro modelo).
pub fn gguf_comando(ruta: &Path, destino: Option<PathBuf>) -> Result<(), String> {
    let raiz = rutas::raiz_repo()?;
    let tensores = gguf::leer_tensores(ruta)?;
    let costos = gguf::costos_de_tensores(&tensores)?;
    let p = PerfilGguf {
        archivo: ruta
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        sha256: dei_carga::sha256_archivo(ruta).map_err(|e| e.to_string())?,
        parametros: costos.parametros(),
        bytes: costos.bytes(),
        bits_por_peso: costos.bits_por_peso(),
        costos,
    };
    let destino =
        destino.unwrap_or_else(|| raiz.join("sim").join("modelos").join("olmoe-gguf.json"));
    escribir(
        &destino,
        &(serde_json::to_string_pretty(&p).map_err(|e| e.to_string())? + "\n"),
    )?;
    println!(
        "{}: {:.4e} parametros, {:.1} MB, {:.3} bits/peso",
        destino.display(),
        p.parametros,
        p.bytes / 1e6,
        p.bits_por_peso
    );
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RuteoJson {
    pub equipo: String,
    pub trazas: Vec<EntradaArchivo>,
    pub expertos: u32,
    pub usados: u32,
    pub fase: String,
    pub colocacion: String,
    pub filas: Vec<FilaRuteo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntradaArchivo {
    pub ruta: String,
    pub sha256: String,
}

/// `dei simular ruteo`: P(remoto) y fragilidad desde las trazas de `dei trazar`.
pub fn ruteo_comando(trazas: Option<PathBuf>) -> Result<(), String> {
    let raiz = rutas::raiz_repo()?;
    let esc: GrandeToml = leer_toml(&raiz.join("sim/escenarios/grande.toml"))?;
    let (ms, us) = (esc.fragilidad.m, esc.fragilidad.u);
    let equipo = rutas::equipo();
    let carpeta = match trazas {
        Some(c) => c,
        None => rutas::carpeta_trazas(None)?.join(&equipo),
    };
    let t = analisis::leer_carpeta(&carpeta, None)?;
    let mut archivos: Vec<PathBuf> = std::fs::read_dir(&carpeta)
        .map_err(|e| e.to_string())?
        .map(|e| e.map(|e| e.path()).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    archivos.sort();
    let mut entradas = Vec::new();
    for a in archivos {
        entradas.push(EntradaArchivo {
            ruta: format!(
                "trazas/{equipo}/{}",
                a.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            ),
            sha256: dei_carga::sha256_archivo(&a).map_err(|e| e.to_string())?,
        });
    }
    let r = RuteoJson {
        equipo,
        trazas: entradas,
        expertos: t.e as u32,
        usados: t.k as u32,
        fase: "generado".to_string(),
        colocacion: "experto id en el nodo id*m/E; la cabeza rota entre los m nodos".to_string(),
        filas: ruteo::resumir(&t, &ms, &us),
    };
    let destino = raiz.join("sim").join("ruteo-OLMoE.json");
    escribir(
        &destino,
        &(serde_json::to_string_pretty(&r).map_err(|e| e.to_string())? + "\n"),
    )?;
    println!("escrito {}", destino.display());
    Ok(())
}

pub(super) fn escribir(ruta: &Path, texto: &str) -> Result<(), String> {
    std::fs::write(ruta, texto).map_err(|e| format!("{}: {e}", ruta.display()))
}

// ---------------------------------------------------------------- informe

#[derive(Debug, Serialize)]
pub struct InformeGrande {
    pub tarea: String,
    pub semilla: u64,
    pub corridas: u32,
    pub commit: String,
    pub entradas: Vec<EntradaArchivo>,
    pub meta_tok_s: f64,
    pub nodos: Vec<NodoGrande>,
    pub dispersion_rtt_p95_sobre_mediana: f64,
    pub validacion_expertos: Option<ValidacionExpertos>,
    pub validacion_expertos_tanda2: Option<ValidacionExpertos>,
    pub d5_mezcla: Vec<FilaD5Mezcla>,
    pub prediccion_qwen3_30b: Option<PrediccionDosMaquinas>,
    pub perfil_nodos_minimos: String,
    pub perfiles: Vec<PerfilInforme>,
    pub anillo: Vec<FilaAnillo>,
    pub d5_olmoe: Vec<FilaD5Olmoe>,
    pub d5_contra_capas: Vec<FilaD5Capas>,
    pub pedidos: Vec<FilaPedidos>,
    pub supuestos: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PerfilInforme {
    pub perfil: Perfil,
    pub parametros: f64,
    pub parametros_activos: f64,
    pub bytes_q4: f64,
    pub bits_por_peso: f64,
    pub nodos_minimos: Option<usize>,
    pub entra_en_n_maximo: bool,
    /// Nodos minimos con nodos iguales, de 11 GB (los de la principal en velocidad).
    pub nodos_minimos_11gb: Option<usize>,
    /// Nodos minimos con D5 sobre la mezcla y la fraccion de expertos de la cabeza.
    pub nodos_minimos_d5_mezcla: Option<(usize, f64)>,
    /// Cota inferior por RAM, sin contar que una capa entera tiene que caber en un nodo.
    pub nodos_minimos_por_ram: usize,
    /// Bytes de la capa mas grande (tiene que caber en un nodo).
    pub capa_mayor_bytes: f64,
    pub kv_por_pedido_bytes: f64,
}

#[derive(Debug, Serialize)]
pub struct FilaValidacion {
    pub expertos_usados: u32,
    pub tg128_medido_ts: f64,
    pub tg128_predicho_ts: f64,
    pub error_pct: f64,
    pub dentro_de_15: bool,
    /// "validacion" (cuenta para el criterio) o "control" (k de la calibracion).
    pub rol: String,
    pub pp_medido_ts: f64,
    pub pp_predicho_ts: f64,
    pub pp_error_pct: f64,
    pub tg_con_contexto_medido_ts: f64,
    /// Mediana de las repeticiones y su error (descriptivo; el criterio usa la media).
    pub tg128_mediana_ts: f64,
    pub error_mediana_pct: f64,
}

#[derive(Debug, Serialize)]
pub struct Fracciones {
    pub expertos: f64,
    pub atencion: f64,
    pub router: f64,
    pub salida: f64,
}

/// Ajuste libre de `a` y BW con los 4 puntos: descriptivo, no es una validacion.
#[derive(Debug, Serialize)]
pub struct AjusteLibre {
    pub a_ms: f64,
    pub bw_gb_s: f64,
    /// `(k, tg predicho, error %)`.
    pub filas: Vec<(u32, f64, f64)>,
}

#[derive(Debug, Serialize)]
pub struct ValidacionExpertos {
    pub descripcion: String,
    pub archivo: String,
    pub filas: Vec<FilaValidacion>,
    pub criterio_pct: f64,
    pub cumple: bool,
    pub fracciones_predichas_k8: Fracciones,
    pub fracciones_t05: Fracciones,
    /// Diagnostico (NO cuenta para el criterio): BW ajustado con el tg de esta misma tanda en k=8.
    pub ajuste_libre: AjusteLibre,
}

#[derive(Debug, Serialize)]
pub struct FilaAnillo {
    pub modelo: String,
    /// "mixta" (principal, MELINA y chicos) o "11gb" (todos de 11 GB).
    pub nodos: String,
    pub n: usize,
    pub n_minimo: Option<usize>,
    pub dentro_de_3_a_10: bool,
    pub rtt_ms: f64,
    pub ancho_banda_mbps: f64,
    pub resultado: Option<ResultadoAnillo>,
    pub motivo: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FilaD5Olmoe {
    pub m: u32,
    pub u: f64,
    pub p_remoto_trazas: f64,
    pub p_remoto_hipergeometrica: f64,
    pub p_viaje_trazas: f64,
    pub viajes_evitados: f64,
    pub peso_perdido_si_saltea: f64,
    pub peso_perdido_medio: f64,
    /// tok/s con P de las trazas, por RTT (mismo orden que `red.rtt_ms`).
    pub tok_s_trazas: Vec<f64>,
    pub tok_s_hipergeometrica: Vec<f64>,
    pub rtt_ms: Vec<f64>,
}

#[derive(Debug, Serialize)]
pub struct FilaD5Capas {
    pub modelo: String,
    pub ram_util_gb: f64,
    pub rtt_ms: f64,
    pub nodos_capas: Option<usize>,
    pub tok_s_capas: Option<f64>,
    pub m: Option<u32>,
    pub p_remoto: Option<f64>,
    pub tok_s_d5: Option<f64>,
    pub conviene: String,
}

#[derive(Debug, Serialize)]
pub struct FilaD5Mezcla {
    pub modelo: String,
    pub n: Option<usize>,
    pub fraccion_expertos_cabeza: Option<f64>,
    pub p_remoto: Option<f64>,
    pub rtt_ms: f64,
    pub ancho_banda_mbps: f64,
    pub tok_s: Option<f64>,
    pub motivo: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PrediccionRed {
    pub protocolo: String,
    pub tg_ms: f64,
    pub tg_ts: f64,
    pub pp512_ms: f64,
    pub pp512_ts: f64,
    pub viajes_por_token: f64,
}

/// Prediccion hecha antes de medir: un modelo que no entra en una PC repartido entre la
/// principal y MELINA.
#[derive(Debug, Serialize)]
pub struct PrediccionDosMaquinas {
    pub modelo: String,
    pub q4_gb: f64,
    pub capas_principal: u32,
    pub capas_melina: u32,
    pub ram_principal_gb: f64,
    pub ram_melina_gb: f64,
    pub ram_util_principal_gb: f64,
    pub ram_util_melina_gb: f64,
    pub rtt_ms_wifi_maximo: f64,
    pub ancho_banda_mbps: f64,
    pub computo_tg_ms: f64,
    pub viajes_por_token_rpc: f64,
    pub redes: Vec<PrediccionRed>,
    pub nota: String,
}

#[derive(Debug, Serialize)]
pub struct FilaPedidos {
    pub modelo: String,
    pub n: usize,
    pub pedidos: u32,
    pub modo: String,
    pub tok_s_total: f64,
    pub ms_token_p50: f64,
    pub ms_token_p95: f64,
    pub kv_por_pedido_bytes: f64,
    pub caben: u32,
    pub entra: bool,
}

const GB: f64 = 1e9;

pub(super) fn leer_toml<T: for<'de> Deserialize<'de>>(ruta: &Path) -> Result<T, String> {
    let t = std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    toml::from_str(&t).map_err(|e| format!("{}: {e}", ruta.display()))
}

pub(super) fn sha(ruta: &Path, raiz: &Path) -> Result<EntradaArchivo, String> {
    Ok(EntradaArchivo {
        ruta: ruta
            .strip_prefix(raiz)
            .unwrap_or(ruta)
            .display()
            .to_string()
            .replace('\\', "/"),
        sha256: dei_carga::sha256_archivo(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?,
    })
}

fn por_ciento(predicho: f64, medido: f64) -> f64 {
    (predicho - medido) / medido * 100.0
}

/// Nodos ajustados con un dato cada uno (OLMoE, k de la calibracion).
pub(super) struct Nodos {
    pub(super) principal: NodoGrande,
    pub(super) melina: NodoGrande,
    pub(super) chico: NodoGrande,
}

pub(super) fn armar_nodos(
    cal: &Calibracion,
    c: &Costos,
    k: u32,
    e: u32,
    t: &NodosToml,
    a_ms: f64,
) -> Result<Nodos, String> {
    let dato = |n: &str| -> Result<(f64, f64), String> {
        let r = cal
            .nodos
            .get(n)
            .ok_or_else(|| format!("la calibracion no tiene el nodo {n}"))?;
        Ok((
            r.ms_token_tg
                .valor
                .ok_or_else(|| format!("falta ms_token_tg de {n}"))?,
            r.ms_token_pp
                .valor
                .ok_or_else(|| format!("falta ms_token_pp de {n}"))?,
        ))
    };
    let util = |total: f64| total * t.ram_util_fraccion * GB;
    let (tg_p, pp_p) = dato("principal")?;
    let (tg_m, pp_m) = dato("melina")?;
    let principal = grande::ajustar_nodo(
        "principal",
        c,
        k,
        e,
        a_ms,
        tg_p,
        pp_p,
        util(t.ram_total_gb_principal),
    );
    let melina = grande::ajustar_nodo(
        "melina",
        c,
        k,
        e,
        a_ms,
        tg_m,
        pp_m,
        util(t.ram_total_gb_melina),
    );
    let chico = NodoGrande {
        nombre: "chico".to_string(),
        bw_bytes_ms: melina.bw_bytes_ms * t.chico_vs_melina,
        flops_ms: melina.flops_ms * t.chico_vs_melina,
        ram_util_bytes: util(t.ram_total_gb_chico),
        origen: "supuesto".to_string(),
    };
    Ok(Nodos {
        principal,
        melina,
        chico,
    })
}

/// Valida `tg` de OLMoE con k = 2, 4, 8, 16 contra el JSON medido.
#[allow(clippy::too_many_arguments)]
fn validar_expertos(
    ruta: &Path,
    cal: &Calibracion,
    c: &Costos,
    n: &Nodos,
    e: u32,
    a_ms: f64,
    raiz: &Path,
    bw_de_la_tanda: bool,
) -> Result<Option<ValidacionExpertos>, String> {
    let Ok(texto) = std::fs::read_to_string(ruta) else {
        return Ok(None);
    };
    let j: serde_json::Value =
        serde_json::from_str(&texto).map_err(|x| format!("{}: {x}", ruta.display()))?;
    let res = j["resultados"]
        .as_array()
        .ok_or("expertos-usados: falta `resultados`")?;
    let num = |v: &serde_json::Value, clave: &str| {
        v[clave]
            .as_f64()
            .ok_or_else(|| format!("expertos-usados: falta `{clave}`"))
    };
    let mut medidos = Vec::new();
    for r in res {
        let k = r["expert_used_count"]
            .as_u64()
            .ok_or("falta expert_used_count")? as u32;
        medidos.push((
            k,
            num(r, "tg128_ts_media")?,
            num(r, "pp_ts_media")?,
            num(r, "tg_ctx_ts_media")?,
        ));
    }
    let k_cal = cal.modelo.expertos_usados.valor.unwrap_or(8);
    // Prueba 1: BW de calibracion.json (llama-bench). Prueba 2: BW de k = k_cal de esta misma tanda.
    let nodo_tanda;
    let principal = if bw_de_la_tanda {
        let m8 = medidos
            .iter()
            .find(|m| m.0 == k_cal)
            .ok_or_else(|| format!("la tanda no tiene k = {k_cal}"))?;
        nodo_tanda = grande::ajustar_nodo(
            "principal (BW de la tanda)",
            c,
            k_cal,
            e,
            a_ms,
            1000.0 / m8.1,
            1000.0 / m8.2,
            0.0,
        );
        &nodo_tanda
    } else {
        &n.principal
    };
    let mut filas = Vec::new();
    for &(k, tg, pp, tg_ctx) in &medidos {
        let mut reps: Vec<f64> = res
            .iter()
            .find(|r| r["expert_used_count"].as_u64() == Some(u64::from(k)))
            .and_then(|r| r["repeticiones"].as_array())
            .map(|a| a.iter().filter_map(|x| x["tg128_ts"].as_f64()).collect())
            .unwrap_or_default();
        reps.sort_by(f64::total_cmp);
        let mediana = reps.get(reps.len() / 2).copied().unwrap_or(tg);
        let tg_p = 1000.0 / grande::tg_ms(principal, c, k, e, a_ms);
        let pp_p = 1000.0 / grande::pp_ms_token(principal, c, k, e);
        filas.push(FilaValidacion {
            expertos_usados: k,
            tg128_medido_ts: tg,
            tg128_predicho_ts: tg_p,
            error_pct: por_ciento(tg_p, tg),
            dentro_de_15: por_ciento(tg_p, tg).abs() <= 15.0,
            rol: "validacion".to_string(),
            pp_medido_ts: pp,
            pp_predicho_ts: pp_p,
            pp_error_pct: por_ciento(pp_p, pp),
            tg_con_contexto_medido_ts: tg_ctx,
            tg128_mediana_ts: mediana,
            error_mediana_pct: por_ciento(tg_p, mediana),
        });
    }
    let k_cal = cal.modelo.expertos_usados.valor.unwrap_or(8);
    // k = k_cal es el control (es el punto de ajuste); el criterio vale solo para los otros.
    for f in &mut filas {
        if f.expertos_usados == k_cal {
            f.rol = "control".to_string();
        }
    }
    // Ajuste libre de `a` y BW con todos los puntos (minimos cuadrados de ms = a + bytes/BW):
    // descriptivo, NO es una validacion.
    let xs: Vec<f64> = medidos
        .iter()
        .map(|m| grande::bytes_activos(c, m.0, e))
        .collect();
    let ys: Vec<f64> = medidos.iter().map(|m| 1000.0 / m.1).collect();
    let nn = xs.len() as f64;
    let (mx, my) = (xs.iter().sum::<f64>() / nn, ys.iter().sum::<f64>() / nn);
    let sxx: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    let pendiente = xs
        .iter()
        .zip(&ys)
        .map(|(x, y)| (x - mx) * (y - my))
        .sum::<f64>()
        / sxx;
    let a_libre = my - pendiente * mx;
    let ajuste_libre = AjusteLibre {
        a_ms: a_libre,
        bw_gb_s: 1.0 / pendiente / 1e6,
        filas: medidos
            .iter()
            .zip(&xs)
            .map(|(m, x)| {
                let p = 1000.0 / (a_libre + pendiente * x);
                (m.0, p, por_ciento(p, m.1))
            })
            .collect(),
    };
    let f = grande::fracciones_predichas(c, k_cal, e);
    let t05 = cal_t05(raiz)?;
    Ok(Some(ValidacionExpertos {
        descripcion: if bw_de_la_tanda {
            "Prueba 2: BW ajustado con el tg128 de k = 8 de esta misma tanda (llama-completion, prompt de una palabra, 3 repeticiones); a = 0".to_string()
        } else {
            "Prueba 1: BW ajustado con el tg128 de k = 8 de calibracion.json (llama-bench); a = 0"
                .to_string()
        },
        archivo: ruta
            .strip_prefix(raiz)
            .unwrap_or(ruta)
            .display()
            .to_string()
            .replace('\\', "/"),
        cumple: filas
            .iter()
            .filter(|f| f.rol == "validacion")
            .all(|f| f.dentro_de_15),
        filas,
        criterio_pct: 15.0,
        fracciones_predichas_k8: Fracciones {
            expertos: f[0] * 100.0,
            atencion: f[1] * 100.0,
            router: f[2] * 100.0,
            salida: f[3] * 100.0,
        },
        fracciones_t05: t05,
        ajuste_libre,
    }))
}

/// Fracciones medidas en T0.5 (`tiempos-capa-DESKTOP-3HOB43F.json`, fase generada).
fn cal_t05(raiz: &Path) -> Result<Fracciones, String> {
    let ruta = raiz.join("docs/benchmarks/tiempos-capa-DESKTOP-3HOB43F.json");
    let t = std::fs::read_to_string(&ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let j: serde_json::Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
    let f = &j["fase_generada"];
    let v = |c: &str| {
        f[c].as_f64()
            .ok_or_else(|| format!("tiempos-capa: falta fase_generada.{c}"))
    };
    Ok(Fracciones {
        expertos: v("expertos_pct")?,
        atencion: v("atencion_pct")?,
        router: v("router_pct")?,
        salida: v("salida_ms")? / v("total_ms")? * 100.0,
    })
}

pub(super) fn dispersion(cal: &Calibracion) -> (f64, String) {
    let r = cal.rtt.get("principal_a_melina__b_caliente");
    match r.and_then(|r| Some(r.p95_ms.valor? / r.mediana_ms.valor?)) {
        Some(d) if d >= 1.0 => (
            d,
            "p95/mediana del ping en caliente con el Wi-Fi en maximo (T0.7)".to_string(),
        ),
        _ => (1.0, "sin dato: RTT constante".to_string()),
    }
}

pub fn grande_comando(
    escenario: Option<PathBuf>,
    docs: Option<PathBuf>,
    semilla: u64,
) -> Result<(), String> {
    let raiz = rutas::raiz_repo()?;
    let ruta_esc = escenario.unwrap_or_else(|| raiz.join("sim/escenarios/grande.toml"));
    let docs = rutas::carpeta_docs(docs.as_deref())?;
    let informe = generar(&raiz, &ruta_esc, semilla)?;
    let json = serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())? + "\n";
    let md = markdown(&informe);
    for (ext, texto) in [("json", json), ("md", md)] {
        let ruta = docs.join(format!("simulacion-grande.{ext}"));
        escribir(&ruta, &texto)?;
        println!("escrito {}", ruta.display());
    }
    Ok(())
}

pub fn generar(raiz: &Path, ruta_esc: &Path, semilla: u64) -> Result<InformeGrande, String> {
    let (t, ruta_base) = leer_grande(ruta_esc)?;
    let ruta_cal = ruta_por_defecto(raiz);
    let cal = leer_calibracion(&ruta_cal)?;
    let ruta_gguf = raiz.join("sim/modelos/olmoe-gguf.json");
    let g: PerfilGguf = serde_json::from_str(
        &std::fs::read_to_string(&ruta_gguf)
            .map_err(|e| format!("{}: {e} (correr `dei simular gguf`)", ruta_gguf.display()))?,
    )
    .map_err(|e| format!("{}: {e}", ruta_gguf.display()))?;
    let ruta_ruteo = raiz.join("sim/ruteo-OLMoE.json");
    let ruteo_json: Option<RuteoJson> = std::fs::read_to_string(&ruta_ruteo)
        .ok()
        .map(|s| serde_json::from_str(&s).map_err(|e| format!("{}: {e}", ruta_ruteo.display())))
        .transpose()?;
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

    // Perfiles de los modelos.
    let mut entradas = vec![
        sha(ruta_esc, raiz)?,
        sha(&ruta_cal, raiz)?,
        sha(&ruta_gguf, raiz)?,
    ];
    if let Some(b) = &ruta_base {
        entradas.push(sha(b, raiz)?);
    }
    if ruta_ruteo.exists() {
        entradas.push(sha(&ruta_ruteo, raiz)?);
    }
    for extra in [
        "docs/benchmarks/lote-DESKTOP-3HOB43F.json",
        "docs/benchmarks/tiempos-capa-DESKTOP-3HOB43F.json",
    ] {
        entradas.push(sha(&raiz.join(extra), raiz)?);
    }
    let ruta_exp = raiz.join("docs/benchmarks/expertos-usados-DESKTOP-3HOB43F.json");
    if ruta_exp.exists() {
        entradas.push(sha(&ruta_exp, raiz)?);
    }
    let ruta_exp2 = raiz.join("docs/benchmarks/expertos-usados-2-DESKTOP-3HOB43F.json");
    if ruta_exp2.exists() {
        entradas.push(sha(&ruta_exp2, raiz)?);
    }
    entradas.push(sha(
        &raiz.join("docs/benchmarks/simulacion-dos-nodos.json"),
        raiz,
    )?);
    let mut perfiles: Vec<(Perfil, Costos)> = Vec::new();
    for id in &t.modelos {
        let ruta = raiz.join("sim/modelos").join(format!("{id}.toml"));
        let p = perfil::cargar(&ruta)?;
        entradas.push(sha(&ruta, raiz)?);
        entradas.push(sha(&ruta.parent().unwrap_or(raiz).join(&p.fuente), raiz)?);
        let c = p.costos(g.bits_por_peso);
        perfiles.push((p, c));
    }

    let carga1 = |p: &Perfil| Carga {
        contexto,
        pedidos: 1,
        kv_token_capa: p.kv_bytes_token_capa(),
    };
    let n11 = NodoGrande {
        nombre: "nodo11".to_string(),
        ram_util_bytes: t.nodos.ram_total_gb_principal * t.nodos.ram_util_fraccion * GB,
        ..nodos.principal.clone()
    };
    let mut informe_perfiles = Vec::new();
    let mut anillo = Vec::new();
    let mut d5_mezcla = Vec::new();
    let mut base_n: Vec<usize> = Vec::new();
    let capa_mayor = |c: &Costos| {
        c.capas
            .iter()
            .map(|l| {
                l.atencion.bytes + l.router.bytes + l.fijo.bytes + l.expertos.bytes + l.otros.bytes
            })
            .fold(0.0, f64::max)
    };
    for (p, c) in &perfiles {
        let carga = carga1(p);
        let (pr, me, ch) = (&nodos.principal, &nodos.melina, &nodos.chico);
        let tope = t.anillo.tope_busqueda;
        let nmin = grande::nodos_minimos(c, pr, me, ch, &carga, tope);
        let nmin11 = grande::nodos_minimos(c, &n11, &n11, &n11, &carga, tope);
        let kv_pedido = carga.kv_token_capa * f64::from(contexto) * p.capas as f64;
        informe_perfiles.push(PerfilInforme {
            perfil: p.clone(),
            parametros: c.parametros(),
            parametros_activos: grande::params_activos(c, p.usados, p.expertos),
            bytes_q4: c.bytes(),
            bits_por_peso: g.bits_por_peso,
            nodos_minimos: nmin,
            nodos_minimos_por_ram: (1..=100_000)
                .find(|&n| {
                    grande::mezcla(n, pr, me, ch)
                        .iter()
                        .map(|x| x.ram_util_bytes)
                        .sum::<f64>()
                        >= c.bytes() + kv_pedido
                })
                .unwrap_or(0),
            capa_mayor_bytes: capa_mayor(c),
            entra_en_n_maximo: nmin.is_some_and(|n| n <= t.anillo.n_maximo_de_la_spec),
            nodos_minimos_11gb: nmin11,
            nodos_minimos_d5_mezcla: grande::nodos_minimos_d5(c, pr, me, ch, &carga, tope),
            kv_por_pedido_bytes: kv_pedido,
        });
        let n0 = nmin.map_or(t.anillo.n_minimo_simulado, |n| {
            n.max(t.anillo.n_minimo_simulado)
        });
        base_n.push(n0);
        // El anillo con la mezcla y con nodos iguales de 11 GB.
        for (etiqueta, (a, b, d), minimo) in [
            ("mixta", (pr, me, ch), nmin),
            ("11gb", (&n11, &n11, &n11), nmin11),
        ] {
            let n_base = minimo.map_or(t.anillo.n_minimo_simulado, |n| {
                n.max(t.anillo.n_minimo_simulado)
            });
            for &extra in &t.anillo.n_extra {
                let n = n_base + extra;
                let ring = grande::mezcla(n, a, b, d);
                let asign = grande::asignar(c, &ring, &carga);
                for &rtt in &t.red.rtt_ms {
                    for &bw in &t.red.ancho_banda_mbps {
                        let fila = |resultado: Option<ResultadoAnillo>, motivo: Option<String>| {
                            FilaAnillo {
                                modelo: p.nombre.clone(),
                                nodos: etiqueta.to_string(),
                                n,
                                n_minimo: minimo,
                                dentro_de_3_a_10: (3..=t.anillo.n_maximo_de_la_spec).contains(&n),
                                rtt_ms: rtt,
                                ancho_banda_mbps: bw,
                                resultado,
                                motivo,
                            }
                        };
                        match &asign {
                            Err(m) => anillo.push(fila(None, Some(m.clone()))),
                            Ok(rep) => {
                                let comp = grande::computo_anillo(
                                    c, &ring, rep, p.usados, p.expertos, t.a_ms,
                                )
                                .con_piso(nodos.principal.bw_bytes_ms);
                                let red = RedGrande {
                                    rtt_ms: rtt,
                                    dispersion_p95: disp,
                                    ancho_banda_mbps: bw,
                                };
                                let r = grande::simular_anillo(
                                    &comp,
                                    grande::saltos_anillo(rep),
                                    p.hidden,
                                    &red,
                                    &consulta,
                                    t.corridas,
                                    semilla,
                                );
                                anillo.push(fila(
                                    Some(r),
                                    minimo
                                        .is_none()
                                        .then(|| "no entra ni con el tope de busqueda".to_string()),
                                ));
                            }
                        }
                    }
                }
            }
        }
        // D5 sobre la mezcla (principal como cabeza): vale aunque una capa entera no entre en un nodo.
        let d5 = grande::nodos_minimos_d5(c, pr, me, ch, &carga, tope);
        for &rtt in &t.red.rtt_ms {
            for &bw in &t.red.ancho_banda_mbps {
                let (n, share, pr_remoto, tok, motivo) = match d5 {
                    None => {
                        let m =
                            grande::asignar_d5(c, &grande::mezcla(tope, pr, me, ch), &carga).err();
                        (None, None, None, None, m)
                    }
                    Some((n, share)) => {
                        let s = (f64::from(p.expertos) * share).floor() as u32;
                        let pr_r = 1.0 - grande::p_todos_locales(p.expertos, s, p.usados);
                        let red = RedGrande {
                            rtt_ms: rtt,
                            dispersion_p95: disp,
                            ancho_banda_mbps: bw,
                        };
                        let ms = grande::tg_d5_ms(
                            c, pr, p.usados, p.expertos, n as u32, pr_r, p.hidden, &red, t.a_ms,
                        );
                        (Some(n), Some(share), Some(pr_r), Some(1000.0 / ms), None)
                    }
                };
                d5_mezcla.push(FilaD5Mezcla {
                    modelo: p.nombre.clone(),
                    n,
                    fraccion_expertos_cabeza: share,
                    p_remoto: pr_remoto,
                    rtt_ms: rtt,
                    ancho_banda_mbps: bw,
                    tok_s: tok,
                    motivo,
                });
            }
        }
    }
    // D5 para OLMoE: trazas contra hipergeometrica.
    let olmoe = perfiles_olmoe(raiz)?;
    let mut d5_olmoe = Vec::new();
    if let Some(r) = &ruteo_json {
        let (po, co) = (&olmoe.0, &olmoe.1);
        for f in &r.filas {
            if !t.d5.m_olmoe.contains(&f.m) {
                continue;
            }
            let ph = grande::p_remoto_hipergeometrica(po.expertos, f.m, po.usados);
            let tok = |p: f64, rtt: f64| {
                let red = RedGrande {
                    rtt_ms: rtt,
                    dispersion_p95: disp,
                    ancho_banda_mbps: t.d5.ancho_banda_mbps,
                };
                1000.0
                    / grande::tg_d5_ms(
                        co,
                        &nodos.principal,
                        po.usados,
                        po.expertos,
                        f.m,
                        p,
                        po.hidden,
                        &red,
                        t.a_ms,
                    )
            };
            d5_olmoe.push(FilaD5Olmoe {
                m: f.m,
                u: f.u,
                p_remoto_trazas: f.p_remoto,
                p_remoto_hipergeometrica: ph,
                p_viaje_trazas: f.p_viaje,
                viajes_evitados: f.viajes_evitados,
                peso_perdido_si_saltea: f.peso_perdido_si_saltea,
                peso_perdido_medio: f.peso_perdido_medio,
                tok_s_trazas: t
                    .red
                    .rtt_ms
                    .iter()
                    .map(|&rtt| tok(f.p_viaje, rtt))
                    .collect(),
                tok_s_hipergeometrica: t
                    .red
                    .rtt_ms
                    .iter()
                    .map(|&rtt| tok(if f.u == 0.0 { ph } else { f64::NAN }, rtt))
                    .collect(),
                rtt_ms: t.red.rtt_ms.clone(),
            });
        }
    }

    // D5 contra capas, con nodos iguales a la principal y distinta RAM.
    let mut d5_capas = Vec::new();
    for (p, c) in &perfiles {
        let carga = carga1(p);
        for &ram in &t.d5.ram_util_gb {
            let mut igual = nodos.principal.clone();
            igual.ram_util_bytes = ram * GB;
            let n_capas = (1..=t.anillo.tope_busqueda)
                .find(|&n| grande::asignar(c, &vec![igual.clone(); n], &carga).is_ok());
            let m = grande::m_minimo(c, ram * GB, &carga, t.d5.tope_m);
            for &rtt in &t.red.rtt_ms {
                let red = RedGrande {
                    rtt_ms: rtt,
                    dispersion_p95: disp,
                    ancho_banda_mbps: t.d5.ancho_banda_mbps,
                };
                let tok_capas = n_capas.and_then(|n| {
                    let ring = vec![igual.clone(); n];
                    let rep = grande::asignar(c, &ring, &carga).ok()?;
                    let comp = grande::computo_anillo(c, &ring, &rep, p.usados, p.expertos, t.a_ms);
                    Some(
                        grande::simular_anillo(
                            &comp,
                            grande::saltos_anillo(&rep),
                            p.hidden,
                            &red,
                            &consulta,
                            t.corridas,
                            semilla,
                        )
                        .tok_s_p50,
                    )
                });
                let pr = m.map(|m| grande::p_remoto_hipergeometrica(p.expertos, m, p.usados));
                let tok_d5 = m.zip(pr).map(|(m, pr)| {
                    1000.0
                        / grande::tg_d5_ms(
                            c, &igual, p.usados, p.expertos, m, pr, p.hidden, &red, t.a_ms,
                        )
                });
                let conviene = match (tok_capas, tok_d5) {
                    (Some(a), Some(b)) => if b > a { "D5" } else { "capas" }.to_string(),
                    (Some(_), None) => "capas (D5: la cabeza no cabe)".to_string(),
                    (None, Some(_)) => "D5".to_string(),
                    (None, None) => "ninguno entra".to_string(),
                };
                d5_capas.push(FilaD5Capas {
                    modelo: p.nombre.clone(),
                    ram_util_gb: ram,
                    rtt_ms: rtt,
                    nodos_capas: n_capas,
                    tok_s_capas: tok_capas,
                    m,
                    p_remoto: pr,
                    tok_s_d5: tok_d5,
                    conviene,
                });
            }
        }
    }

    // Varios pedidos.
    let lote: Vec<(u32, f64)> = cal
        .lote
        .get("principal")
        .map(|v| {
            v.iter()
                .filter_map(|p| Some((p.tokens, p.ms.valor?)))
                .collect()
        })
        .unwrap_or_default();
    let mut pedidos = Vec::new();
    for ((p, c), &n0) in perfiles.iter().zip(&base_n) {
        let n = n0 + t.anillo.n_extra.iter().copied().max().unwrap_or(0);
        let ring = grande::mezcla(n, &nodos.principal, &nodos.melina, &nodos.chico);
        let red = RedGrande {
            rtt_ms: t.pedidos.rtt_ms,
            dispersion_p95: disp,
            ancho_banda_mbps: t.pedidos.ancho_banda_mbps,
        };
        let kv_pedido = p.kv_bytes_token_capa() * f64::from(contexto) * p.capas as f64;
        let caben = grande::pedidos_que_entran(c, &ring, kv_pedido);
        for &k in &t.pedidos.k {
            let carga = Carga {
                contexto,
                pedidos: k,
                kv_token_capa: p.kv_bytes_token_capa(),
            };
            let Ok(rep) = grande::asignar(c, &ring, &carga) else {
                for modo in ["intercalado", "lote"] {
                    pedidos.push(FilaPedidos {
                        modelo: p.nombre.clone(),
                        n,
                        pedidos: k,
                        modo: modo.into(),
                        tok_s_total: 0.0,
                        ms_token_p50: 0.0,
                        ms_token_p95: 0.0,
                        kv_por_pedido_bytes: kv_pedido,
                        caben,
                        entra: false,
                    });
                }
                continue;
            };
            let comp = grande::computo_anillo(c, &ring, &rep, p.usados, p.expertos, t.a_ms);
            let saltos = grande::saltos_anillo(&rep);
            for (modo, en_lote) in [("intercalado", false), ("lote", true)] {
                let razon = grande::razon_lote(&lote, k)
                    .ok_or_else(|| format!("t_lote no tiene el lote {k}"))?;
                let (tok, ms) = grande::simular_pedidos(
                    &comp,
                    saltos,
                    p.hidden,
                    &red,
                    k,
                    en_lote,
                    razon,
                    t.consulta.respuesta,
                    t.corridas,
                    semilla,
                );
                pedidos.push(FilaPedidos {
                    modelo: p.nombre.clone(),
                    n,
                    pedidos: k,
                    modo: modo.into(),
                    tok_s_total: tok,
                    ms_token_p50: ms.p50,
                    ms_token_p95: ms.p95,
                    kv_por_pedido_bytes: kv_pedido,
                    caben,
                    entra: true,
                });
            }
        }
    }

    let validacion = validar_expertos(
        &ruta_exp, &cal, &g.costos, &nodos, e_cal, t.a_ms, raiz, false,
    )?;
    let validacion2 = validar_expertos(
        &ruta_exp2, &cal, &g.costos, &nodos, e_cal, t.a_ms, raiz, true,
    )?;
    let prediccion = prediccion_dos_maquinas(raiz, &cal, &perfiles, &nodos, &t, contexto)?;
    Ok(InformeGrande {
        tarea: "T0.8b".to_string(),
        semilla,
        corridas: t.corridas,
        commit: super::commit_del_repo(raiz),
        entradas,
        meta_tok_s: META_TOK_S,
        nodos: vec![nodos.principal, nodos.melina, nodos.chico],
        dispersion_rtt_p95_sobre_mediana: disp,
        validacion_expertos: validacion,
        validacion_expertos_tanda2: validacion2,
        d5_mezcla,
        prediccion_qwen3_30b: prediccion,
        perfil_nodos_minimos: "mixta: principal y MELINA (11 GB utiles cada una, ajustadas) y el resto chicos de 8 GB (5,5 GB utiles, supuesto), en ese orden; 11gb: todos con la velocidad de la principal y 11 GB utiles".to_string(),
        perfiles: informe_perfiles,
        anillo,
        d5_olmoe,
        d5_contra_capas: d5_capas,
        pedidos,
        supuestos: supuestos(&dispersion(&cal).1),
    })
}

/// ms por token de generacion por RPC: computo + viajes de RTT + bytes de cada salto + bytes que
/// vuelven a la principal (logits; 0 por defecto).
pub(super) fn tg_rpc_ms(
    computo: f64,
    viajes: f64,
    rtt: f64,
    saltos: f64,
    ms_salto: f64,
    bytes_retorno: f64,
    bw_mbps: f64,
) -> f64 {
    computo + viajes * rtt + saltos * ms_salto + bytes_retorno * 8.0 / (bw_mbps * 1e3)
}

/// Prediccion (antes de medir) de `qwen3-30b-a3b` entre la principal y MELINA: capas por RAM,
/// RPC con los viajes por token calibrados y protocolo propio (1 RTT por pasada con 2 nodos).
fn prediccion_dos_maquinas(
    raiz: &Path,
    cal: &Calibracion,
    perfiles: &[(Perfil, Costos)],
    nodos: &Nodos,
    t: &GrandeToml,
    contexto: u32,
) -> Result<Option<PrediccionDosMaquinas>, String> {
    let Some((p, c)) = perfiles.iter().find(|(p, _)| p.nombre == "Qwen3-30B-A3B") else {
        return Ok(None);
    };
    let ruta = raiz.join("docs/benchmarks/simulacion-dos-nodos.json");
    let j: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&ruta).map_err(|e| format!("{}: {e}", ruta.display()))?,
    )
    .map_err(|e| e.to_string())?;
    let viajes = j["ajustes"]["viajes_por_token_rpc"]
        .as_f64()
        .ok_or("simulacion-dos-nodos.json no trae viajes_por_token_rpc")?;
    let dm = t.dos_maquinas.as_ref();
    let rtt = match dm.and_then(|d| d.rtt_ms) {
        Some(r) => r,
        None => cal
            .rtt
            .get("principal_a_melina__b_caliente")
            .and_then(|r| r.mediana_ms.valor)
            .ok_or("falta la mediana del RTT en caliente con el Wi-Fi en maximo")?,
    };
    let bw = dm.and_then(|d| d.ancho_banda_mbps).unwrap_or(50.0);
    let bytes_retorno = dm.map_or(0.0, |d| d.bytes_retorno_por_token);
    let ring = vec![nodos.principal.clone(), nodos.melina.clone()];
    let carga = Carga {
        contexto,
        pedidos: 1,
        kv_token_capa: p.kv_bytes_token_capa(),
    };
    let rep = grande::asignar(c, &ring, &carga)?;
    let comp = grande::computo_anillo(c, &ring, &rep, p.usados, p.expertos, t.a_ms);
    let red = RedGrande {
        rtt_ms: rtt,
        dispersion_p95: 1.0,
        ancho_banda_mbps: bw,
    };
    let saltos = f64::from(grande::saltos_anillo(&rep));
    let prompt = 512.0;
    let red_de = |protocolo: &str, v: f64| {
        // v viajes de RTT completo por pasada + los bytes de cada salto
        let tg = tg_rpc_ms(
            comp.tg_ms,
            v,
            rtt,
            saltos,
            red.ms_salto(p.hidden, 1),
            bytes_retorno,
            bw,
        );
        let pp =
            comp.pp_ms_token * prompt + v * rtt + saltos * red.ms_salto(p.hidden, prompt as u32);
        PrediccionRed {
            protocolo: protocolo.to_string(),
            tg_ms: tg,
            tg_ts: 1000.0 / tg,
            pp512_ms: pp,
            pp512_ts: prompt / pp * 1000.0,
            viajes_por_token: v,
        }
    };
    let kv = carga.kv_token_capa * f64::from(contexto) * p.capas as f64;
    let por_nodo = |i: usize| {
        (0..rep[i]).map(|_| c.bytes() / p.capas as f64).sum::<f64>()
            + if i == 1 { c.salida.bytes } else { 0.0 }
    };
    Ok(Some(PrediccionDosMaquinas {
        modelo: p.nombre.clone(),
        q4_gb: c.bytes() / GB,
        capas_principal: rep[0],
        capas_melina: rep[1],
        ram_principal_gb: (por_nodo(0) + kv * f64::from(rep[0]) / p.capas as f64) / GB,
        ram_melina_gb: (por_nodo(1) + kv * f64::from(rep[1]) / p.capas as f64) / GB,
        ram_util_principal_gb: nodos.principal.ram_util_bytes / GB,
        ram_util_melina_gb: nodos.melina.ram_util_bytes / GB,
        rtt_ms_wifi_maximo: rtt,
        ancho_banda_mbps: bw,
        computo_tg_ms: comp.tg_ms,
        viajes_por_token_rpc: viajes,
        redes: vec![
            red_de(
                "RPC de llama.cpp (viajes por token calibrados en B)",
                viajes,
            ),
            red_de("protocolo propio (1 viaje por pasada)", 1.0),
        ],
        nota: format!(
            "Sin latido ni despertares (Wi-Fi en maximo); 50 Mbps supuesto; prefill sin pipeline; la salida va con MELINA; el RPC no esta validado (T0.8, revision de Opus): estas cifras orientan, no prueban.{}",
            match dm {
                Some(d) => format!(
                    " T0.8h: red del dia fijada por escenario (rtt {rtt} ms, {bw} Mbps; el ancho de banda de [dos_maquinas] reemplaza al supuesto de 50 Mbps), bytes de retorno por token = {} (solo en tg; el prefill no lo lleva).",
                    d.bytes_retorno_por_token
                ),
                None => String::new(),
            }
        ),
    }))
}
/// Perfil de OLMoE (config.json de Hugging Face) y sus costos con los bytes reales del GGUF.
fn perfiles_olmoe(raiz: &Path) -> Result<(Perfil, Costos), String> {
    let p = perfil::cargar(&raiz.join("sim/modelos/olmoe-1b-7b-0924.toml"))?;
    let g: PerfilGguf = serde_json::from_str(
        &std::fs::read_to_string(raiz.join("sim/modelos/olmoe-gguf.json"))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok((p, g.costos))
}

fn supuestos(dispersion: &str) -> Vec<String> {
    [
        "HECHO (T0.7/T0.4): tg128 y pp512 de la principal y de MELINA con OLMoE; cada nodo se ajusta con ese unico dato (BW y FLOPS efectivos).".to_string(),
        "SUPUESTO: nodo chico de 8 GB con el BW y los FLOPS de MELINA x `chico_vs_melina`; no se midio.".to_string(),
        "SUPUESTO: RAM util = total x fraccion (16 GB -> 11); MELINA con 16 GB no esta en ningun archivo de medicion.".to_string(),
        "SUPUESTO: Q4_K_M = parametros x bits/peso del GGUF de OLMoE (mismo bits/peso en todos los tensores).".to_string(),
        "SUPUESTO: a = 0 (sin latencia fija por token); el BW efectivo absorbe todo.".to_string(),
        "SUPUESTO: N saltos de RTT/2 por token en el anillo; los saltos suman hidden x 4 bytes / ancho de banda (f32).".to_string(),
        format!("SUPUESTO: dispersion del RTT = {dispersion}, aplicada igual a 6, 20 y 40 ms (20 y 40 ms de ciudad no se midieron)."),
        "SUPUESTO: reparto de capas proporcional a la RAM util; el anillo de la mezcla principal + MELINA + chicos.".to_string(),
        "SUPUESTO: prefill del anillo sin pipeline; el prompt entero pasa por cada nodo y cada salto.".to_string(),
        "APROXIMACION: atencion MLA de DeepSeek-V3 con los parametros de sus matrices; KV de MLA = cache comprimida (kv_lora + rope) x 2 bytes.".to_string(),
        "SUPUESTO: P(remoto) de los modelos que no son OLMoE por hipergeometrica; con la cabeza guardando E/m expertos.".to_string(),
        "SUPUESTO: el computo de expertos de D5 es optimista (reparto ideal de carga entre los m nodos).".to_string(),
        "SUPUESTO: varios pedidos: el cociente t_lote(k)/t_lote(1) medido en la principal con OLMoE se aplica a todos los modelos; el intercalado usa el periodo max(latencia, k x etapa mas lenta).".to_string(),
        "NO MEDIDO: la calidad de la salida al saltear expertos remotos de poco peso.".to_string(),
        "Los pedidos de la tabla suponen el mismo RTT y ancho de banda en todos los saltos.".to_string(),
    ]
    .to_vec()
}

fn gb(x: f64) -> String {
    format!("{:.1}", x / GB)
}

fn md_validacion(m: &mut String, v: &ValidacionExpertos) {
    use std::fmt::Write as _;
    let _ = writeln!(
        m,
        "Crudo: `{}`. Criterio fijo, sin retoques: tg predicho ±{} % en k = 2, 4 y 16 → **{}**. k = 8 es el control (el punto de ajuste, contra T0.4), no entra en el criterio.\n",
        v.archivo,
        v.criterio_pct,
        if v.cumple { "cumple" } else { "NO cumple" }
    );
    let _ = writeln!(
        m,
        "| k | tg128 medido (media) | tg128 predicho | error | ±15 % | mediana de las repeticiones | error con la mediana (descriptivo) | pp medido | pp predicho | error pp | tg con contexto ~510 (medido) |\n|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for f in &v.filas {
        let _ = writeln!(
            m,
            "| {} | {:.2} | {:.2} | {:+.1} % | {} | {:.2} | {:+.1} % | {:.1} | {:.1} | {:+.1} % | {:.2} |",
            f.expertos_usados,
            f.tg128_medido_ts,
            f.tg128_predicho_ts,
            f.error_pct,
            if f.rol == "control" {
                "control"
            } else if f.dentro_de_15 {
                "sí"
            } else {
                "no"
            },
            f.tg128_mediana_ts,
            f.error_mediana_pct,
            f.pp_medido_ts,
            f.pp_predicho_ts,
            f.pp_error_pct,
            f.tg_con_contexto_medido_ts
        );
    }
    let _ = writeln!(
        m,
        "\nAjuste, no validación: `a` y BW libres por mínimos cuadrados con los 4 puntos medidos (a = {:.2} ms, BW = {:.2} GB/s):\n\n| k | tg predicho | error |\n|---|---|---|",
        v.ajuste_libre.a_ms, v.ajuste_libre.bw_gb_s
    );
    for (k, p, e) in &v.ajuste_libre.filas {
        let _ = writeln!(m, "| {k} | {p:.2} | {e:+.1} % |");
    }
    let (a, b) = (&v.fracciones_predichas_k8, &v.fracciones_t05);
    let _ = writeln!(
        m,
        "\nFracción del tiempo de generación, k = 8: predicha por bytes contra medida en T0.5 (sin retocar).\n\n| parte | predicha | T0.5 |\n|---|---|---|\n| expertos | {:.1} % | {:.1} % |\n| atención | {:.1} % | {:.1} % |\n| router | {:.1} % | {:.1} % |\n| salida | {:.1} % | {:.1} % |",
        a.expertos, b.expertos, a.atencion, b.atencion, a.router, b.router, a.salida, b.salida
    );
}

pub fn markdown(i: &InformeGrande) -> String {
    use std::fmt::Write as _;
    let mut m = String::new();
    let _ = writeln!(m, "# Simulación grande (T0.8b)\n");
    let _ = writeln!(
        m,
        "Semilla {} · {} corridas · commit `{}` · meta {} tok/s. Solo hechos y supuestos marcados; la interpretación la hace Opus.\n",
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
        "\n## Nodos\n\n| nodo | BW (GB/s) | GFLOPS | RAM útil (GB) | origen |\n|---|---|---|---|---|"
    );
    for n in &i.nodos {
        let _ = writeln!(
            m,
            "| {} | {:.2} | {:.1} | {} | {} |",
            n.nombre,
            n.bw_bytes_ms / 1e6,
            n.flops_ms / 1e6,
            gb(n.ram_util_bytes),
            n.origen
        );
    }
    let _ = writeln!(
        m,
        "\n## Validación local: expert_used_count 2, 4, 8, 16 (OLMoE, principal)\n\nLas dos pruebas se informan; la segunda se registró antes de medir y no reemplaza a la primera."
    );
    for (titulo, v) in [
        ("Prueba 1", &i.validacion_expertos),
        ("Prueba 2", &i.validacion_expertos_tanda2),
    ] {
        match v {
            Some(v) => {
                let _ = writeln!(m, "\n### {}\n", v.descripcion);
                md_validacion(&mut m, v);
            }
            None => {
                let _ = writeln!(m, "\n### {titulo}\n\nNo hay el JSON medido.");
            }
        }
    }
    let _ = writeln!(
        m,
        "\n## Perfiles (de config.json de Hugging Face)\n\n| modelo | capas | parámetros (B) | activos (B) | Q4 (GB) | nodos mínimos | mínimo por RAM (cota) | capa mayor (GB) | entra en 10 | KV por pedido (MB) |\n|---|---|---|---|---|---|---|---|---|---|"
    );
    for p in &i.perfiles {
        let _ = writeln!(
            m,
            "| {} | {} | {:.1} | {:.1} | {} | {} | {} | {} | {} | {:.0} |",
            p.perfil.nombre,
            p.perfil.capas,
            p.parametros / 1e9,
            p.parametros_activos / 1e9,
            gb(p.bytes_q4),
            p.nodos_minimos.map_or(
                "no entra con la mezcla (una capa no cabe en un nodo chico)".into(),
                |n| n.to_string()
            ),
            p.nodos_minimos_por_ram,
            gb(p.capa_mayor_bytes),
            if p.entra_en_n_maximo {
                "sí"
            } else {
                "no entra"
            },
            p.kv_por_pedido_bytes / 1e6
        );
    }
    let _ = writeln!(
        m,
        "\n## Nodos mínimos y perfil de nodo\n\n`nodos mínimos` usa el perfil **mixta**: {}.\n\n| modelo | mínimos (mixta) | mínimos (11 GB iguales) | cota por RAM (mixta) | D5 con la mezcla (nodos, parte de expertos de la cabeza) | capa mayor (GB) |\n|---|---|---|---|---|---|",
        i.perfil_nodos_minimos
    );
    for p in &i.perfiles {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} |",
            p.perfil.nombre,
            p.nodos_minimos
                .map_or("no entra (una capa no cabe en un nodo chico)".into(), |n| n
                    .to_string()),
            p.nodos_minimos_11gb
                .map_or("no entra".into(), |n| n.to_string()),
            p.nodos_minimos_por_ram,
            p.nodos_minimos_d5_mezcla
                .map_or("no entra".into(), |(n, s)| format!(
                    "{n} ({:.1} %)",
                    s * 100.0
                )),
            gb(p.capa_mayor_bytes)
        );
    }
    for etiqueta in ["mixta", "11gb"] {
        let _ = writeln!(
            m,
            "\n## Anillo de capas, nodos «{etiqueta}» (N mínimo y N + 2; tg en tok/s; desglose de ms/token a 50 Mbps)\n\nN se toma como máximo entre los nodos mínimos y 3. Las filas con N > 10 son informativas (fuera del rango de la spec). El JSON trae las 9 combinaciones de RTT y Mbps con p50 y p95.\n\n| modelo | N | 3–10 | RTT | tg p50 @20 | tg p50 @50 | tg p50 @100 | tg p95 @50 | margen p50 @50 | margen p95 @50 | cómputo ms | RTT ms | bytes ms | otros ms | piso ms | cómputo / piso | prefill s | consulta s | nota |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
        );
        let filas: Vec<&FilaAnillo> = i.anillo.iter().filter(|f| f.nodos == etiqueta).collect();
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
            let c50 = con(50.0);
            let tok = |r: Option<&ResultadoAnillo>| {
                r.map_or("—".to_string(), |r| format!("{:.3}", r.tok_s_p50))
            };
            let _ = writeln!(
                m,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                f.modelo,
                f.n,
                if f.dentro_de_3_a_10 { "sí" } else { "no" },
                f.rtt_ms,
                tok(con(20.0)),
                tok(c50),
                tok(con(100.0)),
                c50.map_or("—".into(), |r| format!("{:.3}", r.tok_s_p95)),
                c50.map_or("—".into(), |r| format!("{:+.3}", r.margen_p50_tok_s)),
                c50.map_or("—".into(), |r| format!("{:+.3}", r.margen_p95_tok_s)),
                c50.map_or("—".into(), |r| format!("{:.1}", r.computo_ms)),
                c50.map_or("—".into(), |r| format!("{:.1}", r.rtt_ms)),
                c50.map_or("—".into(), |r| format!("{:.1}", r.bytes_ms)),
                c50.map_or("—".into(), |r| format!("{:.1}", r.otros_ms)),
                c50.map_or("—".into(), |r| format!("{:.1}", r.piso_ms)),
                c50.map_or("—".into(), |r| format!("{:.2}", r.computo_ms / r.piso_ms)),
                c50.map_or("—".into(), |r| format!("{:.1}", r.prefill_ms / 1000.0)),
                c50.map_or("—".into(), |r| format!("{:.1}", r.consulta_ms / 1000.0)),
                f.motivo.clone().unwrap_or_default()
            );
        }
    }
    let _ = writeln!(
        m,
        "\n## D5 con la mezcla (cabeza = principal; vale aunque una capa no entre en un nodo)\n\nLos expertos se reparten en proporción a la RAM libre. Cómputo de expertos optimista (reparto ideal entre los n nodos).\n\n| modelo | n | parte de expertos en la cabeza | P(remoto) | RTT | Mbps | tok/s | nota |\n|---|---|---|---|---|---|---|---|"
    );
    for f in &i.d5_mezcla {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            f.modelo,
            f.n.map_or("—".into(), |n| n.to_string()),
            f.fraccion_expertos_cabeza
                .map_or("—".into(), |s| format!("{:.1} %", s * 100.0)),
            f.p_remoto.map_or("—".into(), |s| format!("{s:.3}")),
            f.rtt_ms,
            f.ancho_banda_mbps,
            f.tok_s.map_or("—".into(), |s| format!("{s:.3}")),
            f.motivo.clone().unwrap_or_default()
        );
    }
    if let Some(q) = &i.prediccion_qwen3_30b {
        let _ = writeln!(
            m,
            "\n## Predicción antes de medir: {} entre la principal y MELINA\n\nQ4 = {:.1} GB; capas: principal {}, MELINA {} (más la salida). RAM necesaria por máquina (pesos + KV): principal {:.1} GB, MELINA {:.1} GB; RAM útil supuesta {:.1} y {:.1} GB (de 16 GB). RTT (mediana, Wi-Fi en máximo, T0.7): {} ms; {} Mbps (supuesto); cómputo de una pasada: {:.1} ms.\n\n| protocolo | viajes por token | tg (ms) | tg (tok/s) | pp512 (ms) | pp512 (tok/s) |\n|---|---|---|---|---|---|",
            q.modelo,
            q.q4_gb,
            q.capas_principal,
            q.capas_melina,
            q.ram_principal_gb,
            q.ram_melina_gb,
            q.ram_util_principal_gb,
            q.ram_util_melina_gb,
            q.rtt_ms_wifi_maximo,
            q.ancho_banda_mbps,
            q.computo_tg_ms
        );
        for r in &q.redes {
            let _ = writeln!(
                m,
                "| {} | {:.4} | {:.1} | {:.2} | {:.0} | {:.1} |",
                r.protocolo, r.viajes_por_token, r.tg_ms, r.tg_ts, r.pp512_ms, r.pp512_ts
            );
        }
        let _ = writeln!(m, "\n{}", q.nota);
    }
    let _ = writeln!(
        m,
        "\n## D5 con OLMoE: P(remoto) y fragilidad\n\nP(remoto) desde las trazas (expertos por id, fase generada) y por hipergeométrica. tok/s con la cabeza en la principal, 50 Mbps, RTT {}.\n\n| m | u | P(remoto) trazas | P(remoto) hipergeom. | P(viaje) trazas | viajes evitados | peso perdido si saltea | peso perdido medio | tok/s (P trazas) |\n|---|---|---|---|---|---|---|---|---|",
        i.d5_olmoe.first().map_or(String::new(), |f| f
            .rtt_ms
            .iter()
            .map(|r| format!("{r} ms"))
            .collect::<Vec<_>>()
            .join(" / "))
    );
    for f in &i.d5_olmoe {
        let _ = writeln!(
            m,
            "| {} | {:.0} % | {:.3} | {:.3} | {:.3} | {:.1} % | {:.2} % | {:.3} % | {} |",
            f.m,
            f.u * 100.0,
            f.p_remoto_trazas,
            f.p_remoto_hipergeometrica,
            f.p_viaje_trazas,
            f.viajes_evitados * 100.0,
            f.peso_perdido_si_saltea * 100.0,
            f.peso_perdido_medio * 100.0,
            f.tok_s_trazas
                .iter()
                .map(|x| format!("{x:.2}"))
                .collect::<Vec<_>>()
                .join(" / ")
        );
    }
    let _ = writeln!(
        m,
        "\nCalidad de la salida con expertos salteados: **no medida**.\n\n## D5 contra capas (nodos iguales a la principal, 50 Mbps, P(remoto) hipergeométrica)\n\n| modelo | RAM útil (GB) | RTT | nodos (capas) | tok/s capas | m (D5) | P(remoto) | tok/s D5 | conviene |\n|---|---|---|---|---|---|---|---|---|"
    );
    for f in &i.d5_contra_capas {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            f.modelo,
            f.ram_util_gb,
            f.rtt_ms,
            f.nodos_capas.map_or("—".into(), |n| n.to_string()),
            f.tok_s_capas.map_or("—".into(), |x| format!("{x:.3}")),
            f.m.map_or("—".into(), |x| x.to_string()),
            f.p_remoto.map_or("—".into(), |x| format!("{x:.3}")),
            f.tok_s_d5.map_or("—".into(), |x| format!("{x:.3}")),
            f.conviene
        );
    }
    let _ = writeln!(
        m,
        "\n## Varios pedidos en el anillo (N mínimo + 2, RTT y Mbps de `pedidos`)\n\n| modelo | N | pedidos | modo | tok/s total | ms/token p50 | ms/token p95 | KV por pedido (MB) | caben | entra |\n|---|---|---|---|---|---|---|---|---|---|"
    );
    for f in &i.pedidos {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {:.3} | {:.1} | {:.1} | {:.0} | {} | {} |",
            f.modelo,
            f.n,
            f.pedidos,
            f.modo,
            f.tok_s_total,
            f.ms_token_p50,
            f.ms_token_p95,
            f.kv_por_pedido_bytes / 1e6,
            f.caben,
            if f.entra { "sí" } else { "no" }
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

    /// Escenario con `base`: la seccion propia reemplaza a la de la base y el resto queda igual.
    #[test]
    fn base_reemplaza_la_seccion_entera_y_conserva_el_resto() {
        let raiz = rutas::raiz_repo().unwrap();
        let base = std::fs::read_to_string(raiz.join("sim/escenarios/grande.toml")).unwrap();
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("grande.toml"), &base).unwrap();
        let hijo = d.path().join("hijo.toml");
        std::fs::write(
            &hijo,
            "base = \"grande.toml\"
[consulta]
prompt = 7
respuesta = 9
[dos_maquinas]
rtt_ms = 5.0
",
        )
        .unwrap();
        let (h, rb) = leer_grande(&hijo).unwrap();
        let (b, sin) = leer_grande(&d.path().join("grande.toml")).unwrap();
        assert!(sin.is_none());
        assert_eq!(rb.unwrap(), d.path().join("grande.toml"));
        assert_eq!((h.consulta.prompt, h.consulta.respuesta), (7, 9));
        assert_ne!(b.consulta.prompt, 7);
        assert_eq!(h.dos_maquinas.unwrap().rtt_ms, Some(5.0));
        assert_eq!(h.corridas, b.corridas);
        assert_eq!(h.red.rtt_ms, b.red.rtt_ms);
    }

    #[test]
    fn base_inexistente_da_error_con_la_ruta() {
        let d = tempfile::tempdir().unwrap();
        let hijo = d.path().join("hijo.toml");
        std::fs::write(
            &hijo,
            "base = \"no-existe.toml\"
",
        )
        .unwrap();
        let e = leer_grande(&hijo).unwrap_err();
        assert!(e.contains("no-existe.toml"), "{e}");
    }

    #[test]
    fn base_encadenada_da_error() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("a.toml"),
            "base = \"b.toml\"
",
        )
        .unwrap();
        std::fs::write(
            d.path().join("b.toml"),
            "base = \"c.toml\"
",
        )
        .unwrap();
        let e = leer_grande(&d.path().join("a.toml")).unwrap_err();
        assert!(e.contains("sin encadenar"), "{e}");
    }

    /// Los archivos del repo (calibracion, perfiles, GGUF de OLMoE, lote y T0.5) con 4 corridas.
    /// El mismo archivo de escenario en las tres llamadas: su ruta entra al JSON.
    fn informes(semillas: &[u64]) -> Vec<String> {
        let raiz = rutas::raiz_repo().unwrap();
        let t = std::fs::read_to_string(raiz.join("sim/escenarios/grande.toml")).unwrap();
        assert!(t.contains("corridas = 300"));
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("grande.toml");
        std::fs::write(&ruta, t.replace("corridas = 300", "corridas = 4")).unwrap();
        semillas
            .iter()
            .map(|&s| serde_json::to_string_pretty(&generar(&raiz, &ruta, s).unwrap()).unwrap())
            .collect()
    }
    /// `redes` de la prediccion de Qwen para el escenario con `extra` agregado al final.
    fn redes_con(extra: &str) -> serde_json::Value {
        let raiz = rutas::raiz_repo().unwrap();
        let t = std::fs::read_to_string(raiz.join("sim/escenarios/grande.toml")).unwrap();
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("grande.toml");
        let t = t.replace("corridas = 300", "corridas = 4") + extra;
        std::fs::write(&ruta, t).unwrap();
        let v = serde_json::to_value(generar(&raiz, &ruta, 8).unwrap()).unwrap();
        v["prediccion_qwen3_30b"]["redes"].clone()
    }

    #[test]
    fn bytes_retorno_cero_no_cambia_la_prediccion_y_positivo_suma_su_transferencia() {
        // formula pura: con 0 bytes es exactamente la de antes
        let antes = 108.4 + 2.4975 * 5.0 + 2.0 * 0.4;
        assert_eq!(tg_rpc_ms(108.4, 2.4975, 5.0, 2.0, 0.4, 0.0, 170.8), antes);
        // 607744 bytes a 170,8 Mbps = 28,5 ms
        let con = tg_rpc_ms(108.4, 2.4975, 5.0, 2.0, 0.4, 607_744.0, 170.8);
        assert!((con - antes - 28.465).abs() < 0.01, "{con}");
        // escenario completo: la seccion sin bytes (ni rtt ni ancho de banda) da lo mismo que sin seccion
        let base = redes_con("");
        let cero = redes_con(
            "
[dos_maquinas]
bytes_retorno_por_token = 0.0
",
        );
        assert_eq!(base, cero);
        // con 500000 bytes a 50 Mbps (el supuesto): +80 ms por token exactos
        let mas = redes_con(
            "
[dos_maquinas]
bytes_retorno_por_token = 500000.0
",
        );
        let d = mas[0]["tg_ms"].as_f64().unwrap() - base[0]["tg_ms"].as_f64().unwrap();
        assert!((d - 80.0).abs() < 1e-6, "{d}");
        assert_eq!(mas[0]["pp512_ms"], base[0]["pp512_ms"]);
    }

    #[test]
    fn misma_semilla_mismo_json_byte_a_byte() {
        let v = informes(&[8, 8, 9]);
        assert_eq!(v[0], v[1]);
        assert_ne!(v[0], v[2]);
    }

    #[test]
    fn la_formula_de_parametros_da_el_conteo_del_gguf_de_olmoe_mas_menos_1_por_ciento() {
        let raiz = rutas::raiz_repo().unwrap();
        let p = perfil::cargar(&raiz.join("sim/modelos/olmoe-1b-7b-0924.toml")).unwrap();
        let g: PerfilGguf = serde_json::from_str(
            &std::fs::read_to_string(raiz.join("sim/modelos/olmoe-gguf.json")).unwrap(),
        )
        .unwrap();
        let formula = p.costos(g.bits_por_peso).parametros();
        let error = (formula - g.parametros).abs() / g.parametros;
        assert!(
            error < 0.01,
            "formula {formula} contra GGUF {} ({error})",
            g.parametros
        );
        // y el conteo del GGUF es el que reporta llama.cpp (docs/benchmarks/lote-...: model_n_params)
        let lote = std::fs::read_to_string(raiz.join("docs/benchmarks/lote-DESKTOP-3HOB43F.json"))
            .unwrap();
        let n: serde_json::Value = serde_json::from_str(&lote).unwrap();
        let llama = n[0]["model_n_params"].as_f64().unwrap();
        assert!(
            (g.parametros - llama).abs() / llama < 0.01,
            "{} contra {llama}",
            g.parametros
        );
    }

    #[test]
    fn los_cinco_perfiles_cargan_con_su_sha256_y_el_sha256_malo_falla() {
        let raiz = rutas::raiz_repo().unwrap();
        for id in [
            "olmoe-1b-7b-0924",
            "qwen3-30b-a3b",
            "glm-4.5-air",
            "qwen3-235b-a22b",
            "deepseek-v3",
        ] {
            let p = perfil::cargar(&raiz.join(format!("sim/modelos/{id}.toml"))).unwrap();
            assert!(p.url.starts_with("https://huggingface.co/"));
            assert!(p.campos["hidden"].valor.is_some());
        }
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x.json"), "{}").unwrap();
        std::fs::write(
            d.path().join("x.toml"),
            format!("nombre = \"x\"\nfuente = \"x.json\"\nurl = \"u\"\nsha256 = \"{}\"\natencion = \"gqa\"\n", "0".repeat(64)),
        )
        .unwrap();
        assert!(
            perfil::cargar(&d.path().join("x.toml"))
                .unwrap_err()
                .contains("sha256")
        );
    }

    fn perfil_de(id: &str) -> perfil::Perfil {
        let raiz = rutas::raiz_repo().unwrap();
        perfil::cargar(&raiz.join(format!("sim/modelos/{id}.toml"))).unwrap()
    }

    /// Totales de safetensors de la API de Hugging Face (`/api/models/<id>`, campo `total`).
    #[test]
    fn gpt_oss_120b_tiene_el_conteo_de_parametros_de_hugging_face_mas_menos_medio_por_ciento() {
        let p = perfil_de("gpt-oss-120b");
        assert_eq!((p.capas, p.expertos, p.usados), (36, 128, 4));
        let b = p.bits.as_ref().unwrap();
        assert_eq!(
            (b.expertos, b.resto, b.origen.as_str()),
            (4.25, 8.5, "supuesto")
        );
        assert_eq!(p.campos["moe_inter"].origen, "derivado");
        let c = p.costos(4.87);
        // Por capa: atencion 2880*4096 + 2*2880*512 + 4096*2880 y 128 expertos de 3*2880*2880.
        assert_eq!(c.capas[0].atencion.params, 26_542_080.0);
        assert_eq!(c.capas[0].expertos.params, 3_185_049_600.0);
        // Los expertos pesan 4,25 bits y lo demas 8,5.
        assert!((c.capas[0].expertos.bytes - 3_185_049_600.0 * 4.25 / 8.0).abs() < 1.0);
        assert!((c.capas[0].atencion.bytes - 26_542_080.0 * 8.5 / 8.0).abs() < 1.0);
        let hf = 116_829_156_672.0;
        let error = (c.parametros() - hf).abs() / hf;
        assert!(
            error < 0.005,
            "formula {} contra HF {hf} ({error})",
            c.parametros()
        );
    }

    #[test]
    fn qwen3_next_tiene_atencion_hibrida_y_le_falta_solo_la_capa_mtp_del_total_de_hugging_face() {
        let p = perfil_de("qwen3-next-80b-a3b-instruct");
        assert_eq!((p.capas, p.expertos, p.usados), (48, 512, 10));
        assert_eq!(p.compartidos, 1);
        let c = p.costos(4.87);
        // Capa 0 lineal (Gated DeltaNet) y capa 3 completa (con puerta en q).
        assert_eq!(c.capas[0].atencion.params, 33_718_272.0);
        assert_eq!(c.capas[3].atencion.params, 27_262_976.0);
        assert_eq!(c.capas[4].atencion.params, c.capas[0].atencion.params);
        let completas = (0..48)
            .filter(|&i| c.capas[i].atencion.params == 27_262_976.0)
            .count();
        assert_eq!(completas, 12);
        // KV solo de las 12 capas completas, repartido en las 48.
        assert!((p.kv_bytes_token_capa() - 2.0 * 2.0 * 256.0 * 2.0 * 12.0 / 48.0).abs() < 1e-9);
        // El total de HF (81.324.862.720) incluye la capa MTP (1553 tensores `mtp.*` en el indice):
        // lo que le falta a la formula es una capa completa, +- 5 %.
        let hf = 81_324_862_720.0;
        let capa: f64 = {
            let l = &c.capas[3];
            l.atencion.params + l.router.params + l.fijo.params + l.expertos.params + l.otros.params
        };
        let falta = hf - c.parametros();
        assert!(
            (falta - capa).abs() / capa < 0.05,
            "falta {falta} contra una capa {capa}"
        );
    }

    #[test]
    fn qwen3_30b_con_los_bits_del_gguf_da_los_bytes_totales_y_activos_del_gguf_medido() {
        let raiz = rutas::raiz_repo().unwrap();
        let q: PerfilGguf = serde_json::from_str(
            &std::fs::read_to_string(raiz.join("sim/modelos/qwen3-30b-a3b-gguf.json")).unwrap(),
        )
        .unwrap();
        // El mismo archivo que midio T0.8c.
        assert_eq!(
            q.sha256,
            "0d003f6662faee786ed5da3e31b29c978de5ae5d275c8794c606a7f3c01aa8f5"
        );
        let p = perfil_de("qwen3-30b-a3b");
        let c = p.costos(4.87);
        let total = (c.bytes() - q.bytes).abs() / q.bytes;
        assert!(
            total < 0.01,
            "total {} contra GGUF {} ({total})",
            c.bytes(),
            q.bytes
        );
        let activos = grande::bytes_activos(&c, p.usados, p.expertos);
        let gguf = grande::bytes_activos(&q.costos, p.usados, p.expertos);
        assert!(
            (activos - gguf).abs() / gguf < 0.01,
            "{activos} contra {gguf}"
        );
    }
}
