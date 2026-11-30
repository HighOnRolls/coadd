// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei analizar-conjunto` (E2): cuantos expertos distintos usa una conversacion (y contra
//! una base barajada), cobertura del 90 %, bloques teoricos por nodo, etiquetas de expertos
//! sacadas del texto de los tokens que los eligen, y localidad temporal (reuso y precarga).
//! Solo lee trazas de `dei trazar`; no corre el motor.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::Serialize;

use super::{
    Conjunto, Fase, Paso, PromptTraza, REPETICIONES, SEMILLA, Trazas, leer_carpeta, procedencia,
};
use crate::rutas;

/// Cortes de la curva de expertos distintos, en pasos de la fase; el ultimo es "todos".
const CORTES: [usize; 4] = [16, 32, 64, 128];
const NCORTES: usize = CORTES.len() + 1;
const NOMBRES_CORTE: [&str; NCORTES] = ["16", "32", "64", "128", "todos"];
/// Tamanos de bloque de expertos contiguos para los nodos teoricos (N).
const BLOQUES: [usize; 2] = [16, 32];
/// Ventanas de historia (en tokens) para reuso y prediccion.
const VENTANAS: [usize; 5] = [1, 2, 4, 8, 16];
/// Precarga M = multiplo * k.
const MULTIPLOS: [usize; 4] = [1, 2, 4, 8];
/// Porcentaje de selecciones que tiene que cubrir la cobertura.
const COBERTURA_PCT: u64 = 90;
const TOP_ETIQUETAS: usize = 15;
const SIN_TEXTO: &str = "<sin texto>";
/// Semilla del azar del nulo de localidad (la de la base barajada es SEMILLA).
const SEMILLA_AZAR: u64 = SEMILLA + 1;

pub struct Opciones {
    pub trazas: Option<PathBuf>,
    pub docs: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Informe {
    pub equipo: String,
    pub sha256_modelo: Option<String>,
    pub llama_cpp_commit: Option<String>,
    pub semilla_base: u64,
    pub semilla_azar: u64,
    pub repeticiones: usize,
    pub cortes: [usize; 4],
    pub capas: usize,
    pub k: usize,
    pub e: usize,
    pub prompts: Vec<InfoPrompt>,
    /// Por prompt, fase y capa.
    pub conjunto: Vec<FilaPrompt>,
    /// Linea de base: por repeticion, prompt (el que recibe el trozo barajado), fase y capa.
    pub base: Vec<FilaBase>,
    pub etiquetas: Vec<EtiquetasCapa>,
    /// `capa: null` es el total (pooled sobre capas).
    pub localidad: Vec<Medida>,
}

#[derive(Serialize)]
pub struct InfoPrompt {
    pub id: String,
    pub tokens_prompt: usize,
    pub tokens_generado: usize,
}

#[derive(Serialize)]
pub struct FilaPrompt {
    pub prompt: String,
    pub fase: &'static str,
    pub capa: usize,
    /// Expertos distintos en los primeros 16, 32, 64, 128 pasos de la fase y en toda la fase.
    pub distintos: [u32; NCORTES],
    /// Minimo de expertos que cubren el 90 % de las selecciones: toda la fase y primeros 128.
    pub cobertura_todos: u32,
    pub cobertura_128: u32,
    /// Bloques de N = 16 y 32 expertos contiguos tocados por la fase.
    pub bloques: [u32; 2],
}

#[derive(Serialize)]
pub struct FilaBase {
    pub repeticion: usize,
    pub prompt: String,
    pub fase: &'static str,
    pub capa: usize,
    pub distintos: [u32; NCORTES],
}

#[derive(Serialize)]
pub struct EtiquetasCapa {
    pub capa: usize,
    /// Textos en el top-15 de todos los expertos usados de la capa (se excluyen del top).
    pub stopwords: Vec<String>,
    pub expertos: Vec<EtiquetaExperto>,
}

#[derive(Serialize)]
pub struct EtiquetaExperto {
    pub experto: usize,
    pub selecciones: u64,
    /// (texto, conteo), sin stopwords, de mayor a menor conteo.
    pub top: Vec<(String, u64)>,
    /// Conteo por clase (orden de `CLASES`).
    pub clases_conteo: [u64; 5],
    /// Fraccion por clase; `null` si el experto no fue elegido.
    pub clases_fraccion: Option<[f64; 5]>,
}

#[derive(Serialize)]
pub struct Medida {
    pub fase: &'static str,
    pub capa: Option<usize>,
    /// "reuso" (ventana de tokens previos), "acumulado" (toda la conversacion previa),
    /// "prediccion" (precarga de los M mas usados en la ventana).
    pub tipo: &'static str,
    /// Tokens previos usados; 0 en "acumulado".
    pub ventana: usize,
    /// Expertos precargados (solo prediccion; 0 si no aplica).
    pub m: usize,
    pub observado: Option<f64>,
    pub nulo_azar: Option<f64>,
    pub nulo_azar_sd: Option<f64>,
    pub nulo_popular: Option<f64>,
}

pub fn ejecutar(opciones: &Opciones) -> Result<(), String> {
    let equipo = rutas::equipo();
    let docs = rutas::carpeta_docs(opciones.docs.as_deref())?;
    let carpeta = match &opciones.trazas {
        Some(c) => c.clone(),
        None => rutas::carpeta_trazas(None)?.join(&equipo),
    };
    let trazas = leer_carpeta(&carpeta, None)?;
    let (sha256_modelo, llama_cpp_commit) = procedencia(&docs, &equipo);
    if sha256_modelo.is_none() {
        eprintln!(
            "aviso: no hay tiempos-capa-{equipo}.json en {}: sin sha256",
            docs.display()
        );
    }
    let informe = analizar(&trazas, &equipo, sha256_modelo, llama_cpp_commit);
    let json = serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())? + "\n";
    let (ruta_json, ruta_md) = (
        docs.join(format!("conjunto-{equipo}.json")),
        docs.join(format!("conjunto-{equipo}.md")),
    );
    fs::write(&ruta_json, json).map_err(|e| format!("{}: {e}", ruta_json.display()))?;
    fs::write(&ruta_md, markdown(&informe)).map_err(|e| format!("{}: {e}", ruta_md.display()))?;
    println!("escrito {} y {}", ruta_json.display(), ruta_md.display());
    Ok(())
}

