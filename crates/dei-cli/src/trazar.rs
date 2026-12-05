// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei trazar`: tiempo por capa (atencion, router, expertos) y expertos elegidos por token.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use dei_ggml::{
    COMMIT_LLAMA_CPP, Fase, Modelo, Motor, OpcionesGeneracion, OpcionesTraza, PasoRuteo,
    TiempoDecode, VERSION_LLAMA_CPP_2,
};
use serde::{Deserialize, Serialize};

use crate::bench::{Estadistica, estadistica, fecha_iso};
use crate::rutas;

const PROMPTS_POR_DEFECTO: &str = include_str!("../../../docs/benchmarks/prompts-ruteo.json");
const REPETICIONES_SOBRECARGA: usize = 3;
/// Tokens que se generan en cada corrida de la medicion de sobrecarga.
const TOKENS_SOBRECARGA: u32 = 128;

pub struct Opciones {
    pub prompts: Option<PathBuf>,
    /// Carpeta de las trazas; por defecto `<raiz del repo>/trazas`.
    pub salida: Option<PathBuf>,
    /// Carpeta de los resumenes; por defecto `<raiz del repo>/docs/benchmarks`.
    pub docs: Option<PathBuf>,
    pub max_tokens: u32,
    pub hilos_pedidos: u32,
    /// Omite la sobrecarga (12 generaciones de 128 tokens) y el sha256 del modelo.
    pub sin_sobrecarga: bool,
}

#[derive(Deserialize, Debug)]
struct Prompt {
    id: String,
    origen: String,
    texto: String,
}

/// Una linea de `trazas/<equipo>/<id>.jsonl`.
#[derive(Serialize)]
struct LineaTraza<'a> {
    fase: &'static str,
    pos: u32,
    token: i32,
    texto: String,
    expertos: &'a [Vec<u8>],
    pesos: &'a [Vec<f32>],
}

#[derive(Serialize, Debug, PartialEq)]
struct CapaMedia {
    capa: usize,
    atencion_ms: f64,
    router_ms: f64,
    expertos_ms: f64,
}

/// Promedio por decode de una fase.
#[derive(Serialize, Debug, PartialEq)]
struct ResumenFase {
    decodes: usize,
    tokens: u64,
    entrada_ms: f64,
    capas: Vec<CapaMedia>,
    salida_ms: f64,
    fuera_ms: f64,
    total_ms: f64,
    atencion_pct: f64,
    router_pct: f64,
    expertos_pct: f64,
    /// Entrada, salida y fuera juntos.
    resto_pct: f64,
}

#[derive(Serialize, Debug)]
struct InfoPrompt {
    id: String,
    origen: String,
    tokens_prompt: u32,
    tokens_generados: usize,
}

#[derive(Serialize, Debug)]
struct Sobrecarga {
    modo: &'static str,
    tg_tps: Estadistica,
    /// Caida de tg respecto de `sin traza`, en %.
    caida_pct: f64,
}

#[derive(Serialize, Debug)]
struct Informe {
    fecha: String,
    equipo: String,
    cpu: String,
    hilos: u32,
    hilos_pedidos: u32,
    modelo: String,
    sha256: String,
    llama_cpp_2: String,
    llama_cpp_commit: String,
    max_tokens: u32,
    prompts: Vec<InfoPrompt>,
    fase_generada: Option<ResumenFase>,
    fase_prompt: Option<ResumenFase>,
    sobrecarga: Vec<Sobrecarga>,
}

