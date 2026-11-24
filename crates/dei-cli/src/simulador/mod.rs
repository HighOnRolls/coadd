// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei simular`: simulador de dos nodos (T0.8). El motor (`motor.rs`) es logica pura; este
//! modulo lee archivos, ajusta, valida y escribe el informe.

pub mod calibracion;
pub mod escenario;
pub mod esparsos;
pub mod gguf;
pub mod grande;
pub mod grande_cmd;
mod informe;
pub mod motor;
pub mod perfil;
pub mod ruteo;
#[cfg(test)]
pub mod sondeo;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use dei_ggml::Motor;

use self::calibracion::{Calibracion, InfoGguf};
use self::escenario::{Ajustes, EscToml};
use self::informe::{
    AjustesInforme, FilaCal, FilaVariante, Informe, META_TOK_S, ResultadoEscenario,
};
use self::motor::{Escenario, Prefill, Resumen, ajustar};
use crate::rutas;

/// Corridas de Monte Carlo por escenario.
pub const CORRIDAS: u32 = 2000;
pub const SEMILLA_POR_DEFECTO: u64 = 8;
const SALIDA: &str = "simulacion-dos-nodos";

pub struct Opciones {
    pub escenario: Option<PathBuf>,
    pub docs: Option<PathBuf>,
    pub semilla: u64,
}

/// `dei simular calibrar`: lee los archivos del repo y escribe `sim/calibracion.json`.
pub fn calibrar_comando(motor: &Motor, modelo: Option<PathBuf>) -> Result<(), String> {
    let raiz = rutas::raiz_repo()?;
    let ruta_modelo = modelo.or_else(|| std::env::var_os("DEI_MODELO_PRUEBA").map(PathBuf::from));
    let gguf = leer_gguf(motor, ruta_modelo.as_deref());
    let cal = calibracion::calibrar(&raiz, gguf);
    let ruta = calibracion::ruta_por_defecto(&raiz);
    let nulos = calibracion::escribir(&cal, &ruta)?;
    println!("calibracion escrita en {}", ruta.display());
    if nulos.is_empty() {
        println!("todos los valores salen de un archivo");
    } else {
        println!(
            "{} valores quedaron null (anotarlos en el reporte):",
            nulos.len()
        );
        for n in &nulos {
            println!("  {n}");
        }
    }
    Ok(())
}

fn leer_gguf(motor: &Motor, ruta: Option<&Path>) -> Result<InfoGguf, String> {
    let ruta = ruta.ok_or_else(|| {
        "no se dio un modelo: pasar --modelo o definir DEI_MODELO_PRUEBA".to_string()
    })?;
    let modelo = motor.cargar_modelo(ruta).map_err(|e| e.to_string())?;
    let info = modelo.info();
    let sha256 = dei_carga::sha256_archivo(ruta).map_err(|e| e.to_string())?;
    Ok(InfoGguf {
        ruta: ruta.display().to_string().replace('\\', "/"),
        sha256,
        capas: info.capas,
        n_embd: info.n_embd,
        expertos: info.expertos,
        expertos_usados: info.expertos_usados,
    })
}

/// `dei simular`: todos los escenarios de `sim/escenarios/` (o el archivo pedido).
pub fn simular_comando(op: &Opciones) -> Result<(), String> {
    let raiz = rutas::raiz_repo()?;
    let ruta_cal = calibracion::ruta_por_defecto(&raiz);
    let cal = calibracion::leer_calibracion(&ruta_cal)?;
    let sha = dei_carga::sha256_archivo(&ruta_cal).map_err(|e| e.to_string())?;
    let archivos = match &op.escenario {
        Some(a) => vec![a.clone()],
        None => listar_escenarios(&raiz.join("sim").join("escenarios"))?,
    };
    let mut escenarios = Vec::new();
    for a in &archivos {
        escenarios.extend(escenario::leer_archivo(a)?);
    }
    let docs = rutas::carpeta_docs(op.docs.as_deref())?;
    let informe = generar(&cal, &escenarios, op.semilla, &commit_del_repo(&raiz), &sha)?;
    let json = informe::a_json(&informe)?;
    let md = informe::a_markdown(&informe);
    for (ext, texto) in [("json", json), ("md", md)] {
        let ruta = docs.join(format!("{SALIDA}.{ext}"));
        std::fs::write(&ruta, texto).map_err(|e| format!("{}: {e}", ruta.display()))?;
        println!("escrito {}", ruta.display());
    }
    Ok(())
}