pub fn analizar(
    t: &Trazas,
    equipo: &str,
    sha256_modelo: Option<String>,
    llama_cpp_commit: Option<String>,
) -> Informe {
    let (e, capas) = (t.e, t.capas);
    let mut conjunto = Vec::new();
    for fase in Fase::TODAS {
        for p in &t.prompts {
            let sec = pasos_de(p, fase);
            for c in 0..capas {
                conjunto.push(FilaPrompt {
                    prompt: p.id.clone(),
                    fase: fase.nombre(),
                    capa: c,
                    distintos: cortes_distintos(&sec, c),
                    cobertura_todos: cobertura(&sec, c, e),
                    cobertura_128: cobertura(&sec[..sec.len().min(128)], c, e),
                    bloques: BLOQUES.map(|n| bloques(&sec, c, n, e)),
                });
            }
        }
    }

    // Base: los pasos de la fase de todos los prompts, barajados y repartidos con los
    // mismos largos que tenia cada prompt. Una sola generador, semilla fija.
    let mut base = Vec::new();
    let mut azar_base = StdRng::seed_from_u64(SEMILLA);
    for fase in Fase::TODAS {
        let secs: Vec<Vec<&Paso>> = t.prompts.iter().map(|p| pasos_de(p, fase)).collect();
        let mut pool: Vec<&Paso> = secs.iter().flatten().copied().collect();
        for r in 0..REPETICIONES {
            barajar(&mut pool, &mut azar_base);
            let mut desde = 0;
            for (p, sec) in t.prompts.iter().zip(&secs) {
                let trozo = &pool[desde..desde + sec.len()];
                desde += sec.len();
                for c in 0..capas {
                    base.push(FilaBase {
                        repeticion: r,
                        prompt: p.id.clone(),
                        fase: fase.nombre(),
                        capa: c,
                        distintos: cortes_distintos(trozo, c),
                    });
                }
            }
        }
    }

    let etiquetas = (0..capas).map(|c| etiquetas_capa(t, c)).collect();
    let mut azar_localidad = StdRng::seed_from_u64(SEMILLA_AZAR);
    let localidad = localidad(t, &mut azar_localidad);

    Informe {
        equipo: equipo.to_string(),
        sha256_modelo,
        llama_cpp_commit,
        semilla_base: SEMILLA,
        semilla_azar: SEMILLA_AZAR,
        repeticiones: REPETICIONES,
        cortes: CORTES,
        capas,
        k: t.k,
        e,
        prompts: t
            .prompts
            .iter()
            .map(|p| InfoPrompt {
                id: p.id.clone(),
                tokens_prompt: pasos_de(p, Fase::Prompt).len(),
                tokens_generado: pasos_de(p, Fase::Generado).len(),
            })
            .collect(),
        conjunto,
        base,
        etiquetas,
        localidad,
    }
}

fn pasos_de(p: &PromptTraza, fase: Fase) -> Vec<&Paso> {
    p.pasos.iter().filter(|s| s.fase == fase).collect()
}

fn barajar<T>(v: &mut [T], rng: &mut StdRng) {
    for i in (1..v.len()).rev() {
        let j = rng.random_range(0..i + 1);
        v.swap(i, j);
    }
}

fn unir(mut a: Conjunto, b: Conjunto) -> Conjunto {
    for (x, y) in a.iter_mut().zip(b) {
        *x |= y;
    }
    a
}

fn interseccion(a: &Conjunto, b: &Conjunto) -> u64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| u64::from((x & y).count_ones()))
        .sum()
}