/// Promedio por decode; None si no hay decodes.
fn resumir(decodes: &[&TiempoDecode]) -> Option<ResumenFase> {
    let n = decodes.len();
    let primero = decodes.first()?;
    let n_f = n as f64;
    let media = |f: &dyn Fn(&TiempoDecode) -> f64| decodes.iter().map(|d| f(d)).sum::<f64>() / n_f;
    let capas: Vec<CapaMedia> = (0..primero.capas.len())
        .map(|c| CapaMedia {
            capa: c,
            atencion_ms: media(&|d| d.capas.get(c).map_or(0.0, |x| x.atencion_ms)),
            router_ms: media(&|d| d.capas.get(c).map_or(0.0, |x| x.router_ms)),
            expertos_ms: media(&|d| d.capas.get(c).map_or(0.0, |x| x.expertos_ms)),
        })
        .collect();
    let total_ms = media(&|d| d.total_ms);
    let pct = |ms: f64| {
        if total_ms > 0.0 {
            ms / total_ms * 100.0
        } else {
            0.0
        }
    };
    let atencion: f64 = capas.iter().map(|c| c.atencion_ms).sum();
    let router: f64 = capas.iter().map(|c| c.router_ms).sum();
    let expertos: f64 = capas.iter().map(|c| c.expertos_ms).sum();
    let (entrada_ms, salida_ms, fuera_ms) = (
        media(&|d| d.entrada_ms),
        media(&|d| d.salida_ms),
        media(&|d| d.fuera_ms),
    );
    Some(ResumenFase {
        decodes: n,
        tokens: decodes.iter().map(|d| u64::from(d.tokens)).sum(),
        entrada_ms,
        capas,
        salida_ms,
        fuera_ms,
        total_ms,
        atencion_pct: pct(atencion),
        router_pct: pct(router),
        expertos_pct: pct(expertos),
        resto_pct: pct(entrada_ms + salida_ms + fuera_ms),
    })
}

fn leer_prompts(ruta: Option<&Path>) -> Result<Vec<Prompt>, String> {
    match ruta {
        Some(r) => {
            parsear_prompts(&fs::read_to_string(r).map_err(|e| format!("{}: {e}", r.display()))?)
        }
        None => parsear_prompts(PROMPTS_POR_DEFECTO),
    }
}

fn parsear_prompts(texto: &str) -> Result<Vec<Prompt>, String> {
    let prompts: Vec<Prompt> =
        serde_json::from_str(texto).map_err(|e| format!("JSON de prompts invalido: {e}"))?;
    if prompts.is_empty() {
        return Err("el JSON de prompts esta vacio".into());
    }
    for (i, p) in prompts.iter().enumerate() {
        // El id es parte del nombre de archivo: solo caracteres seguros.
        let valido = !p.id.is_empty()
            && p.id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !valido {
            return Err(format!(
                "id de prompt no valido {:?} (solo letras, numeros, - y _)",
                p.id
            ));
        }
        if p.texto.trim().is_empty() {
            return Err(format!("el prompt {:?} no tiene texto", p.id));
        }
        if prompts[..i].iter().any(|otro| otro.id == p.id) {
            return Err(format!("id de prompt repetido: {:?}", p.id));
        }
    }
    Ok(prompts)
}