fn listar_escenarios(carpeta: &Path) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(carpeta)
        .map_err(|e| format!("{}: {e}", carpeta.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        // grande.toml (T0.8b) y esparsos.toml (T0.8d) son de otros modos: los corren
        // `dei simular grande` y `dei simular esparsos`.
        .filter(|p| {
            p.file_stem()
                .is_some_and(|x| x != "grande" && x != "esparsos")
        })
        .collect();
    v.sort();
    if v.is_empty() {
        return Err(format!("{} no tiene archivos .toml", carpeta.display()));
    }
    Ok(v)
}

fn commit_del_repo(raiz: &Path) -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(raiz)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or_else(
            || "desconocido".to_string(),
            |o| String::from_utf8_lossy(&o.stdout).trim().to_string(),
        )
}

/// `(pp512, tg128, origen)` medidos de una config o nodo de la calibracion.
fn medido(cal: &Calibracion, clave: &str) -> Result<(f64, f64, String), String> {
    let r = cal
        .configs
        .get(clave)
        .or_else(|| cal.nodos.get(clave))
        .ok_or_else(|| format!("la calibracion no tiene `{clave}`"))?;
    let ver = |v: &calibracion::Valor<f64>, que: &str| {
        v.valor.ok_or_else(|| {
            format!(
                "falta {que} de {clave}: {}",
                v.motivo.as_deref().unwrap_or("sin motivo")
            )
        })
    };
    Ok((
        ver(&r.pp512_ts, "pp512")?,
        ver(&r.tg128_ts, "tg128")?,
        r.tg128_ts.origen.clone().unwrap_or_default(),
    ))
}

fn rol(t: &EscToml) -> &str {
    t.rol.as_deref().unwrap_or("normal")
}

fn tok_s_pp(e: &Escenario, r: &Resumen) -> f64 {
    f64::from(e.consulta.prompt) / (r.prefill_ms.media / 1000.0)
}

/// Ajusta, valida y corre todos los escenarios.
pub fn generar(
    cal: &Calibracion,
    escenarios: &[EscToml],
    semilla: u64,
    commit: &str,
    calibracion_sha256: &str,
) -> Result<Informe, String> {
    let mut ids: Vec<&str> = escenarios.iter().map(|e| e.id.as_str()).collect();
    ids.sort_unstable();
    if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("el id de escenario `{}` esta repetido", w[0]));
    }
    let mut ajustes = Ajustes::default();
    // 1. viajes del RPC: B con el Wi-Fi en maximo (sin despertares).
    for t in escenarios.iter().filter(|t| rol(t) == "ajuste_viajes") {
        let clave = t.medido.as_deref().ok_or("el ajuste necesita `medido`")?;
        let objetivo = 1000.0 / medido(cal, clave)?.1;
        let base = escenario::construir(t, cal, &ajustes, Some(1.0), Some(0.0))?;
        let v = ajustar(
            |v| {
                let mut e = base.clone();
                e.red.viajes_por_token = v;
                Ok(e.montecarlo(CORRIDAS, semilla)?.ms_por_token.media)
            },
            objetivo,
            0.0,
            50.0,
        )
        .map_err(|m| format!("ajuste de viajes ({}): {m}", t.id))?;
        ajustes.viajes_rpc = Some(v);
    }
    // 2. p_despertar: B con el Wi-Fi original.
    for t in escenarios.iter().filter(|t| rol(t) == "ajuste_p_despertar") {
        let clave = t.medido.as_deref().ok_or("el ajuste necesita `medido`")?;
        let objetivo = 1000.0 / medido(cal, clave)?.1;
        let base = escenario::construir(t, cal, &ajustes, None, Some(0.0))?;
        let p = ajustar(
            |p| {
                let mut e = base.clone();
                e.red.p_despertar = p;
                Ok(e.montecarlo(CORRIDAS, semilla)?.ms_por_token.media)
            },
            objetivo,
            0.0,
            1.0,
        )
        .map_err(|m| format!("ajuste de p_despertar ({}): {m}", t.id))?;
        ajustes.p_despertar = Some(p);
    }
    let mut filas_cal = Vec::new();
    let mut resultados = Vec::new();
    for t in escenarios {
        let r = rol(t);
        match r {
            "normal" => resultados.push(correr_escenario(t, cal, &ajustes, semilla)?),
            "ajuste_viajes" | "ajuste_p_despertar" | "validacion" | "control" => {
                filas_cal.extend(filas_de_calibracion(t, cal, &ajustes, semilla)?);
            }
            otro => return Err(format!("escenario {}: rol `{otro}` desconocido", t.id)),
        }
    }
    Ok(Informe {
        tarea: "T0.8".to_string(),
        semilla,
        corridas: CORRIDAS,
        commit: commit.to_string(),
        calibracion_sha256: calibracion_sha256.to_string(),
        ajustes: AjustesInforme {
            viajes_por_token_rpc: ajustes.viajes_rpc,
            p_despertar: ajustes.p_despertar,
        },
        calibracion_y_validacion: filas_cal,
        escenarios: resultados,
        supuestos: supuestos(),
    })
}