fn bits(ids: &[usize]) -> Conjunto {
    let mut b: Conjunto = [0; 4];
    for &x in ids {
        b[x / 64] |= 1u64 << (x % 64);
    }
    b
}

/// Expertos de mayor a menor conteo; empate por id menor.
fn ranking_de(cuenta: &[u64]) -> Vec<usize> {
    let mut o: Vec<usize> = (0..cuenta.len()).collect();
    o.sort_by_key(|&x| (Reverse(cuenta[x]), x));
    o
}

fn distintos(sec: &[&Paso], capa: usize) -> u32 {
    let mut u: Conjunto = [0; 4];
    for s in sec {
        u = unir(u, s.conjuntos[capa]);
    }
    u.iter().map(|w| w.count_ones()).sum()
}

fn cortes_distintos(sec: &[&Paso], capa: usize) -> [u32; NCORTES] {
    let mut out = [0; NCORTES];
    for (i, n) in CORTES.iter().enumerate() {
        out[i] = distintos(&sec[..(*n).min(sec.len())], capa);
    }
    out[NCORTES - 1] = distintos(sec, capa);
    out
}

/// Minimo de expertos que suman al menos el 90 % de las selecciones de la capa.
fn cobertura(sec: &[&Paso], capa: usize, e: usize) -> u32 {
    let mut cuenta = vec![0u64; e];
    for s in sec {
        for &x in &s.expertos[capa] {
            cuenta[usize::from(x)] += 1;
        }
    }
    let total: u64 = cuenta.iter().sum();
    cuenta.sort_unstable_by_key(|&c| Reverse(c));
    let (mut acum, mut m) = (0u64, 0u32);
    while acum * 100 < total * COBERTURA_PCT {
        let Some(&c) = cuenta.get(m as usize) else {
            break;
        };
        acum += c;
        m += 1;
    }
    m
}

/// Bloques de `n` expertos contiguos (ids `0..n`, `n..2n`, ...) que toca la fase en la capa.
/// Cuenta simple: un bloque se cuenta una vez aunque lo toque un solo experto.
fn bloques(sec: &[&Paso], capa: usize, n: usize, e: usize) -> u32 {
    let mut vistos = vec![false; e.div_ceil(n)];
    for s in sec {
        for &x in &s.expertos[capa] {
            vistos[usize::from(x) / n] = true;
        }
    }
    vistos.iter().filter(|v| **v).count() as u32
}

/// Clase del token (orden fijo en `clases_conteo`): 0 puntuacion, 1 digitos, 2 espacio o
/// sufijo (sin espacio inicial, o solo espacios), 3 palabra completa (letras con espacio
/// inicial), 4 otro. Heuristica sobre el texto.
fn clase(texto: &str) -> usize {
    let n = texto.trim();
    if n.is_empty() {
        2
    } else if n.chars().all(|c| c.is_ascii_digit()) {
        1
    } else if n.chars().all(|c| !c.is_alphanumeric()) {
        0
    } else if n.chars().all(char::is_alphabetic) {
        if texto.starts_with(char::is_whitespace) {
            3
        } else {
            2
        }
    } else {
        4
    }
}

fn top_de(cuentas: &HashMap<&str, u64>, excluir: &HashSet<String>) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = Vec::new();
    for (texto, n) in cuentas {
        if !excluir.contains(*texto) {
            v.push(((*texto).to_string(), *n));
        }
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(TOP_ETIQUETAS);
    v
}

fn etiquetas_capa(t: &Trazas, capa: usize) -> EtiquetasCapa {
    let mut cuentas: Vec<HashMap<&str, u64>> = vec![HashMap::new(); t.e];
    let mut seleccion = vec![0u64; t.e];
    for p in &t.prompts {
        for s in &p.pasos {
            let texto = s.texto.as_deref().unwrap_or(SIN_TEXTO);
            for &x in &s.expertos[capa] {
                let x = usize::from(x);
                *cuentas[x].entry(texto).or_insert(0) += 1;
                seleccion[x] += 1;
            }
        }
    }
    // Stopwords: textos que aparecen en el top-15 de todos los expertos usados de la capa.
    let mut comunes: Option<HashSet<String>> = None;
    for x in (0..t.e).filter(|&x| seleccion[x] > 0) {
        let top: HashSet<String> = top_de(&cuentas[x], &HashSet::new())
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        comunes = Some(match comunes {
            None => top,
            Some(c) => c.intersection(&top).cloned().collect(),
        });
    }
    let stop = comunes.unwrap_or_default();
    let mut stopwords: Vec<String> = stop.iter().cloned().collect();
    stopwords.sort();

    let expertos = (0..t.e)
        .map(|x| {
            let mut conteo = [0u64; 5];
            for (texto, n) in &cuentas[x] {
                conteo[clase(texto)] += *n;
            }
            let total = seleccion[x];
            EtiquetaExperto {
                experto: x,
                selecciones: total,
                top: top_de(&cuentas[x], &stop),
                clases_conteo: conteo,
                clases_fraccion: (total > 0).then(|| conteo.map(|c| c as f64 / total as f64)),
            }
        })
        .collect();
    EtiquetasCapa {
        capa,
        stopwords,
        expertos,
    }
}

