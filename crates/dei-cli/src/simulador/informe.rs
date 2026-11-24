// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Estructuras del informe de `dei simular` y su salida en Markdown.

use std::collections::BTreeMap;
use std::fmt::Write;

use serde::Serialize;

use super::motor::Resumen;

/// Margen de velocidad contra el que se compara (tokens/s).
pub const META_TOK_S: f64 = 2.0;

#[derive(Debug, Clone, Serialize)]
pub struct FilaCal {
    pub escenario: String,
    pub config: String,
    pub metrica: String,
    /// "ajuste" (un dato fijo un parametro), "validacion" (dato no usado para ajustar), "control"
    /// (comparacion sin criterio) o "modelo_nulo".
    pub tipo: String,
    pub medido: f64,
    pub origen_medido: String,
    pub predicho: f64,
    pub error_rel_pct: f64,
    pub criterio_pct: Option<f64>,
    pub dentro_del_criterio: Option<bool>,
    /// Aclaracion del escenario (p. ej. "no independiente").
    pub nota: Option<String>,
    /// Costo de red implicito en lo medido: tiempo medido menos el computo puro (ms por token
    /// en tg128; ms del prefill entero en pp512).
    pub red_medida_ms: f64,
    /// Lo mismo con el tiempo predicho.
    pub red_predicha_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilaVariante {
    pub etiqueta: String,
    pub parametros: BTreeMap<String, f64>,
    pub resumen: Resumen,
    /// `tok_s_p50 - 2`.
    pub margen_p50_tok_s: f64,
    /// `tok_s_p95 - 2` (el 5 % mas lento).
    pub margen_p95_tok_s: f64,
    /// Datos extra del barrido de cortes.
    pub extra: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultadoEscenario {
    pub numero: u32,
    pub id: String,
    pub descripcion: String,
    pub medido_ms_por_token: Option<f64>,
    pub variantes: Vec<FilaVariante>,
    pub notas: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AjustesInforme {
    pub viajes_por_token_rpc: Option<f64>,
    pub p_despertar: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Informe {
    pub tarea: String,
    pub semilla: u64,
    pub corridas: u32,
    pub commit: String,
    pub calibracion_sha256: String,
    pub ajustes: AjustesInforme,
    pub calibracion_y_validacion: Vec<FilaCal>,
    pub escenarios: Vec<ResultadoEscenario>,
    pub supuestos: Vec<String>,
}

fn f1(x: f64) -> String {
    format!("{x:.1}").replace('.', ",")
}

fn f2(x: f64) -> String {
    format!("{x:.2}").replace('.', ",")
}

fn signo(x: f64) -> String {
    format!("{x:+.2}").replace('.', ",")
}

pub fn a_json(i: &Informe) -> Result<String, String> {
    serde_json::to_string_pretty(i)
        .map(|t| format!("{t}\n"))
        .map_err(|e| e.to_string())
}

pub fn a_markdown(i: &Informe) -> String {
    let mut m = String::new();
    let _ = writeln!(m, "# T0.8 - Simulador de dos nodos\n");
    let _ = writeln!(
        m,
        "Solo hechos y supuestos marcados; la interpretacion la hace quien lee. Generado por `dei simular` (no editar a mano).\n"
    );
    let _ = writeln!(
        m,
        "- Semilla: {} · corridas por escenario: {} · commit: `{}` · sha256 de `sim/calibracion.json`: `{}`",
        i.semilla, i.corridas, i.commit, i.calibracion_sha256
    );
    let _ = writeln!(
        m,
        "- Ajustes (cada uno con un solo dato): viajes por token del RPC = {}; p_despertar sin latido = {}\n",
        i.ajustes
            .viajes_por_token_rpc
            .map_or("n/d".to_string(), |v| format!("{v:.4}").replace('.', ",")),
        i.ajustes
            .p_despertar
            .map_or("n/d".to_string(), |v| format!("{v:.5}").replace('.', ","))
    );
    let _ = writeln!(m, "## 1. Calibracion y validacion\n");
    let _ = writeln!(
        m,
        "Error = (predicho - medido) / medido. Medido y predicho en tokens/s (pp512 = tokens del prompt / tiempo de prefill sin pipeline). \"Red implicita\" = tiempo medido (o predicho) menos el computo puro del mismo reparto: ms por token en tg128, ms del prefill entero en pp512.\n"
    );
    let _ = writeln!(
        m,
        "| Escenario | Config | Metrica | Tipo | Medido (origen) | Predicho | Error | Criterio | Red implicita ms (medida / predicha) |"
    );
    let _ = writeln!(
        m,
        "| --- | --- | --- | --- | ---: | ---: | ---: | --- | ---: |"
    );
    for f in &i.calibracion_y_validacion {
        let criterio = match (f.criterio_pct, f.dentro_del_criterio) {
            (Some(c), Some(d)) => format!("±{c} %: {}", if d { "dentro" } else { "FUERA" }),
            _ => "-".to_string(),
        };
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} ({}) | {} | {} % | {} | {} / {} |",
            f.escenario,
            f.config,
            f.metrica,
            f.nota
                .as_ref()
                .map_or(f.tipo.clone(), |n| format!("{} ({n})", f.tipo)),
            f2(f.medido),
            f.origen_medido,
            f2(f.predicho),
            signo(f.error_rel_pct),
            criterio,
            f1(f.red_medida_ms),
            f1(f.red_predicha_ms)
        );
    }
    let mut ultimo = None;
    for e in &i.escenarios {
        if ultimo != Some(e.numero) {
            let _ = writeln!(m, "\n## Escenario {}\n", e.numero);
            ultimo = Some(e.numero);
        }
        let _ = writeln!(m, "### {} - {}\n", e.id, e.descripcion);
        if let Some(med) = e.medido_ms_por_token {
            let _ = writeln!(m, "Medido en T0.7/T0.4: {} ms/token.\n", f2(med));
        }
        if e.variantes.iter().any(|v| !v.extra.is_empty()) {
            tabla_cortes(&mut m, e);
        } else {
            tabla_escenario(&mut m, e);
        }
        for n in &e.notas {
            let _ = writeln!(m, "- {n}");
        }
        let _ = writeln!(m);
    }
    let _ = writeln!(m, "## Supuestos\n");
    for s in &i.supuestos {
        let _ = writeln!(m, "- {s}");
    }
    m
}

fn tabla_escenario(m: &mut String, e: &ResultadoEscenario) {
    let _ = writeln!(
        m,
        "| Variante | ms/token p50 | p95 | media | tok/s (p50) | Texto por viaje | Consulta p50 (s) | p95 (s) | Margen vs 2 tok/s (p50 / p95) |"
    );
    let _ = writeln!(
        m,
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    for v in &e.variantes {
        let r = &v.resumen;
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} / {} |",
            v.etiqueta,
            f1(r.ms_por_token.p50),
            f1(r.ms_por_token.p95),
            f1(r.ms_por_token.media),
            f2(r.tok_s_p50),
            r.texto_por_viaje.map_or("sin red".to_string(), f2),
            f2(r.consulta_ms.p50 / 1000.0),
            f2(r.consulta_ms.p95 / 1000.0),
            signo(v.margen_p50_tok_s),
            signo(v.margen_p95_tok_s)
        );
    }
}

fn tabla_cortes(m: &mut String, e: &ResultadoEscenario) {
    let _ = writeln!(
        m,
        "| Corte | ms/token p50 | p95 | tok/s (p50) | Prefill pipeline p50 (ms) | Prefill sin pipeline p50 (ms) |"
    );
    let _ = writeln!(m, "| --- | ---: | ---: | ---: | ---: | ---: |");
    for v in &e.variantes {
        let r = &v.resumen;
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} |",
            v.etiqueta,
            f1(r.ms_por_token.p50),
            f1(r.ms_por_token.p95),
            f2(r.tok_s_p50),
            f1(v.extra
                .get("prefill_pipeline_p50_ms")
                .copied()
                .unwrap_or(f64::NAN)),
            f1(v.extra
                .get("prefill_sin_pipeline_p50_ms")
                .copied()
                .unwrap_or(f64::NAN)),
        );
    }
}