fn filas_de_calibracion(
    t: &EscToml,
    cal: &Calibracion,
    ajustes: &Ajustes,
    semilla: u64,
) -> Result<Vec<FilaCal>, String> {
    let clave = t
        .medido
        .as_deref()
        .ok_or("el escenario necesita `medido`")?;
    let (pp, tg, origen) = medido(cal, clave)?;
    let (viajes, p) = match rol(t) {
        "ajuste_viajes" => (ajustes.viajes_rpc, Some(0.0)),
        "ajuste_p_despertar" => (None, ajustes.p_despertar),
        _ => (None, None),
    };
    let e = escenario::construir(t, cal, ajustes, viajes, p)?;
    let r = e.montecarlo(CORRIDAS, semilla)?;
    // Mismo reparto sin red (sin viajes ni bytes): solo computo. Lo que sobra hasta lo medido o
    // lo predicho es el costo de red implicito.
    let mut sin_red = e.clone();
    sin_red.red.viajes_por_token = 0.0;
    sin_red.red.ancho_banda_mbps = f64::INFINITY;
    sin_red.red.pausa_s = 0.0;
    let c = sin_red.montecarlo(CORRIDAS, semilla)?;
    let fila = |metrica: &str,
                tipo: &str,
                medido: f64,
                predicho: f64,
                red_medida_ms: f64,
                red_predicha_ms: f64| {
        let error = (predicho - medido) / medido * 100.0;
        FilaCal {
            escenario: t.id.clone(),
            config: clave.to_string(),
            metrica: metrica.to_string(),
            tipo: tipo.to_string(),
            medido,
            origen_medido: origen.clone(),
            predicho,
            error_rel_pct: error,
            criterio_pct: t.criterio_pct,
            dentro_del_criterio: t.criterio_pct.map(|c| error.abs() <= c),
            nota: t.nota.clone(),
            red_medida_ms,
            red_predicha_ms,
        }
    };
    let (tipo_tg, tipo_pp) = match rol(t) {
        "validacion" => ("validacion", "validacion"),
        "control" => ("control", "control"),
        _ => ("ajuste", "validacion"),
    };
    let prompt = f64::from(e.consulta.prompt);
    let mut filas = vec![
        fila(
            "tg128 (tok/s)",
            tipo_tg,
            tg,
            1000.0 / r.ms_por_token.media,
            1000.0 / tg - c.ms_por_token.media,
            r.ms_por_token.media - c.ms_por_token.media,
        ),
        fila(
            "pp512 (tok/s)",
            tipo_pp,
            pp,
            tok_s_pp(&e, &r),
            prompt / pp * 1000.0 - c.prefill_ms.media,
            r.prefill_ms.media - c.prefill_ms.media,
        ),
    ];
    // Modelo nulo (T0.8j): "predecir" esta config con el tg medido de otra.
    if let Some(otra) = &t.nulo {
        let (_, tg_nulo, _) = medido(cal, otra)?;
        let mut f = fila("tg128 (tok/s)", "modelo_nulo", tg, tg_nulo, 0.0, 0.0);
        f.config = format!("{clave} (nulo: tg de {otra})");
        filas.push(f);
    }
    Ok(filas)
}