/// Acumulados de localidad por fase y capa. Un "paso evaluado" es un token con historia
/// (posicion >= 1 dentro del prompt); `den` = pasos evaluados * k.
struct Acumulado {
    den: u64,
    /// [ventana] en VENTANAS, luego "acumulado".
    reuso: [u64; 6],
    /// [ventana][multiplo] en MULTIPLOS.
    pred: [[u64; 4]; 5],
    /// [repeticion][multiplo]: aciertos con M expertos al azar.
    azar: Vec<[u64; 4]>,
    /// [multiplo]: aciertos con los M mas populares sin mirar la conversacion.
    popular: [u64; 4],
}

impl Acumulado {
    fn nuevo() -> Self {
        Acumulado {
            den: 0,
            reuso: [0; 6],
            pred: [[0; 4]; 5],
            azar: vec![[0; 4]; REPETICIONES],
            popular: [0; 4],
        }
    }
}

fn conteos_fase(prompts: &[PromptTraza], fase: Fase, capas: usize, e: usize) -> Vec<Vec<u64>> {
    let mut c = vec![vec![0u64; e]; capas];
    for p in prompts {
        for s in p.pasos.iter().filter(|s| s.fase == fase) {
            for (capa, ex) in s.expertos.iter().enumerate() {
                for &x in ex {
                    c[capa][usize::from(x)] += 1;
                }
            }
        }
    }
    c
}

fn localidad(t: &Trazas, azar: &mut StdRng) -> Vec<Medida> {
    let (e, k, capas) = (t.e, t.k, t.capas);
    let mut acum: Vec<Vec<Acumulado>> = Fase::TODAS
        .iter()
        .map(|_| (0..capas).map(|_| Acumulado::nuevo()).collect())
        .collect();
    for fase in Fase::TODAS {
        let fi = fase.indice();
        let total = conteos_fase(&t.prompts, fase, capas, e);
        for p in &t.prompts {
            // Popularidad sin la conversacion: conteos de los demas prompts (leave-one-out).
            let propio = conteos_fase(std::slice::from_ref(p), fase, capas, e);
            let populares: Vec<Vec<usize>> = (0..capas)
                .map(|c| {
                    let loo: Vec<u64> = total[c]
                        .iter()
                        .zip(&propio[c])
                        .map(|(t_, p_)| t_.saturating_sub(*p_))
                        .collect();
                    ranking_de(&loo)
                })
                .collect();
            for tp in 1..p.pasos.len() {
                let paso = &p.pasos[tp];
                if paso.fase != fase {
                    continue;
                }
                let hist = &p.pasos[..tp];
                for c in 0..capas {
                    let a = &mut acum[fi][c];
                    let s = paso.conjuntos[c];
                    a.den += k as u64;
                    for (wi, &w) in VENTANAS.iter().enumerate() {
                        let ventana = &hist[tp.saturating_sub(w)..];
                        let h = ventana.iter().fold([0; 4], |h, q| unir(h, q.conjuntos[c]));
                        a.reuso[wi] += interseccion(&s, &h);
                        let mut cuenta = vec![0u64; e];
                        for q in ventana {
                            for &x in &q.expertos[c] {
                                cuenta[usize::from(x)] += 1;
                            }
                        }
                        let orden = ranking_de(&cuenta);
                        for (mi, &mult) in MULTIPLOS.iter().enumerate() {
                            let m = (mult * k).min(e);
                            a.pred[wi][mi] += interseccion(&s, &bits(&orden[..m]));
                        }
                    }
                    let h = hist.iter().fold([0; 4], |h, q| unir(h, q.conjuntos[c]));
                    a.reuso[5] += interseccion(&s, &h);
                    for aciertos in a.azar.iter_mut() {
                        let mut perm: Vec<usize> = (0..e).collect();
                        barajar(&mut perm, azar);
                        for (mi, &mult) in MULTIPLOS.iter().enumerate() {
                            let m = (mult * k).min(e);
                            aciertos[mi] += interseccion(&s, &bits(&perm[..m]));
                        }
                    }
                    for (mi, &mult) in MULTIPLOS.iter().enumerate() {
                        let m = (mult * k).min(e);
                        a.popular[mi] += interseccion(&s, &bits(&populares[c][..m]));
                    }
                }
            }
        }
    }
    let mut filas = Vec::new();
    for fase in Fase::TODAS {
        let por_capa = &acum[fase.indice()];
        for (c, a) in por_capa.iter().enumerate() {
            filas.extend(medidas_grupo(fase, Some(c), &[a], e, k));
        }
        let todas: Vec<&Acumulado> = por_capa.iter().collect();
        filas.extend(medidas_grupo(fase, None, &todas, e, k));
    }
    filas
}

fn tasa(num: u64, den: u64) -> Option<f64> {
    (den > 0).then(|| num as f64 / den as f64)
}