fn escribir_jsonl(ruta: &Path, modelo: &Modelo, pasos: &[PasoRuteo]) -> Result<(), String> {
    let archivo = File::create(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let mut salida = BufWriter::new(archivo);
    for p in pasos {
        let linea = LineaTraza {
            fase: match p.fase {
                Fase::Prompt => "prompt",
                Fase::Generado => "generado",
            },
            pos: p.pos,
            token: p.token,
            texto: modelo.texto_de_token(p.token),
            expertos: &p.expertos,
            pesos: &p.pesos,
        };
        serde_json::to_writer(&mut salida, &linea).map_err(|e| e.to_string())?;
        salida.write_all(b"\n").map_err(|e| e.to_string())?;
    }
    salida
        .flush()
        .map_err(|e| format!("{}: {e}", ruta.display()))
}

/// tg en tokens/s de una generacion con el prompt de referencia.
fn tg_con_modo(
    modelo: &Modelo,
    motor: &Motor,
    opciones: &OpcionesGeneracion,
    traza: OpcionesTraza,
) -> Result<f64, String> {
    let (g, _) = modelo
        .generar_trazado(motor, crate::PROMPT_POR_DEFECTO, opciones, traza)
        .map_err(|e| e.to_string())?;
    if g.ms_generacion <= 0.0 || g.tokens.is_empty() {
        return Err("la generacion de la medicion de sobrecarga no produjo tokens".into());
    }
    Ok(g.tokens.len() as f64 / (g.ms_generacion / 1000.0))
}

/// 3 repeticiones de cada modo, intercaladas para que la deriva del equipo no favorezca a uno.
fn medir_sobrecarga(modelo: &Modelo, motor: &Motor, hilos: u32) -> Result<Vec<Sobrecarga>, String> {
    let modos: [(&'static str, OpcionesTraza); 4] = [
        ("sin traza", OpcionesTraza::default()),
        (
            "solo tiempos",
            OpcionesTraza {
                tiempos: true,
                ruteo: false,
            },
        ),
        (
            "solo ruteo",
            OpcionesTraza {
                tiempos: false,
                ruteo: true,
            },
        ),
        (
            "tiempos y ruteo",
            OpcionesTraza {
                tiempos: true,
                ruteo: true,
            },
        ),
    ];
    let opciones = OpcionesGeneracion {
        max_tokens: TOKENS_SOBRECARGA,
        hilos,
        ..OpcionesGeneracion::default()
    };
    let mut muestras: Vec<Vec<f64>> = vec![Vec::new(); modos.len()];
    for repeticion in 0..REPETICIONES_SOBRECARGA {
        for (i, (nombre, traza)) in modos.iter().enumerate() {
            let tps = tg_con_modo(modelo, motor, &opciones, *traza)?;
            println!(
                "sobrecarga {}/{REPETICIONES_SOBRECARGA} {nombre}: {tps:.1} tok/s",
                repeticion + 1
            );
            muestras[i].push(tps);
        }
    }
    let base = estadistica(&muestras[0]).media;
    Ok(modos
        .iter()
        .zip(&muestras)
        .map(|((modo, _), m)| {
            let tg_tps = estadistica(m);
            Sobrecarga {
                modo,
                tg_tps,
                caida_pct: (base - tg_tps.media) / base * 100.0,
            }
        })
        .collect())
}

fn tabla_fase(r: &ResumenFase) -> String {
    let mut t =
        String::from("| capa | atención (ms) | router (ms) | expertos (ms) |\n|---|---|---|---|\n");
    for c in &r.capas {
        let _ = writeln!(
            t,
            "| {} | {:.2} | {:.2} | {:.2} |",
            c.capa, c.atencion_ms, c.router_ms, c.expertos_ms
        );
    }
    let _ = writeln!(
        t,
        "\nEntrada {:.2} ms · salida {:.2} ms · fuera {:.2} ms · total {:.2} ms por decode.",
        r.entrada_ms, r.salida_ms, r.fuera_ms, r.total_ms
    );
    let _ = writeln!(
        t,
        "**Expertos: {:.1} % del tiempo total.** Atención {:.1} %, router {:.1} %, resto (entrada, salida, fuera) {:.1} %.",
        r.expertos_pct, r.atencion_pct, r.router_pct, r.resto_pct
    );
    t
}

fn resumen_md(i: &Informe) -> String {
    let mut m = String::new();
    let _ = writeln!(m, "# Tiempo por capa — {}\n", i.equipo);
    let _ = writeln!(
        m,
        "- Equipo: {} · hilos usados: {} (pedidos: {}) · fecha: {}",
        i.equipo, i.hilos, i.hilos_pedidos, i.fecha
    );
    let _ = writeln!(
        m,
        "- Modelo: {} (sha256 `{}`) · llama.cpp `{}` · llama-cpp-2 {}",
        i.modelo,
        &i.sha256[..i.sha256.len().min(12)],
        &i.llama_cpp_commit[..i.llama_cpp_commit.len().min(12)],
        i.llama_cpp_2
    );
    let _ = writeln!(m, "- CPU: {}", i.cpu);
    let _ = writeln!(
        m,
        "- Prompts: {} (hasta {} tokens generados cada uno). Trazas por token en `trazas/{}/` (no se commitean).\n",
        i.prompts
            .iter()
            .map(|p| format!("{} ({}+{})", p.id, p.tokens_prompt, p.tokens_generados))
            .collect::<Vec<_>>()
            .join(", "),
        i.max_tokens,
        i.equipo
    );
    if let Some(g) = &i.fase_generada {
        let _ = writeln!(
            m,
            "## Fase generada (promedio por token; {} decodes)\n\n{}",
            g.decodes,
            tabla_fase(g)
        );
    }
    if let Some(p) = &i.fase_prompt {
        let _ = writeln!(
            m,
            "## Fase prompt (promedio por decode; {} decodes, {:.0} tokens en promedio)\n\n{}",
            p.decodes,
            p.tokens as f64 / p.decodes as f64,
            tabla_fase(p)
        );
    }
    let _ = writeln!(
        m,
        "## Sobrecarga de la traza\n\ntg con el prompt de referencia, {TOKENS_SOBRECARGA} tokens, {REPETICIONES_SOBRECARGA} repeticiones intercaladas por modo.\n\n| modo | tg (tok/s) | caída |\n|---|---|---|"
    );
    for s in &i.sobrecarga {
        let _ = writeln!(
            m,
            "| {} | {:.1} ± {:.1} | {:.1} % |",
            s.modo, s.tg_tps.media, s.tg_tps.desvio, s.caida_pct
        );
    }
    let _ = writeln!(
        m,
        "\n## Cómo leerlo\n\n- Un segmento va de un tensor observado al siguiente: atención = `ffn_inp-N` desde el `l_out-(N-1)` anterior (la capa 0 desde `embd`); router = hasta `ffn_moe_topk-N`; expertos = hasta `l_out-N`; salida = hasta `result_output`. Entrada = del inicio del decode hasta `embd`; fuera = total menos la suma de segmentos.\n- Observar un tensor obliga a ggml a cortar el grafo ahí y a sincronizar: los tiempos incluyen ese costo, que es el que mide la tabla de sobrecarga.\n- Lo que tarda el propio callback (leer ids y pesos) no se cuenta en ningún segmento."
    );
    m
}

pub fn ejecutar(motor: &Motor, ruta: &Path, opciones: &Opciones) -> Result<(), String> {
    let prompts = leer_prompts(opciones.prompts.as_deref())?;
    let docs = rutas::carpeta_docs(opciones.docs.as_deref())?;
    let equipo = rutas::equipo();
    let hilos = crate::hilos_efectivos(opciones.hilos_pedidos);
    let carpeta = rutas::carpeta_trazas(opciones.salida.as_deref())?.join(&equipo);
    fs::create_dir_all(&carpeta).map_err(|e| format!("{}: {e}", carpeta.display()))?;

    let modelo = motor.cargar_modelo(ruta).map_err(|e| e.to_string())?;
    let generacion = OpcionesGeneracion {
        max_tokens: opciones.max_tokens,
        hilos,
        ..OpcionesGeneracion::default()
    };
    let completa = OpcionesTraza {
        tiempos: true,
        ruteo: true,
    };

    // Calentamiento: trae el modelo al cache de disco y levanta los hilos; no se registra.
    let calentamiento = OpcionesGeneracion {
        max_tokens: 8,
        ..generacion.clone()
    };
    modelo
        .generar(motor, crate::PROMPT_POR_DEFECTO, &calentamiento)
        .map_err(|e| e.to_string())?;

    let mut info_prompts = Vec::new();
    let mut tiempos: Vec<TiempoDecode> = Vec::new();
    for p in &prompts {
        let (g, traza) = modelo
            .generar_trazado(motor, &p.texto, &generacion, completa)
            .map_err(|e| format!("prompt {:?}: {e}", p.id))?;
        let destino = carpeta.join(format!("{}.jsonl", p.id));
        escribir_jsonl(&destino, &modelo, &traza.ruteo)?;
        println!(
            "{}: {} tokens de prompt, {} generados -> {}",
            p.id,
            g.tokens_prompt,
            g.tokens.len(),
            destino.display()
        );
        info_prompts.push(InfoPrompt {
            id: p.id.clone(),
            origen: p.origen.clone(),
            tokens_prompt: g.tokens_prompt,
            tokens_generados: g.tokens.len(),
        });
        tiempos.extend(traza.tiempos);
    }

    let de_fase =
        |fase: Fase| -> Vec<&TiempoDecode> { tiempos.iter().filter(|t| t.fase == fase).collect() };
    let sobrecarga = if opciones.sin_sobrecarga {
        Vec::new()
    } else {
        medir_sobrecarga(&modelo, motor, hilos)?
    };

    let segundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let informe = Informe {
        fecha: fecha_iso(segundos),
        equipo: equipo.clone(),
        cpu: motor.info_sistema().trim().to_string(),
        hilos,
        hilos_pedidos: opciones.hilos_pedidos,
        modelo: ruta
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        // Al final: leer 4 GB antes ensuciaria las mediciones.
        sha256: if opciones.sin_sobrecarga {
            "omitido (--sin-sobrecarga)".to_string()
        } else {
            dei_carga::sha256_archivo(ruta).map_err(|e| e.to_string())?
        },
        llama_cpp_2: VERSION_LLAMA_CPP_2.to_string(),
        llama_cpp_commit: COMMIT_LLAMA_CPP.to_string(),
        max_tokens: opciones.max_tokens,
        prompts: info_prompts,
        fase_generada: resumir(&de_fase(Fase::Generado)),
        fase_prompt: resumir(&de_fase(Fase::Prompt)),
        sobrecarga,
    };
    // Sin `with_extension`: un equipo con punto en el nombre (host.local) perderia el sufijo.
    let (ruta_json, ruta_md) = (
        docs.join(format!("tiempos-capa-{equipo}.json")),
        docs.join(format!("tiempos-capa-{equipo}.md")),
    );
    let json = serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())? + "\n";
    fs::write(&ruta_json, json).map_err(|e| e.to_string())?;
    fs::write(&ruta_md, resumen_md(&informe)).map_err(|e| e.to_string())?;
    println!("escrito {} y {}", ruta_json.display(), ruta_md.display());
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use dei_ggml::TiempoCapa;

    fn decode(fase: Fase, tokens: u32, atencion: f64, router: f64, expertos: f64) -> TiempoDecode {
        TiempoDecode {
            fase,
            tokens,
            entrada_ms: 1.0,
            capas: vec![
                TiempoCapa {
                    atencion_ms: atencion,
                    router_ms: router,
                    expertos_ms: expertos,
                };
                2
            ],
            salida_ms: 2.0,
            fuera_ms: 1.0,
            total_ms: 1.0 + 2.0 * (atencion + router + expertos) + 2.0 + 1.0,
        }
    }

    #[test]
    fn resumir_promedia_por_decode_y_calcula_porcentajes() {
        let a = decode(Fase::Generado, 1, 1.0, 0.5, 6.0);
        let b = decode(Fase::Generado, 1, 3.0, 1.5, 10.0);
        let r = resumir(&[&a, &b]).unwrap();
        assert_eq!(r.decodes, 2);
        assert_eq!(r.tokens, 2);
        assert_eq!(r.capas.len(), 2);
        assert_eq!(r.capas[0].atencion_ms, 2.0);
        assert_eq!(r.capas[0].router_ms, 1.0);
        assert_eq!(r.capas[0].expertos_ms, 8.0);
        let esperado_total = (a.total_ms + b.total_ms) / 2.0;
        assert_eq!(r.total_ms, esperado_total);
        assert!((r.expertos_pct - 16.0 / esperado_total * 100.0).abs() < 1e-9);
        let suma = r.atencion_pct + r.router_pct + r.expertos_pct + r.resto_pct;
        assert!((suma - 100.0).abs() < 1e-9, "los porcentajes suman {suma}");
    }

    #[test]
    fn resumir_sin_decodes_da_none() {
        assert!(resumir(&[]).is_none());
    }

    #[test]
    fn los_prompts_por_defecto_son_validos() {
        let p = leer_prompts(None).unwrap();
        assert_eq!(p.len(), 6);
        let ids: Vec<&str> = p.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "prosa-en",
                "prosa-es",
                "codigo-rust",
                "matematica",
                "dialogo",
                "datos"
            ]
        );
    }

    #[test]
    fn los_prompts_invalidos_se_rechazan() {
        let error = |json: &str| parsear_prompts(json).unwrap_err();
        // El id forma parte del nombre de archivo: nada de rutas.
        assert!(error(r#"[{"id":"../x","origen":"o","texto":"hola"}]"#).contains("no valido"));
        assert!(error(r#"[{"id":"","origen":"o","texto":"hola"}]"#).contains("no valido"));
        assert!(error(r#"[{"id":"a","origen":"o","texto":"  "}]"#).contains("no tiene texto"));
        assert!(
            error(r#"[{"id":"a","origen":"o","texto":"x"},{"id":"a","origen":"o","texto":"y"}]"#)
                .contains("repetido")
        );
        assert!(error("[]").contains("vacio"));
        assert!(error("no es json").contains("invalido"));
    }
}