fn correr_escenario(
    t: &EscToml,
    cal: &Calibracion,
    ajustes: &Ajustes,
    semilla: u64,
) -> Result<ResultadoEscenario, String> {
    let base = escenario::construir(t, cal, ajustes, None, None)?;
    let variantes = escenario::variantes(t, &base)?;
    let con_cortes = t.barrido.as_ref().is_some_and(|b| b.cortes.is_some());
    let mut filas = Vec::new();
    for v in variantes {
        let r = v.escenario.montecarlo(CORRIDAS, semilla)?;
        let mut extra = BTreeMap::new();
        if con_cortes {
            // Prefill de las dos formas, para ver si conviene un corte distinto por fase.
            let mut a = v.escenario.clone();
            a.prefill = Prefill::SinPipeline;
            let mut b = v.escenario.clone();
            b.prefill = Prefill::Pipeline {
                trozo: match v.escenario.prefill {
                    Prefill::Pipeline { trozo } => trozo,
                    Prefill::SinPipeline => 64,
                },
            };
            extra.insert(
                "prefill_sin_pipeline_p50_ms".to_string(),
                a.montecarlo(CORRIDAS, semilla)?.prefill_ms.p50,
            );
            extra.insert(
                "prefill_pipeline_p50_ms".to_string(),
                b.montecarlo(CORRIDAS, semilla)?.prefill_ms.p50,
            );
        }
        let mut parametros = v.parametros.clone();
        parametros.insert(
            "viajes_por_token".to_string(),
            v.escenario.red.viajes_por_token,
        );
        parametros.insert("p_despertar".to_string(), v.escenario.red.p_despertar);
        parametros.insert(
            "latido_ms".to_string(),
            v.escenario.red.latido_ms.unwrap_or(0.0),
        );
        filas.push(FilaVariante {
            etiqueta: v.etiqueta,
            parametros,
            margen_p50_tok_s: r.tok_s_p50 - META_TOK_S,
            margen_p95_tok_s: r.tok_s_p95 - META_TOK_S,
            resumen: r,
            extra,
        });
    }
    let mut notas = Vec::new();
    if con_cortes {
        let mejor = |f: &dyn Fn(&FilaVariante) -> f64| {
            filas
                .iter()
                .min_by(|a, b| f(a).total_cmp(&f(b)))
                .map(|v| v.etiqueta.clone())
        };
        notas.push(format!(
            "Corte con menos ms/token (p50): {}",
            mejor(&|v| v.resumen.ms_por_token.p50).unwrap_or_default()
        ));
        notas.push(format!(
            "Corte con menos tiempo de prefill en pipeline (p50): {}",
            mejor(&|v| v.extra["prefill_pipeline_p50_ms"]).unwrap_or_default()
        ));
        notas.push(format!(
            "Corte con menos tiempo de prefill sin pipeline (p50): {}",
            mejor(&|v| v.extra["prefill_sin_pipeline_p50_ms"]).unwrap_or_default()
        ));
    }
    let medido_ms = t
        .medido
        .as_deref()
        .map(|c| medido(cal, c).map(|m| 1000.0 / m.1))
        .transpose()?;
    Ok(ResultadoEscenario {
        numero: t.numero,
        id: t.id.clone(),
        descripcion: t.descripcion.clone(),
        medido_ms_por_token: medido_ms,
        variantes: filas,
        notas,
    })
}