/// Media y desviacion muestral (n - 1); `None` si no hay valores.
fn media_sd(v: &[f64]) -> Option<(f64, f64)> {
    if v.is_empty() {
        return None;
    }
    let n = v.len() as f64;
    let media = v.iter().sum::<f64>() / n;
    if v.len() < 2 {
        return Some((media, 0.0));
    }
    let var = v.iter().map(|x| (x - media).powi(2)).sum::<f64>() / (n - 1.0);
    Some((media, var.sqrt()))
}

fn medidas_grupo(
    fase: Fase,
    capa: Option<usize>,
    grupo: &[&Acumulado],
    e: usize,
    k: usize,
) -> Vec<Medida> {
    let den: u64 = grupo.iter().map(|a| a.den).sum();
    let fila = |tipo, ventana, m, observado, nulo_azar: Option<(f64, f64)>, nulo_popular| Medida {
        fase: fase.nombre(),
        capa,
        tipo,
        ventana,
        m,
        observado,
        nulo_azar: nulo_azar.map(|x| x.0),
        nulo_azar_sd: nulo_azar.map(|x| x.1),
        nulo_popular,
    };
    let mut out = Vec::new();
    for (wi, &w) in VENTANAS.iter().enumerate() {
        let num: u64 = grupo.iter().map(|a| a.reuso[wi]).sum();
        out.push(fila("reuso", w, 0, tasa(num, den), None, None));
    }
    let num: u64 = grupo.iter().map(|a| a.reuso[5]).sum();
    out.push(fila("acumulado", 0, 0, tasa(num, den), None, None));
    for (wi, &w) in VENTANAS.iter().enumerate() {
        for (mi, &mult) in MULTIPLOS.iter().enumerate() {
            let m = (mult * k).min(e);
            let num: u64 = grupo.iter().map(|a| a.pred[wi][mi]).sum();
            let popular: u64 = grupo.iter().map(|a| a.popular[mi]).sum();
            let azar: Vec<f64> = (0..REPETICIONES)
                .filter_map(|r| tasa(grupo.iter().map(|a| a.azar[r][mi]).sum(), den))
                .collect();
            out.push(fila(
                "prediccion",
                w,
                m,
                tasa(num, den),
                media_sd(&azar),
                tasa(popular, den),
            ));
        }
    }
    out
}

pub fn markdown(i: &Informe) -> String {
    let mut m = String::new();
    let e = i.e as f64;
    let _ = writeln!(
        m,
        "# Conjunto de trabajo, etiquetas y localidad: {}\n",
        i.equipo
    );
    let _ = writeln!(
        m,
        "- Modelo sha256: {}",
        i.sha256_modelo.as_deref().unwrap_or("desconocido")
    );
    let _ = writeln!(
        m,
        "- llama.cpp: {}",
        i.llama_cpp_commit.as_deref().unwrap_or("desconocido")
    );
    let _ = writeln!(
        m,
        "- {} prompts, {} capas, k = {}, E = {} expertos (sacado de los datos).",
        i.prompts.len(),
        i.capas,
        i.k,
        i.e
    );
    let _ = writeln!(
        m,
        "- Semilla de la base barajada: {}; del azar de localidad: {}; repeticiones: {}.\n",
        i.semilla_base, i.semilla_azar, i.repeticiones
    );
    m.push_str("Fases: `prompt` = tokens del prompt; `generado` = tokens generados. Solo hechos medidos; la interpretacion la hace Opus.\n\n");

    m.push_str("## Prompts\n\n| prompt | tokens prompt | tokens generado |\n|---|---:|---:|\n");
    for p in &i.prompts {
        let _ = writeln!(
            m,
            "| {} | {} | {} |",
            p.id, p.tokens_prompt, p.tokens_generado
        );
    }

    m.push_str("\n## Conjunto de trabajo: expertos distintos / E\n\n");
    m.push_str("Barajado = pasos de la misma fase de todos los prompts repartidos al azar (semilla fija, repeticiones de la base).\n\n");
    m.push_str("| fase | corte | observado | barajado (media) | barajado (sd) | observado - barajado |\n|---|---|---:|---:|---:|---:|\n");
    for fase in Fase::TODAS {
        for (ci, nombre) in NOMBRES_CORTE.iter().enumerate() {
            let obs = media_obs(i, fase, None, ci);
            let bas = media_sd(&media_base_por_rep(i, fase, None, ci)).unwrap_or((0.0, 0.0));
            let _ = writeln!(
                m,
                "| {} | {} | {} | {} | {} | {} |",
                fase.nombre(),
                nombre,
                pct(Some(obs)),
                pct(Some(bas.0)),
                pct(Some(bas.1)),
                pct(Some(obs - bas.0))
            );
        }
    }

    m.push_str("\n### Por capa (corte 128 y todos)\n\n| capa | prompt 128 obs | prompt 128 barajado | prompt todos obs | prompt todos barajado | generado todos obs | generado todos barajado |\n|---:|---:|---:|---:|---:|---:|---:|\n");
    for c in 0..i.capas {
        let (p128, pt, gt) = (
            (Fase::Prompt, 3usize),
            (Fase::Prompt, 4usize),
            (Fase::Generado, 4usize),
        );
        let _ = writeln!(
            m,
            "| {c} | {} | {} | {} | {} | {} | {} |",
            pct(Some(media_obs(i, p128.0, Some(c), p128.1))),
            pct(media_sd(&media_base_por_rep(i, p128.0, Some(c), p128.1)).map(|x| x.0)),
            pct(Some(media_obs(i, pt.0, Some(c), pt.1))),
            pct(media_sd(&media_base_por_rep(i, pt.0, Some(c), pt.1)).map(|x| x.0)),
            pct(Some(media_obs(i, gt.0, Some(c), gt.1))),
            pct(media_sd(&media_base_por_rep(i, gt.0, Some(c), gt.1)).map(|x| x.0)),
        );
    }

    m.push_str("\n## Cobertura del 90 % (fraccion de E)\n\n| capa | prompt 128 | prompt todos | generado todos |\n|---:|---:|---:|---:|\n");
    for c in 0..i.capas {
        let _ = writeln!(
            m,
            "| {c} | {} | {} | {} |",
            pct(media_cob(i, Fase::Prompt, Some(c), true)),
            pct(media_cob(i, Fase::Prompt, Some(c), false)),
            pct(media_cob(i, Fase::Generado, Some(c), false)),
        );
    }
    let _ = writeln!(
        m,
        "| total | {} | {} | {} |",
        pct(media_cob(i, Fase::Prompt, None, true)),
        pct(media_cob(i, Fase::Prompt, None, false)),
        pct(media_cob(i, Fase::Generado, None, false)),
    );

    m.push_str("\n## Nodos teoricos: bloques de N expertos tocados\n\n| fase | N | tocados (media) | bloques totales | fraccion |\n|---|---:|---:|---:|---:|\n");
    for fase in Fase::TODAS {
        for (j, n) in BLOQUES.iter().enumerate() {
            let v: Vec<f64> = i
                .conjunto
                .iter()
                .filter(|f| f.fase == fase.nombre())
                .map(|f| f64::from(f.bloques[j]))
                .collect();
            let media = media_sd(&v).map_or(0.0, |x| x.0);
            let total = i.e.div_ceil(*n);
            let _ = writeln!(
                m,
                "| {} | {} | {:.2} | {} | {} |",
                fase.nombre(),
                n,
                media,
                total,
                pct(Some(media / total as f64))
            );
        }
    }

    m.push_str("\n## Etiquetas de expertos (por capa)\n\nFraccion de selecciones por clase, sumando todos los expertos de la capa. Experto mas usado: sus 3 etiquetas principales (sin stopwords).\n\n| capa | stopwords | puntuacion | digitos | espacio/sufijo | palabra | otro | experto mas usado | top 3 |\n|---:|---:|---:|---:|---:|---:|---:|---:|---|\n");
    for et in &i.etiquetas {
        let total: u64 = et.expertos.iter().map(|x| x.selecciones).sum();
        let mut conteo = [0u64; 5];
        for x in &et.expertos {
            for (a, b) in conteo.iter_mut().zip(x.clases_conteo) {
                *a += b;
            }
        }
        let frac = |j: usize| pct(tasa(conteo[j], total));
        let mas = et.expertos.iter().max_by_key(|x| x.selecciones);
        let (experto, top) = mas.map_or((String::from("-"), String::new()), |x| {
            let t3: Vec<String> = x
                .top
                .iter()
                .take(3)
                .map(|(t, n)| format!("{t:?} ({n})"))
                .collect();
            (x.experto.to_string(), t3.join(", "))
        });
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            et.capa,
            et.stopwords.len(),
            frac(0),
            frac(1),
            frac(2),
            frac(3),
            frac(4),
            experto,
            top
        );
    }

    m.push_str("\n## Localidad temporal (totales sobre capas)\n\nReuso: fraccion de los k expertos del token t ya elegidos en la ventana previa. Prediccion: fraccion de los expertos reales que estaban entre los M precargados. Azar y popular son nulos.\n\n| fase | tipo | ventana | M | observado | azar (media) | azar (sd) | popular |\n|---|---|---:|---:|---:|---:|---:|---:|\n");
    for x in i.localidad.iter().filter(|x| x.capa.is_none()) {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            x.fase,
            x.tipo,
            x.ventana,
            x.m,
            pct(x.observado),
            pct(x.nulo_azar),
            pct(x.nulo_azar_sd),
            pct(x.nulo_popular)
        );
    }

    m.push_str("\n## Predicciones registradas: chequeo (hechos, sin interpretar)\n\n");
    let obs128 = media_obs(i, Fase::Prompt, None, 3);
    let (mut min_c, mut max_c) = (f64::MAX, f64::MIN);
    for c in 0..i.capas {
        let v = media_obs(i, Fase::Prompt, Some(c), 3);
        min_c = min_c.min(v);
        max_c = max_c.max(v);
    }
    let _ = writeln!(
        m,
        "- Conjunto a 128 tokens del prompt: {} del total de E (por capa, min-max {} - {}). Criterio 50-80 %: {}.",
        pct(Some(obs128)),
        pct(Some(min_c)),
        pct(Some(max_c)),
        si_no((0.5..=0.8).contains(&obs128))
    );
    let cob128 = media_cob(i, Fase::Prompt, None, true).unwrap_or(0.0);
    let _ = writeln!(
        m,
        "- Cobertura 90 % a 128 tokens del prompt: {}. Criterio 25-40 %: {}.",
        pct(Some(cob128)),
        si_no((0.25..=0.40).contains(&cob128))
    );
    let _ = writeln!(
        m,
        "- Regla de archivo (observado > 85 %): {}.",
        if obs128 > 0.85 {
            "se archiva la idea de cadenas mas cortas"
        } else {
            "no se activa"
        }
    );
    let precarga = (4 * i.k).min(i.e);
    if let Some(x) = i.localidad.iter().find(|x| {
        x.fase == "generado"
            && x.capa.is_none()
            && x.tipo == "prediccion"
            && x.ventana == 16
            && x.m == precarga
    }) {
        let _ = writeln!(
            m,
            "- Localidad, generado, ventana 16, M = 4k = {precarga}: observado {}, azar {} (sd {}), popular {}. Criterio observado >= 60 %: {}. Criterio azar <= 35 %: {}.",
            pct(x.observado),
            pct(x.nulo_azar),
            pct(x.nulo_azar_sd),
            pct(x.nulo_popular),
            si_no(x.observado.is_some_and(|v| v >= 0.60)),
            si_no(x.nulo_azar.is_some_and(|v| v <= 0.35)),
        );
        let _ = writeln!(
            m,
            "  - Valor teorico del azar con M/E: {} (M = {precarga}, E = {}). Si M/E supera 35 %, el criterio de azar no se puede cumplir por construccion.",
            pct(Some(precarga as f64 / e)),
            i.e
        );
    }
    m
}