fn supuestos() -> Vec<String> {
    [
        "Ancho de banda por defecto 50 Mbps: no se midio (el enlace nominal del Wi-Fi era 433,3 Mbps); se barre 20/50/100.",
        "Bytes por salto = n_embd x 4 (f32) x tokens de la pasada; la vuelta al origen se cuenta como un salto mas. El RPC de llama.cpp tambien devuelve los logits al cliente: no esta modelado.",
        "t_lote de MELINA: no se midio; se aplica la proporcion t_lote(b) / t_lote(1) de la principal a ms_token_tg de MELINA (SUPUESTO). t_lote(1) de la principal (llama-bench -p 1) difiere de su tg128; con b = 1 el simulador usa siempre ms_token_tg.",
        "t_lote se midio con el contexto vacio; con 300 tokens de contexto la atencion cuesta algo mas.",
        "tokens_por_pasada = 1,70 es el valor simulado de T0.6, no medido en una generacion real.",
        "El latido no tiene costo propio en el simulador (ni tiempo ni bytes).",
        "RTT: se usan los pings principal -> MELINA de T0.7 como RTT por viaje; despierto = ping en caliente, dormido = ping en frio de la misma condicion de Wi-Fi.",
        "La salida cuenta como 1/17 del modelo; en T0.5 la salida pesaba 8,8 % del tiempo de la generacion (tiempos-capa-DESKTOP-3HOB43F.json).",
        "Prefill en pipeline: los RTT del anillo se pagan una sola vez; el enlace es una etapa propia.",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::simulador::calibracion::calibrar;

    fn escribir(raiz: &Path, rel: &str, contenido: &str) {
        let ruta = raiz.join(rel);
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(ruta, contenido).unwrap();
    }

    fn bench(pp: f64, tg: f64) -> String {
        format!(
            r#"[{{"n_prompt":512,"n_gen":0,"avg_ts":{pp}}},{{"n_prompt":0,"n_gen":128,"avg_ts":{tg}}}]"#
        )
    }

    /// Carpeta con datos sinteticos (no son datos de T0.7).
    pub(crate) fn raiz_sintetica() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let c = "docs/benchmarks/crudos-rpc";
        escribir(r, &format!("{c}/principal-A.json"), &bench(80.0, 25.0));
        escribir(r, &format!("{c}/melina-D.json"), &bench(130.0, 24.0));
        escribir(r, &format!("{c}/principal-B-b.json"), &bench(75.0, 17.0));
        escribir(
            r,
            &format!("{c}/principal-resumen-a.json"),
            r#"{"configs":[{"config":"B","pp512_ts":75.0,"tg128_ts":15.0},{"config":"C","pp512_ts":120.0,"tg128_ts":19.0}]}"#,
        );
        let caliente = r#"{"muestras_ms":[5,6,7,8,9,6,5,7,6,6,5,8,7,6,5,6,7,8,6,5]}"#;
        let frio = "tiempo=70ms\ntiempo=80ms\ntiempo=90ms\ntiempo=60ms\n";
        for (p, ext, cont) in [
            ("principal-ping-caliente-a", "json", caliente),
            ("principal-ping-caliente-b", "json", caliente),
            ("principal-ping-frio-a", "txt", frio),
            ("principal-ping-frio-b", "txt", "tiempo=6ms\ntiempo=7ms\n"),
        ] {
            escribir(r, &format!("{c}/{p}.{ext}"), cont);
        }
        escribir(
            r,
            "docs/benchmarks/lote-DESKTOP-3HOB43F.json",
            r#"[{"n_prompt":1,"n_gen":0,"avg_ns":50000000},{"n_prompt":2,"n_gen":0,"avg_ns":70000000},{"n_prompt":5,"n_gen":0,"avg_ns":110000000},{"n_prompt":8,"n_gen":0,"avg_ns":160000000}]"#,
        );
        d
    }

    pub(crate) fn calibracion_sintetica() -> (tempfile::TempDir, Calibracion) {
        let d = raiz_sintetica();
        let gguf = InfoGguf {
            ruta: "modelo.gguf".to_string(),
            sha256: "0".repeat(64),
            capas: 16,
            n_embd: 2048,
            expertos: Some(64),
            expertos_usados: Some(8),
        };
        let cal = calibrar(d.path(), Ok(gguf));
        (d, cal)
    }

    const TOML: &str = r#"
[[escenario]]
numero = 1
id = "principal-sola"
descripcion = "local"
medido = "principal"
[escenario.reparto]
local = "principal"

[[escenario]]
numero = 0
id = "cal-B-maximo"
descripcion = "ajuste de viajes"
rol = "ajuste_viajes"
medido = "B_maximo"
prompt_tokens = 512
[escenario.reparto]
origen = "principal"
capas = [{ nodo = "principal", desde = 0, hasta = 7 }, { nodo = "melina", desde = 8, hasta = 15 }]
[escenario.red]
viajes_por_token = 1.0
condicion = "maximo"
pausa_s = 0.0

[[escenario]]
numero = 0
id = "cal-B-original"
descripcion = "ajuste de p"
rol = "ajuste_p_despertar"
medido = "B_original"
prompt_tokens = 512
[escenario.reparto]
origen = "principal"
capas = [{ nodo = "principal", desde = 0, hasta = 7 }, { nodo = "melina", desde = 8, hasta = 15 }]
[escenario.red]
viajes_por_token = "rpc"
p_despertar = "ajustado"
pausa_s = 0.0

[[escenario]]
numero = 6
id = "propio-adivinar"
descripcion = "adivinar"
[escenario.reparto]
origen = "principal"
capas = [{ nodo = "principal", desde = 0, hasta = 7 }, { nodo = "melina", desde = 8, hasta = 15 }]
[escenario.red]
viajes_por_token = 1.0
latido_ms = 100.0
[escenario.prefill]
modo = "pipeline"
[escenario.adivinar]
d = [2, 4]
tokens_por_pasada = [1.0, 1.7]
[escenario.barrido]
ancho_banda_mbps = [20.0, 100.0]

[[escenario]]
numero = 7
id = "cortes"
descripcion = "cortes"
[escenario.reparto]
capas = []
[escenario.red]
viajes_por_token = 1.0
latido_ms = 100.0
[escenario.prefill]
modo = "pipeline"
[escenario.barrido]
cortes = ["principal", "melina"]
"#;

    fn escenarios() -> Vec<EscToml> {
        toml::from_str::<escenario::Archivo>(TOML)
            .unwrap()
            .escenario
    }

    #[test]
    fn misma_semilla_mismo_json_byte_a_byte() {
        let (_d, cal) = calibracion_sintetica();
        let a = informe::a_json(&generar(&cal, &escenarios(), 8, "abc", "sha").unwrap()).unwrap();
        let b = informe::a_json(&generar(&cal, &escenarios(), 8, "abc", "sha").unwrap()).unwrap();
        assert_eq!(a, b);
        let c = informe::a_json(&generar(&cal, &escenarios(), 9, "abc", "sha").unwrap()).unwrap();
        assert_ne!(a, c);
    }

    #[test]
    fn los_ajustes_reproducen_lo_medido_y_el_informe_trae_todos_los_escenarios() {
        let (_d, cal) = calibracion_sintetica();
        let i = generar(&cal, &escenarios(), 8, "abc", "sha").unwrap();
        for f in i
            .calibracion_y_validacion
            .iter()
            .filter(|f| f.tipo == "ajuste")
        {
            assert!(f.error_rel_pct.abs() < 0.5, "{f:?}");
        }
        assert!(i.ajustes.viajes_por_token_rpc.unwrap() > 0.0);
        let por_id = |id: &str| i.escenarios.iter().find(|e| e.id == id).unwrap();
        // 2 valores de tokens/pasada x 2 de D x 2 anchos de banda.
        assert_eq!(por_id("propio-adivinar").variantes.len(), 8);
        assert_eq!(por_id("cortes").variantes.len(), 15);
        assert_eq!(por_id("cortes").notas.len(), 3);
        let local = &por_id("principal-sola").variantes[0];
        assert!(local.resumen.texto_por_viaje.is_none());
        assert!((local.resumen.ms_por_token.media - 40.0).abs() < 1e-6);
    }

    #[test]
    fn un_id_repetido_es_un_error() {
        let (_d, cal) = calibracion_sintetica();
        let mut e = escenarios();
        e.push(e[0].clone());
        assert!(
            generar(&cal, &e, 8, "abc", "sha")
                .unwrap_err()
                .contains("repetido")
        );
    }

    /// T0.8b: el modo «fracciones» (con N = 2 nodos) sigue dando, byte a byte, el JSON de T0.8
    /// que esta commiteado, con su misma semilla, commit y sha256 de la calibracion.
    #[test]
    fn fracciones_con_dos_nodos_reproduce_el_json_de_dos_nodos() {
        let raiz = rutas::raiz_repo().unwrap();
        let commiteado =
            std::fs::read_to_string(raiz.join("docs/benchmarks/simulacion-dos-nodos.json"))
                .unwrap();
        let j: serde_json::Value = serde_json::from_str(&commiteado).unwrap();
        let cal = calibracion::leer_calibracion(&calibracion::ruta_por_defecto(&raiz)).unwrap();
        let mut esc = Vec::new();
        for a in listar_escenarios(&raiz.join("sim").join("escenarios")).unwrap() {
            assert!(!a.ends_with("grande.toml") && !a.ends_with("esparsos.toml"));
            esc.extend(escenario::leer_archivo(&a).unwrap());
        }
        let i = generar(
            &cal,
            &esc,
            j["semilla"].as_u64().unwrap(),
            j["commit"].as_str().unwrap(),
            j["calibracion_sha256"].as_str().unwrap(),
        )
        .unwrap();
        assert!(
            informe::a_json(&i).unwrap() == commiteado,
            "el JSON de dos nodos cambio"
        );
    }

    /// T0.8j, control de regresion: sin retorno y con el ajuste en B con el Wi-Fi en maximo a 50
    /// Mbps (como en T0.8), `viajes_por_token` vuelve a 2,4975.
    #[test]
    fn sin_retorno_el_ajuste_de_b_maximo_da_2_4975_de_t08() {
        let raiz = rutas::raiz_repo().unwrap();
        let cal = calibracion::leer_calibracion(&calibracion::ruta_por_defecto(&raiz)).unwrap();
        let t: escenario::Archivo = toml::from_str(
            r#"
[[escenario]]
numero = 0
id = "cal-B-maximo"
descripcion = "ajuste como en T0.8"
rol = "ajuste_viajes"
medido = "B_maximo"
prompt_tokens = 512
[escenario.reparto]
origen = "principal"
capas = [{ nodo = "principal", desde = 0, hasta = 7 }, { nodo = "melina", desde = 8, hasta = 15 }]
[escenario.red]
viajes_por_token = 1.0
condicion = "maximo"
p_despertar = 0.0
pausa_s = 0.0
"#,
        )
        .unwrap();
        let i = generar(&cal, &t.escenario, SEMILLA_POR_DEFECTO, "test", "test").unwrap();
        let v = i.ajustes.viajes_por_token_rpc.unwrap();
        assert!((v - 2.4975).abs() < 0.001, "{v}");
    }

    /// Corre calibrar y simular sobre los archivos reales del repo (sin modelo: usa el JSON de
    /// la base para el GGUF si `DEI_MODELO_PRUEBA` no esta). `cargo test -- --ignored`.
    #[test]
    #[ignore = "usa los archivos reales de docs/benchmarks y sim/escenarios"]
    fn calibrar_y_simular_sobre_los_archivos_reales() {
        let raiz = rutas::raiz_repo().unwrap();
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("definir DEI_MODELO_PRUEBA");
        // Un solo Motor por proceso: llama.cpp no admite iniciar el backend dos veces.
        let gguf = leer_gguf(crate::referencia::tests::motor(), Some(Path::new(&ruta))).unwrap();
        let cal = calibrar(&raiz, Ok(gguf));
        let nulos = calibracion::nulos(&serde_json::to_value(&cal).unwrap());
        assert!(
            nulos.iter().all(|n| !n.contains("nodos")),
            "faltan datos de los nodos: {nulos:?}"
        );
        let mut esc = Vec::new();
        for a in listar_escenarios(&raiz.join("sim").join("escenarios")).unwrap() {
            esc.extend(escenario::leer_archivo(&a).unwrap());
        }
        let i = generar(&cal, &esc, SEMILLA_POR_DEFECTO, "test", "test").unwrap();
        assert!(i.escenarios.len() >= 6);
    }
}