fn si_no(b: bool) -> &'static str {
    if b { "cumple" } else { "no cumple" }
}

fn pct(x: Option<f64>) -> String {
    x.map_or_else(|| "n/d".to_string(), |v| format!("{:.1} %", v * 100.0))
}

/// Media sobre prompts y capas (o solo capa) de la fraccion distintos / E en un corte.
fn media_obs(i: &Informe, fase: Fase, capa: Option<usize>, ci: usize) -> f64 {
    let v: Vec<f64> = i
        .conjunto
        .iter()
        .filter(|f| f.fase == fase.nombre() && capa.is_none_or(|c| c == f.capa))
        .map(|f| f64::from(f.distintos[ci]) / i.e as f64)
        .collect();
    media_sd(&v).map_or(0.0, |x| x.0)
}

/// Una media por repeticion de la base barajada (sobre prompts, y capa si se pide).
fn media_base_por_rep(i: &Informe, fase: Fase, capa: Option<usize>, ci: usize) -> Vec<f64> {
    (0..i.repeticiones)
        .filter_map(|r| {
            let v: Vec<f64> = i
                .base
                .iter()
                .filter(|f| {
                    f.repeticion == r && f.fase == fase.nombre() && capa.is_none_or(|c| c == f.capa)
                })
                .map(|f| f64::from(f.distintos[ci]) / i.e as f64)
                .collect();
            media_sd(&v).map(|x| x.0)
        })
        .collect()
}

/// Cobertura del 90 % como fraccion de E: a 128 pasos si `ciento_veintiocho`, si no toda la fase.
fn media_cob(i: &Informe, fase: Fase, capa: Option<usize>, ciento_veintiocho: bool) -> Option<f64> {
    let v: Vec<f64> = i
        .conjunto
        .iter()
        .filter(|f| f.fase == fase.nombre() && capa.is_none_or(|c| c == f.capa))
        .map(|f| {
            let m = if ciento_veintiocho {
                f.cobertura_128
            } else {
                f.cobertura_todos
            };
            f64::from(m) / i.e as f64
        })
        .collect();
    media_sd(&v).map(|x| x.0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::analisis::pruebas::{linea, trazas};

    fn fila(i: &Informe, fase: Fase, capa: usize) -> &FilaPrompt {
        i.conjunto
            .iter()
            .find(|f| f.fase == fase.nombre() && f.capa == capa)
            .unwrap()
    }

    #[test]
    fn un_prompt_con_los_mismos_8_expertos_da_conjunto_8_y_cobertura_8() {
        let lineas = (0..20)
            .map(|i| linea(Fase::Prompt, i, 2, &[0, 1, 2, 3, 4, 5, 6, 7]))
            .collect();
        let t = trazas(vec![("p", lineas)], 64);
        let informe = analizar(&t, "x", None, None);
        for c in 0..2 {
            let f = fila(&informe, Fase::Prompt, c);
            assert_eq!(f.distintos, [8, 8, 8, 8, 8]);
            assert_eq!((f.cobertura_todos, f.cobertura_128), (8, 8));
            assert_eq!(f.bloques, [1, 1]);
        }
        // Mismo JSON en dos corridas.
        let uno = serde_json::to_string(&informe).unwrap();
        let dos = serde_json::to_string(&analizar(&t, "x", None, None)).unwrap();
        assert_eq!(uno, dos);
    }

    #[test]
    fn prompts_con_conjuntos_disjuntos_dan_barajado_mayor_que_observado() {
        let a = (0..8)
            .map(|i| linea(Fase::Prompt, i, 1, &[0, 1, 2, 3, 4, 5, 6, 7]))
            .collect();
        let b = (0..8)
            .map(|i| linea(Fase::Prompt, i, 1, &[8, 9, 10, 11, 12, 13, 14, 15]))
            .collect();
        let t = trazas(vec![("a", a), ("b", b)], 64);
        let informe = analizar(&t, "x", None, None);
        // Solo la fase prompt: la generado no tiene pasos en estas trazas.
        let observado: f64 = informe
            .conjunto
            .iter()
            .filter(|f| f.fase == "prompt")
            .map(|f| f64::from(f.distintos[4]))
            .sum::<f64>()
            / 2.0;
        assert_eq!(observado, 8.0);
        let barajado: Vec<f64> = informe
            .base
            .iter()
            .filter(|f| f.fase == "prompt")
            .map(|f| f64::from(f.distintos[4]))
            .collect();
        let media = barajado.iter().sum::<f64>() / barajado.len() as f64;
        assert!(
            media > observado,
            "barajado {media} <= observado {observado}"
        );
    }

    #[test]
    fn un_experto_que_solo_ve_digitos_tiene_fraccion_de_digitos_1() {
        // Pasos pares: experto 5 con "1" (digitos). Pasos impares: experto 7 con " casa".
        let lineas = (0..6)
            .map(|i| {
                let (ex, texto) = if i % 2 == 0 {
                    (vec![5u8, 6], "1")
                } else {
                    (vec![7u8, 8], " casa")
                };
                let mut l = linea(Fase::Prompt, i, 1, &ex);
                l.texto = Some(texto.to_string());
                l
            })
            .collect();
        let t = trazas(vec![("p", lineas)], 64);
        let et = etiquetas_capa(&t, 0);
        let cinco = et.expertos[5].clases_fraccion.unwrap();
        assert_eq!(cinco[1], 1.0);
        let siete = et.expertos[7].clases_fraccion.unwrap();
        assert_eq!(siete[3], 1.0);
        assert!(et.expertos[9].clases_fraccion.is_none());
    }

    #[test]
    fn la_clase_separa_puntuacion_digitos_sufijo_y_palabra() {
        assert_eq!(clase(","), 0);
        assert_eq!(clase(" 12"), 1);
        assert_eq!(clase("\n"), 2);
        assert_eq!(clase("ta"), 2);
        assert_eq!(clase(" casa"), 3);
        assert_eq!(clase("1."), 4);
    }

    #[test]
    fn prompt_repetido_da_reuso_y_prediccion_totales() {
        let lineas = (0..10)
            .map(|i| linea(Fase::Prompt, i, 1, &[0, 1, 2, 3, 4, 5, 6, 7]))
            .collect();
        let t = trazas(vec![("p", lineas)], 64);
        let informe = analizar(&t, "x", None, None);
        let reuso1 = informe
            .localidad
            .iter()
            .find(|x| x.capa.is_none() && x.tipo == "reuso" && x.ventana == 1)
            .unwrap();
        assert_eq!(reuso1.observado, Some(1.0));
        let pred = informe
            .localidad
            .iter()
            .find(|x| x.capa.is_none() && x.tipo == "prediccion" && x.ventana == 1 && x.m == 8)
            .unwrap();
        assert_eq!(pred.observado, Some(1.0));
        // Azar con M = 8 de E = 64: en promedio cerca de 1/8.
        let azar = pred.nulo_azar.unwrap();
        assert!((azar - 0.125).abs() < 0.05, "azar {azar}");
    }

    #[test]
    #[ignore = "necesita las trazas de T0.5 en trazas/DESKTOP-3HOB43F/"]
    fn analiza_las_trazas_reales_de_forma_reproducible() {
        let carpeta = crate::rutas::raiz_repo()
            .unwrap()
            .join("trazas")
            .join("DESKTOP-3HOB43F");
        if !carpeta.is_dir() {
            eprintln!("INFO: no existe {}: se omite", carpeta.display());
            return;
        }
        let t = leer_carpeta(&carpeta, None).unwrap();
        let uno = serde_json::to_string(&analizar(&t, "x", None, None)).unwrap();
        let dos = serde_json::to_string(&analizar(&t, "x", None, None)).unwrap();
        assert_eq!(uno, dos);
    }
}
