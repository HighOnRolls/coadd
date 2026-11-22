// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Las 8 metricas de T0.6. Todas por capa y en total, separadas por fase, y siempre contra una
//! linea de base.
// Los acumuladores se indexan en paralelo ([prompt][fase][capa]); con rangos queda mas claro.
#![allow(clippy::needless_range_loop)]

use std::cmp::Reverse;
use std::collections::HashMap;
use std::ops::Range;

use serde::Serialize;

use super::{Azar, CAPACIDADES_LRU, Conjunto, Fase, PromptTraza, REPETICIONES, SEMILLA, Trazas};

/// Cantidad de pares de mayor lift que se guardan por capa.
const PARES_TOP: usize = 10;
/// Un par con menos coapariciones que esto no entra al top por lift.
const MIN_COAPARICIONES: u64 = 10;
/// Largo de los n-gramas de la deteccion de bucles.
const LARGO_BUCLE: usize = 8;

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Default)]
pub struct Comparacion {
    pub valor: Option<f64>,
    pub base: Option<f64>,
}

#[derive(Serialize, Debug)]
pub struct Solapamiento {
    /// k^2 / E.
    pub azar_uniforme: f64,
    pub base: &'static str,
    pub total: Comparacion,
    pub capas: Vec<Comparacion>,
}

#[derive(Serialize, Debug)]
pub struct LruCapacidad {
    pub capacidad: usize,
    pub base: &'static str,
    pub total: Comparacion,
    pub capas: Vec<Comparacion>,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
pub struct PopularidadCapa {
    pub top8: f64,
    pub top16: f64,
    pub entropia_normalizada: f64,
    pub max_sobre_medio: f64,
    pub nunca_usados: f64,
}

#[derive(Serialize, Debug)]
pub struct Popularidad {
    /// Media entre capas.
    pub total: PopularidadCapa,
    pub capas: Vec<PopularidadCapa>,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
pub struct ParLift {
    pub i: u8,
    pub j: u8,
    pub conteo: u64,
    pub lift: f64,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct CoactivacionCapa {
    /// Entre los pares que aparecieron juntos al menos una vez.
    pub frac_lift_mayor_2: Option<f64>,
    pub frac_lift_menor_0_5: Option<f64>,
    /// Entre todos los pares posibles.
    pub frac_pares_nunca_juntos: f64,
    pub mejores: Vec<ParLift>,
}

#[derive(Serialize, Debug)]
pub struct CoactivacionTotal {
    pub frac_lift_mayor_2: Option<f64>,
    pub frac_lift_menor_0_5: Option<f64>,
    pub frac_pares_nunca_juntos: f64,
}

#[derive(Serialize, Debug)]
pub struct Coactivacion {
    /// Media entre capas.
    pub total: CoactivacionTotal,
    pub capas: Vec<CoactivacionCapa>,
}

#[derive(Serialize, Debug)]
pub struct Prediccion {
    pub base: &'static str,
    pub total: Comparacion,
    /// El indice `l` predice la capa `l + 1` a partir de la capa `l`.
    pub capas: Vec<Comparacion>,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
pub struct PesosCapa {
    /// Suma de los k pesos tal como vienen.
    pub suma_media: f64,
    /// Parte del total (renormalizado solo para el analisis) de los primeros 1, 2 y 4 expertos.
    pub top1: f64,
    pub top2: f64,
    pub top4: f64,
}

/// Distribucion (sobre todos los pares token-capa) de la parte del total, renormalizado solo
/// para el analisis, que se llevan los expertos en ciertas posiciones del top-k.
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
pub struct DistribucionParte {
    pub media: f64,
    pub p50: f64,
    pub p95: f64,
    pub maximo: f64,
    /// Fraccion de los pares con parte menor que 2 %, 5 % y 10 %.
    pub bajo_2pct: f64,
    pub bajo_5pct: f64,
    pub bajo_10pct: f64,
}

/// Fragilidad (T0.8b): cuanto pesan los ultimos expertos del top-k (solo si `k >= 8`).
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
pub struct Cola {
    pub septimo: DistribucionParte,
    pub octavo: DistribucionParte,
    pub septimo_y_octavo: DistribucionParte,
}

#[derive(Serialize, Debug)]
pub struct Pesos {
    pub total: PesosCapa,
    pub capas: Vec<PesosCapa>,
    pub cola: Option<Cola>,
}

#[derive(Serialize, Debug)]
pub struct MetricasFase {
    pub fase: Fase,
    pub tokens: u64,
    pub solapamiento: Solapamiento,
    pub lru: Vec<LruCapacidad>,
    pub popularidad: Popularidad,
    pub coactivacion: Coactivacion,
    pub prediccion: Prediccion,
    pub pesos: Pesos,
}

#[derive(Serialize, Debug)]
pub struct BuclePrompt {
    pub id: String,
    pub tokens_generados: usize,
    pub fraccion: f64,
}

#[derive(Serialize, Debug)]
pub struct Bucles {
    pub largo_ngrama: usize,
    pub por_prompt: Vec<BuclePrompt>,
    /// Ponderada por tokens generados.
    pub total: Option<f64>,
}

#[derive(Serialize, Debug)]
pub struct FilaPrompt {
    pub id: String,
    pub fase: Fase,
    pub tokens: usize,
    pub solapamiento: Comparacion,
    pub lru16: Comparacion,
}

#[derive(Serialize, Debug)]
pub struct InfoPrompt {
    pub id: String,
    pub tokens_prompt: usize,
    pub tokens_generados: usize,
}

#[derive(Serialize, Debug)]
pub struct Informe {
    pub equipo: String,
    pub sha256_modelo: Option<String>,
    pub llama_cpp_commit: Option<String>,
    pub semilla: u64,
    pub repeticiones: usize,
    pub capas: usize,
    pub k: usize,
    pub expertos: usize,
    pub prompts: Vec<InfoPrompt>,
    pub fases: Vec<MetricasFase>,
    pub bucles: Bucles,
    pub por_prompt: Vec<FilaPrompt>,
}

/// Acumulador de una metrica contra su linea de base.
#[derive(Clone, Copy, Default, Debug)]
struct Parcial {
    valor: f64,
    base: f64,
    n: u64,
    n_base: u64,
}

impl Parcial {
    fn sumar(&mut self, o: &Parcial) {
        self.valor += o.valor;
        self.base += o.base;
        self.n += o.n;
        self.n_base += o.n_base;
    }

    fn comparacion(&self) -> Comparacion {
        Comparacion {
            valor: (self.n > 0).then(|| self.valor / self.n as f64),
            base: (self.n_base > 0).then(|| self.base / self.n_base as f64),
        }
    }
}

fn sumados<'a>(parciales: impl Iterator<Item = &'a Parcial>) -> Parcial {
    let mut total = Parcial::default();
    parciales.for_each(|p| total.sumar(p));
    total
}

fn media(valores: impl Iterator<Item = f64>) -> f64 {
    let (suma, n) = valores.fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
    if n == 0 { 0.0 } else { suma / n as f64 }
}

fn media_opcional(valores: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let presentes: Vec<f64> = valores.flatten().collect();
    (!presentes.is_empty()).then(|| media(presentes.into_iter()))
}

fn comunes(a: &Conjunto, b: &Conjunto) -> u32 {
    a.iter().zip(b).map(|(x, y)| (x & y).count_ones()).sum()
}

fn marcar(conjunto: &mut Conjunto, experto: u8) {
    conjunto[usize::from(experto) / 64] |= 1 << (experto % 64);
}

/// Pasos de una fase dentro de un prompt (las fases son contiguas: lo valida la lectura).
fn rango(p: &PromptTraza, fase: Fase) -> Range<usize> {
    let Some(inicio) = p.pasos.iter().position(|s| s.fase == fase) else {
        return 0..0;
    };
    let fin = p.pasos[inicio..]
        .iter()
        .position(|s| s.fase != fase)
        .map_or(p.pasos.len(), |d| inicio + d);
    inicio..fin
}

fn tokens_de_fase(t: &Trazas, fase: Fase) -> u64 {
    t.prompts.iter().map(|p| rango(p, fase).len() as u64).sum()
}

// ---------------------------------------------------------------- 1. solapamiento

/// [prompt][fase][capa]. `valor` = |S(t) ∩ S(t-1)|; `base` = |S(t) ∩ S(u)| con `u` un token al azar
/// de otro prompt, misma fase (promedio de `REPETICIONES` sorteos). El mismo `u` vale para todas
/// las capas, asi cada token conserva su estructura entre capas.
fn solapamiento(t: &Trazas) -> Vec<Vec<Vec<Parcial>>> {
    let mut azar = Azar::nuevo(SEMILLA ^ 0x01);
    let mut res = vec![vec![vec![Parcial::default(); t.capas]; 2]; t.prompts.len()];
    for fase in Fase::TODAS {
        let f = fase.indice();
        let pool: Vec<(usize, usize)> = t
            .prompts
            .iter()
            .enumerate()
            .flat_map(|(p, pr)| rango(pr, fase).map(move |i| (p, i)))
            .collect();
        for (p, pr) in t.prompts.iter().enumerate() {
            let hay_otros = pool.iter().any(|&(q, _)| q != p);
            for i in rango(pr, fase).skip(1) {
                for c in 0..t.capas {
                    let acum = &mut res[p][f][c];
                    acum.valor += f64::from(comunes(
                        &pr.pasos[i].conjuntos[c],
                        &pr.pasos[i - 1].conjuntos[c],
                    ));
                    acum.n += 1;
                }
                if !hay_otros {
                    continue;
                }
                for _ in 0..REPETICIONES {
                    let (q, j) = loop {
                        let candidato = pool[azar.por_debajo(pool.len())];
                        if candidato.0 != p {
                            break candidato;
                        }
                    };
                    for c in 0..t.capas {
                        res[p][f][c].base += f64::from(comunes(
                            &pr.pasos[i].conjuntos[c],
                            &t.prompts[q].pasos[j].conjuntos[c],
                        )) / REPETICIONES as f64;
                    }
                }
                for c in 0..t.capas {
                    res[p][f][c].n_base += 1;
                }
            }
        }
    }
    res
}

// ---------------------------------------------------------------- 2. cache LRU

/// Acierto (|S ∩ cache| / k) de cada token de `orden`, para cada capacidad de `caps` (ordenadas
/// de menor a mayor). Una sola pila de recencia sirve para todas las capacidades: la cache LRU de
/// capacidad C son los C primeros de la pila. Salida plana: `[posicion * caps.len() + cap]`.
fn aciertos_lru(
    pr: &PromptTraza,
    capa: usize,
    orden: &[usize],
    caps: &[usize],
    k: usize,
) -> Vec<f64> {
    let mayor = caps.last().copied().unwrap_or(0);
    let mut pila: Vec<u8> = Vec::with_capacity(mayor + k);
    let mut salida = Vec::with_capacity(orden.len() * caps.len());
    for &s in orden {
        let paso = &pr.pasos[s];
        let mut mascara: Conjunto = [0; 4];
        let mut hasta = 0;
        for &cap in caps {
            let tope = cap.min(pila.len());
            while hasta < tope {
                marcar(&mut mascara, pila[hasta]);
                hasta += 1;
            }
            salida.push(f64::from(comunes(&paso.conjuntos[capa], &mascara)) / k as f64);
        }
        for &e in &paso.expertos[capa] {
            if let Some(i) = pila.iter().position(|&x| x == e) {
                pila.remove(i);
            }
            pila.insert(0, e);
        }
        pila.truncate(mayor);
    }
    salida
}

/// [prompt][fase][capa][capacidad]. La base repite el calculo con el orden de los tokens
/// barajado dentro de cada fase del prompt.
fn lru(t: &Trazas, caps: &[usize]) -> Vec<Vec<Vec<Vec<Parcial>>>> {
    let mut azar = Azar::nuevo(SEMILLA ^ 0x02);
    let mut res =
        vec![vec![vec![vec![Parcial::default(); caps.len()]; t.capas]; 2]; t.prompts.len()];
    for (p, pr) in t.prompts.iter().enumerate() {
        let identidad: Vec<usize> = (0..pr.pasos.len()).collect();
        for c in 0..t.capas {
            let hits = aciertos_lru(pr, c, &identidad, caps, t.k);
            for (pos, &s) in identidad.iter().enumerate() {
                let f = pr.pasos[s].fase.indice();
                for (ci, acum) in res[p][f][c].iter_mut().enumerate() {
                    acum.valor += hits[pos * caps.len() + ci];
                    acum.n += 1;
                    acum.n_base += 1;
                }
            }
        }
        for _ in 0..REPETICIONES {
            let mut orden = Vec::with_capacity(pr.pasos.len());
            for fase in Fase::TODAS {
                let mut grupo: Vec<usize> = rango(pr, fase).collect();
                azar.barajar(&mut grupo);
                orden.extend(grupo);
            }
            for c in 0..t.capas {
                let hits = aciertos_lru(pr, c, &orden, caps, t.k);
                for (pos, &s) in orden.iter().enumerate() {
                    let f = pr.pasos[s].fase.indice();
                    for (ci, acum) in res[p][f][c].iter_mut().enumerate() {
                        acum.base += hits[pos * caps.len() + ci] / REPETICIONES as f64;
                    }
                }
            }
        }
    }
    res
}

// ---------------------------------------------------------------- 3. popularidad

fn conteos(t: &Trazas, fase: Fase) -> Vec<Vec<u64>> {
    let mut cuentas = vec![vec![0u64; t.e]; t.capas];
    for pr in &t.prompts {
        for paso in &pr.pasos[rango(pr, fase)] {
            for (c, expertos) in paso.expertos.iter().enumerate() {
                for &x in expertos {
                    cuentas[c][usize::from(x)] += 1;
                }
            }
        }
    }
    cuentas
}

fn popularidad_capa(cuentas: &[u64]) -> PopularidadCapa {
    let e = cuentas.len();
    let total: u64 = cuentas.iter().sum();
    let mut ordenadas = cuentas.to_vec();
    ordenadas.sort_unstable_by_key(|&c| Reverse(c));
    let fraccion = |n: usize| {
        let suma: u64 = ordenadas.iter().take(n).sum();
        if total == 0 {
            0.0
        } else {
            suma as f64 / total as f64
        }
    };
    let entropia: f64 = cuentas
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / total as f64;
            -p * p.ln()
        })
        .sum();
    let medio = total as f64 / e as f64;
    PopularidadCapa {
        top8: fraccion(8),
        top16: fraccion(16),
        entropia_normalizada: if e > 1 {
            entropia / (e as f64).ln()
        } else {
            1.0
        },
        max_sobre_medio: if medio > 0.0 {
            ordenadas.first().copied().unwrap_or(0) as f64 / medio
        } else {
            0.0
        },
        nunca_usados: cuentas.iter().filter(|&&c| c == 0).count() as f64,
    }
}

fn popularidad(t: &Trazas, fase: Fase) -> Popularidad {
    let capas: Vec<PopularidadCapa> = conteos(t, fase)
        .iter()
        .map(|c| popularidad_capa(c))
        .collect();
    let m = |f: fn(&PopularidadCapa) -> f64| media(capas.iter().map(f));
    Popularidad {
        total: PopularidadCapa {
            top8: m(|c| c.top8),
            top16: m(|c| c.top16),
            entropia_normalizada: m(|c| c.entropia_normalizada),
            max_sobre_medio: m(|c| c.max_sobre_medio),
            nunca_usados: m(|c| c.nunca_usados),
        },
        capas,
    }
}

// ---------------------------------------------------------------- 4. coactivacion

fn coactivacion_capa(t: &Trazas, fase: Fase, capa: usize) -> CoactivacionCapa {
    let e = t.e;
    let mut por_experto = vec![0u64; e];
    let mut juntos = vec![0u64; e * e];
    let mut n_tokens = 0u64;
    for pr in &t.prompts {
        for paso in &pr.pasos[rango(pr, fase)] {
            n_tokens += 1;
            let elegidos = &paso.expertos[capa];
            for (a, &x) in elegidos.iter().enumerate() {
                por_experto[usize::from(x)] += 1;
                for &y in &elegidos[a + 1..] {
                    let (i, j) = (usize::from(x.min(y)), usize::from(x.max(y)));
                    juntos[i * e + j] += 1;
                }
            }
        }
    }
    let (mut observados, mut mayor_2, mut menor_05) = (0u64, 0u64, 0u64);
    let mut pares = Vec::new();
    for i in 0..e {
        for j in i + 1..e {
            let conteo = juntos[i * e + j];
            if conteo == 0 {
                continue;
            }
            observados += 1;
            // lift = P(i y j) / (P(i) P(j)), con P = fraccion de tokens.
            let lift =
                conteo as f64 * n_tokens as f64 / (por_experto[i] as f64 * por_experto[j] as f64);
            mayor_2 += u64::from(lift > 2.0);
            menor_05 += u64::from(lift < 0.5);
            if conteo >= MIN_COAPARICIONES {
                pares.push(ParLift {
                    i: u8::try_from(i).unwrap_or(u8::MAX),
                    j: u8::try_from(j).unwrap_or(u8::MAX),
                    conteo,
                    lift,
                });
            }
        }
    }
    pares.sort_by(|a, b| {
        b.lift
            .total_cmp(&a.lift)
            .then(b.conteo.cmp(&a.conteo))
            .then((a.i, a.j).cmp(&(b.i, b.j)))
    });
    pares.truncate(PARES_TOP);
    let posibles = (e * (e - 1) / 2) as f64;
    let frac = |n: u64| (observados > 0).then(|| n as f64 / observados as f64);
    CoactivacionCapa {
        frac_lift_mayor_2: frac(mayor_2),
        frac_lift_menor_0_5: frac(menor_05),
        frac_pares_nunca_juntos: if posibles > 0.0 {
            (posibles - observados as f64) / posibles
        } else {
            0.0
        },
        mejores: pares,
    }
}

fn coactivacion(t: &Trazas, fase: Fase) -> Coactivacion {
    let capas: Vec<CoactivacionCapa> = (0..t.capas)
        .map(|c| coactivacion_capa(t, fase, c))
        .collect();
    Coactivacion {
        total: CoactivacionTotal {
            frac_lift_mayor_2: media_opcional(capas.iter().map(|c| c.frac_lift_mayor_2)),
            frac_lift_menor_0_5: media_opcional(capas.iter().map(|c| c.frac_lift_menor_0_5)),
            frac_pares_nunca_juntos: media(capas.iter().map(|c| c.frac_pares_nunca_juntos)),
        },
        capas,
    }
}

// ---------------------------------------------------------------- 5. prediccion entre capas

/// Los `k` ids de mayor puntaje (empates: el id menor), como conjunto.
fn mejores(puntajes: &[u64], k: usize) -> Conjunto {
    let mut ids: Vec<usize> = (0..puntajes.len()).collect();
    ids.sort_by_key(|&i| (Reverse(puntajes[i]), i));
    let mut conjunto: Conjunto = [0; 4];
    for &i in ids.iter().take(k) {
        marcar(&mut conjunto, u8::try_from(i).unwrap_or(u8::MAX));
    }
    conjunto
}

/// Prediccion de S(L+1) a partir de S(L) del mismo token, dejando un prompt afuera (se entrena
/// con los demas, misma fase). Base: los k mas populares de la capa L+1 (mismo entrenamiento).
fn prediccion(t: &Trazas, fase: Fase) -> Prediccion {
    let (e, k) = (t.e, t.k);
    let pares_de_capas = t.capas.saturating_sub(1);
    let mut capas = vec![Parcial::default(); pares_de_capas];
    for (h, prueba) in t.prompts.iter().enumerate() {
        let mut transiciones = vec![vec![0u64; e * e]; pares_de_capas];
        let mut populares = vec![vec![0u64; e]; t.capas];
        let mut entrenados = 0u64;
        for (q, pr) in t.prompts.iter().enumerate() {
            if q == h {
                continue;
            }
            for paso in &pr.pasos[rango(pr, fase)] {
                entrenados += 1;
                for (c, elegidos) in paso.expertos.iter().enumerate() {
                    for &x in elegidos {
                        populares[c][usize::from(x)] += 1;
                    }
                }
                for l in 0..pares_de_capas {
                    for &a in &paso.expertos[l] {
                        for &b in &paso.expertos[l + 1] {
                            transiciones[l][usize::from(a) * e + usize::from(b)] += 1;
                        }
                    }
                }
            }
        }
        if entrenados == 0 {
            continue;
        }
        let base_por_capa: Vec<Conjunto> = (0..pares_de_capas)
            .map(|l| mejores(&populares[l + 1], k))
            .collect();
        for paso in &prueba.pasos[rango(prueba, fase)] {
            for l in 0..pares_de_capas {
                let mut puntajes = vec![0u64; e];
                for &a in &paso.expertos[l] {
                    for (b, p) in puntajes.iter_mut().enumerate() {
                        *p += transiciones[l][usize::from(a) * e + b];
                    }
                }
                let real = &paso.conjuntos[l + 1];
                let acum = &mut capas[l];
                acum.valor += f64::from(comunes(&mejores(&puntajes, k), real)) / k as f64;
                acum.base += f64::from(comunes(&base_por_capa[l], real)) / k as f64;
                acum.n += 1;
                acum.n_base += 1;
            }
        }
    }
    Prediccion {
        base: "los k expertos mas populares de la capa siguiente",
        total: sumados(capas.iter()).comparacion(),
        capas: capas.iter().map(Parcial::comparacion).collect(),
    }
}

// ---------------------------------------------------------------- 6. pesos

fn pesos_capa(t: &Trazas, fase: Fase, capa: usize) -> PesosCapa {
    let (mut suma_total, mut n) = (0.0f64, 0u64);
    let (mut p1, mut p2, mut p4, mut n_norm) = (0.0f64, 0.0f64, 0.0f64, 0u64);
    for pr in &t.prompts {
        for paso in &pr.pasos[rango(pr, fase)] {
            let mut w: Vec<f64> = paso.pesos[capa].iter().map(|&x| f64::from(x)).collect();
            w.sort_by(|a, b| b.total_cmp(a));
            let suma: f64 = w.iter().sum();
            suma_total += suma;
            n += 1;
            if suma > 0.0 {
                let parte = |m: usize| w.iter().take(m).sum::<f64>() / suma;
                p1 += parte(1);
                p2 += parte(2);
                p4 += parte(4);
                n_norm += 1;
            }
        }
    }
    let div = |x: f64, d: u64| if d == 0 { 0.0 } else { x / d as f64 };
    PesosCapa {
        suma_media: div(suma_total, n),
        top1: div(p1, n_norm),
        top2: div(p2, n_norm),
        top4: div(p4, n_norm),
    }
}

fn distribucion(mut v: Vec<f64>) -> DistribucionParte {
    v.sort_by(f64::total_cmp);
    let n = v.len().max(1);
    let q = |p: f64| {
        v.get(((p * (n - 1) as f64).round()) as usize)
            .copied()
            .unwrap_or(0.0)
    };
    let bajo = |u: f64| v.iter().filter(|x| **x < u).count() as f64 / n as f64;
    DistribucionParte {
        media: media(v.iter().copied()),
        p50: q(0.5),
        p95: q(0.95),
        maximo: v.last().copied().unwrap_or(0.0),
        bajo_2pct: bajo(0.02),
        bajo_5pct: bajo(0.05),
        bajo_10pct: bajo(0.10),
    }
}

/// Parte del 7.o y el 8.o del top-k (ordenado por peso) en cada par token-capa.
fn cola(t: &Trazas, fase: Fase) -> Option<Cola> {
    if t.k < 8 {
        return None;
    }
    let (mut s7, mut s8, mut s78) = (Vec::new(), Vec::new(), Vec::new());
    for pr in &t.prompts {
        for paso in &pr.pasos[rango(pr, fase)] {
            for capa in 0..t.capas {
                let mut w: Vec<f64> = paso.pesos[capa].iter().map(|&x| f64::from(x)).collect();
                w.sort_by(|a, b| b.total_cmp(a));
                let suma: f64 = w.iter().sum();
                if suma > 0.0 {
                    s7.push(w[6] / suma);
                    s8.push(w[7] / suma);
                    s78.push((w[6] + w[7]) / suma);
                }
            }
        }
    }
    (!s78.is_empty()).then(|| Cola {
        septimo: distribucion(s7),
        octavo: distribucion(s8),
        septimo_y_octavo: distribucion(s78),
    })
}

fn pesos(t: &Trazas, fase: Fase) -> Pesos {
    let capas: Vec<PesosCapa> = (0..t.capas).map(|c| pesos_capa(t, fase, c)).collect();
    let m = |f: fn(&PesosCapa) -> f64| media(capas.iter().map(f));
    Pesos {
        cola: cola(t, fase),
        total: PesosCapa {
            suma_media: m(|c| c.suma_media),
            top1: m(|c| c.top1),
            top2: m(|c| c.top2),
            top4: m(|c| c.top4),
        },
        capas,
    }
}

// ---------------------------------------------------------------- 7. bucles

/// Fraccion de los tokens generados que forman parte de un n-grama de `largo` tokens que se
/// repite dentro de la misma salida.
fn fraccion_en_bucle(tokens: &[i32], largo: usize) -> f64 {
    if tokens.len() < largo || largo == 0 {
        return 0.0;
    }
    let mut apariciones: HashMap<&[i32], Vec<usize>> = HashMap::new();
    for (inicio, ventana) in tokens.windows(largo).enumerate() {
        apariciones.entry(ventana).or_default().push(inicio);
    }
    let mut en_bucle = vec![false; tokens.len()];
    for inicios in apariciones.values().filter(|v| v.len() >= 2) {
        for &inicio in inicios {
            en_bucle[inicio..inicio + largo].fill(true);
        }
    }
    en_bucle.iter().filter(|&&b| b).count() as f64 / tokens.len() as f64
}

fn bucles(t: &Trazas) -> Bucles {
    let por_prompt: Vec<BuclePrompt> = t
        .prompts
        .iter()
        .map(|pr| {
            let generados: Vec<i32> = pr.pasos[rango(pr, Fase::Generado)]
                .iter()
                .map(|s| s.token)
                .collect();
            BuclePrompt {
                id: pr.id.clone(),
                tokens_generados: generados.len(),
                fraccion: fraccion_en_bucle(&generados, LARGO_BUCLE),
            }
        })
        .collect();
    let tokens: usize = por_prompt.iter().map(|b| b.tokens_generados).sum();
    let total = (tokens > 0).then(|| {
        por_prompt
            .iter()
            .map(|b| b.fraccion * b.tokens_generados as f64)
            .sum::<f64>()
            / tokens as f64
    });
    Bucles {
        largo_ngrama: LARGO_BUCLE,
        por_prompt,
        total,
    }
}

// ---------------------------------------------------------------- todo junto

pub fn analizar(
    t: &Trazas,
    equipo: &str,
    sha256_modelo: Option<String>,
    llama_cpp_commit: Option<String>,
) -> Informe {
    let sol = solapamiento(t);
    let caps = CAPACIDADES_LRU;
    let lru_p = lru(t, &caps);
    let mut fases = Vec::new();
    for fase in Fase::TODAS {
        let tokens = tokens_de_fase(t, fase);
        if tokens == 0 {
            continue;
        }
        let f = fase.indice();
        let por_capa = |c: usize| sumados((0..t.prompts.len()).map(|p| &sol[p][f][c]));
        let azar_uniforme = (t.k * t.k) as f64 / t.e as f64;
        fases.push(MetricasFase {
            fase,
            tokens,
            solapamiento: Solapamiento {
                azar_uniforme,
                base: "barajado: cada token con uno al azar de otro prompt, misma fase",
                total: sumados((0..t.capas).map(&por_capa).collect::<Vec<_>>().iter())
                    .comparacion(),
                capas: (0..t.capas).map(|c| por_capa(c).comparacion()).collect(),
            },
            lru: caps
                .iter()
                .enumerate()
                .map(|(ci, &capacidad)| {
                    let capa =
                        |c: usize| sumados((0..t.prompts.len()).map(|p| &lru_p[p][f][c][ci]));
                    LruCapacidad {
                        capacidad,
                        base: "mismo calculo con los tokens barajados dentro de cada fase",
                        total: sumados((0..t.capas).map(&capa).collect::<Vec<_>>().iter())
                            .comparacion(),
                        capas: (0..t.capas).map(|c| capa(c).comparacion()).collect(),
                    }
                })
                .collect(),
            popularidad: popularidad(t, fase),
            coactivacion: coactivacion(t, fase),
            prediccion: prediccion(t, fase),
            pesos: pesos(t, fase),
        });
    }

    let indice16 = caps.iter().position(|&c| c == 16);
    let mut por_prompt = Vec::new();
    for (p, pr) in t.prompts.iter().enumerate() {
        for fase in Fase::TODAS {
            let tokens = rango(pr, fase).len();
            if tokens == 0 {
                continue;
            }
            let f = fase.indice();
            por_prompt.push(FilaPrompt {
                id: pr.id.clone(),
                fase,
                tokens,
                solapamiento: sumados(sol[p][f].iter()).comparacion(),
                lru16: indice16.map_or_else(Comparacion::default, |ci| {
                    sumados(lru_p[p][f].iter().map(|c| &c[ci])).comparacion()
                }),
            });
        }
    }

    Informe {
        equipo: equipo.to_string(),
        sha256_modelo,
        llama_cpp_commit,
        semilla: SEMILLA,
        repeticiones: REPETICIONES,
        capas: t.capas,
        k: t.k,
        expertos: t.e,
        prompts: t
            .prompts
            .iter()
            .map(|pr| InfoPrompt {
                id: pr.id.clone(),
                tokens_prompt: rango(pr, Fase::Prompt).len(),
                tokens_generados: rango(pr, Fase::Generado).len(),
            })
            .collect(),
        fases,
        bucles: bucles(t),
        por_prompt,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::analisis::pruebas::{linea, por_capa, trazas};

    const K8: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

    fn fase_de(informe: &Informe, fase: Fase) -> &MetricasFase {
        informe.fases.iter().find(|f| f.fase == fase).unwrap()
    }

    #[test]
    fn tokens_identicos_seguidos_dan_solapamiento_k_y_acierto_lru_1_desde_el_segundo() {
        let lineas: Vec<_> = (0..10).map(|i| linea(Fase::Prompt, i, 2, &K8)).collect();
        let t = trazas(vec![("a", lineas)], 64);
        let informe = analizar(&t, "x", None, None);
        let f = fase_de(&informe, Fase::Prompt);
        assert_eq!(f.solapamiento.total.valor, Some(8.0));
        assert_eq!(f.solapamiento.azar_uniforme, 1.0);
        // con un solo prompt no hay otro del que sacar la base barajada
        assert_eq!(f.solapamiento.total.base, None);

        let pr = &t.prompts[0];
        let orden: Vec<usize> = (0..10).collect();
        let hits = aciertos_lru(pr, 0, &orden, &CAPACIDADES_LRU, 8);
        for (pos, fila) in hits.chunks(CAPACIDADES_LRU.len()).enumerate() {
            let esperado = if pos == 0 { 0.0 } else { 1.0 };
            assert!(fila.iter().all(|&h| h == esperado), "token {pos}: {fila:?}");
        }
        // el promedio incluye el primer token (cache vacia): 9 de 10
        for l in &f.lru {
            assert!((l.total.valor.unwrap() - 0.9).abs() < 1e-12);
        }
    }

    #[test]
    fn conjuntos_disjuntos_que_rotan_con_capacidad_k_dan_acierto_cero() {
        let a: Vec<u8> = (0..8).collect();
        let b: Vec<u8> = (8..16).collect();
        let lineas: Vec<_> = (0..12)
            .map(|i| linea(Fase::Prompt, i, 1, if i % 2 == 0 { &a } else { &b }))
            .collect();
        let t = trazas(vec![("a", lineas)], 16);
        let orden: Vec<usize> = (0..12).collect();
        let hits = aciertos_lru(&t.prompts[0], 0, &orden, &[8], 8);
        assert!(hits.iter().all(|&h| h == 0.0), "{hits:?}");
        // con capacidad 16 la cache guarda los dos conjuntos y acierta desde el tercer token
        let hits16 = aciertos_lru(&t.prompts[0], 0, &orden, &[8, 16], 8);
        let en_16: Vec<f64> = hits16.chunks(2).map(|f| f[1]).collect();
        assert_eq!(&en_16[..2], &[0.0, 0.0]);
        assert!(en_16[2..].iter().all(|&h| h == 1.0));
        // solapamiento entre tokens seguidos: 0
        let informe = analizar(&t, "x", None, None);
        assert_eq!(
            fase_de(&informe, Fase::Prompt).solapamiento.total.valor,
            Some(0.0)
        );
    }

    #[test]
    fn popularidad_uniforme_da_entropia_normalizada_1() {
        let conjuntos: [&[u8]; 4] = [&[0, 1], &[2, 3], &[4, 5], &[6, 7]];
        let lineas: Vec<_> = (0..40)
            .map(|i| linea(Fase::Prompt, i, 1, conjuntos[i as usize % 4]))
            .collect();
        let t = trazas(vec![("a", lineas)], 8);
        let informe = analizar(&t, "x", None, None);
        let pop = &fase_de(&informe, Fase::Prompt).popularidad.capas[0];
        assert!((pop.entropia_normalizada - 1.0).abs() < 1e-12);
        assert!((pop.max_sobre_medio - 1.0).abs() < 1e-12);
        assert_eq!(pop.nunca_usados, 0.0);
        assert_eq!(pop.top8, 1.0);
    }

    #[test]
    fn popularidad_concentrada_baja_la_entropia_y_cuenta_los_nunca_usados() {
        let lineas: Vec<_> = (0..20)
            .map(|i| linea(Fase::Prompt, i, 1, &[0, 1]))
            .collect();
        let t = trazas(vec![("a", lineas)], 8);
        let pop = &analizar(&t, "x", None, None).fases[0].popularidad.capas[0];
        assert_eq!(pop.nunca_usados, 6.0);
        assert!(pop.entropia_normalizada < 0.4);
        assert_eq!(pop.top8, 1.0);
        assert_eq!(pop.max_sobre_medio, 4.0);
    }

    #[test]
    fn dos_expertos_que_siempre_aparecen_juntos_tienen_el_mayor_lift() {
        // E = 16, k = 8. Cada 4 tokens, uno lleva {0, 1}; el resto de los lugares los llena una
        // rotacion de los otros 14 expertos. P(0) = P(1) = P(0 y 1) = 1/4, asi que lift = 4.
        let otros: Vec<u8> = (2..16).collect();
        let lineas: Vec<_> = (0..200u32)
            .map(|i| {
                let base = i as usize * 3;
                let (fijos, cuantos): (Vec<u8>, usize) = if i % 4 == 0 {
                    (vec![0, 1], 6)
                } else {
                    (vec![], 8)
                };
                let mut set = fijos;
                set.extend((0..cuantos).map(|j| otros[(base + j) % 14]));
                linea(Fase::Prompt, i, 1, &set)
            })
            .collect();
        let t = trazas(vec![("a", lineas)], 16);
        let informe = analizar(&t, "x", None, None);
        let capa = &fase_de(&informe, Fase::Prompt).coactivacion.capas[0];
        let mejor = capa.mejores[0];
        assert_eq!((mejor.i, mejor.j), (0, 1));
        assert_eq!(mejor.conteo, 50);
        assert!((mejor.lift - 4.0).abs() < 1e-12);
        assert!(capa.mejores.iter().skip(1).all(|p| p.lift < 4.0));
        assert!(capa.frac_lift_mayor_2.unwrap() > 0.0);
    }

    #[test]
    fn si_la_capa_siguiente_es_funcion_de_la_anterior_la_prediccion_acierta_siempre() {
        // E = 16, k = 4, 2 capas. Capa 0: ventana circular de 4 ids que avanza; capa 1: la misma
        // ventana corrida 8 lugares. Se predice la capa 1 de un prompt con lo aprendido en los otros.
        let ventana = |a: usize| -> Vec<u8> { (0..4).map(|j| ((a + j) % 16) as u8).collect() };
        let prompt = |desfase: usize| -> Vec<_> {
            (0..32usize)
                .map(|i| {
                    let a = (i + desfase) % 16;
                    let capa1: Vec<u8> = ventana(a).iter().map(|&e| (e + 8) % 16).collect();
                    por_capa(Fase::Prompt, i as u32, &[ventana(a), capa1])
                })
                .collect()
        };
        let t = trazas(
            vec![("a", prompt(0)), ("b", prompt(5)), ("c", prompt(11))],
            16,
        );
        let informe = analizar(&t, "x", None, None);
        let pred = &fase_de(&informe, Fase::Prompt).prediccion;
        assert_eq!(pred.total.valor, Some(1.0));
        assert!(pred.total.base.unwrap() < 0.5, "{:?}", pred.total);
        assert_eq!(pred.capas.len(), 1);
    }

    #[test]
    fn la_base_barajada_absorbe_la_popularidad() {
        // Dos prompts donde todos los tokens eligen lo mismo: hay repeticion perfecta, pero toda
        // viene de la popularidad; observado y barajado coinciden (la memoria real es 0).
        let prompt =
            |_: u8| -> Vec<_> { (0..10).map(|i| linea(Fase::Prompt, i, 1, &K8)).collect() };
        let t = trazas(vec![("a", prompt(0)), ("b", prompt(1))], 64);
        let informe = analizar(&t, "x", None, None);
        let sol = &fase_de(&informe, Fase::Prompt).solapamiento;
        assert_eq!(sol.total.valor, Some(8.0));
        // la base promedia 20 sumas flotantes: coincide salvo redondeo
        assert!(
            (sol.total.base.unwrap() - 8.0).abs() < 1e-9,
            "{:?}",
            sol.total
        );
    }

    #[test]
    fn la_base_barajada_de_tokens_independientes_se_acerca_al_azar() {
        // Tokens con conjuntos al azar uniforme: observado y barajado cerca de k^2/E = 1.
        let mut azar = Azar::nuevo(99);
        let prompt = |azar: &mut Azar| -> Vec<_> {
            (0..300u32)
                .map(|i| {
                    let mut ids: Vec<u8> = (0..64).collect();
                    azar.barajar(&mut ids);
                    ids.truncate(8);
                    linea(Fase::Prompt, i, 1, &ids)
                })
                .collect()
        };
        let t = trazas(vec![("a", prompt(&mut azar)), ("b", prompt(&mut azar))], 64);
        let informe = analizar(&t, "x", None, None);
        let sol = &fase_de(&informe, Fase::Prompt).solapamiento;
        assert!(
            (sol.total.valor.unwrap() - 1.0).abs() < 0.15,
            "{:?}",
            sol.total
        );
        assert!(
            (sol.total.base.unwrap() - 1.0).abs() < 0.15,
            "{:?}",
            sol.total
        );
    }

    #[test]
    fn un_ngrama_repetido_se_cuenta_como_bucle() {
        let mut tokens: Vec<i32> = (1..=8).collect();
        tokens.push(100);
        tokens.extend(1..=8);
        tokens.push(200);
        // 8 + 8 tokens repetidos de 18
        assert!((fraccion_en_bucle(&tokens, 8) - 16.0 / 18.0).abs() < 1e-12);
        assert_eq!(fraccion_en_bucle(&(0..30).collect::<Vec<_>>(), 8), 0.0);
        assert_eq!(fraccion_en_bucle(&[1, 2, 3], 8), 0.0);
        // un bucle de periodo corto: toda la salida
        let periodico: Vec<i32> = (0..40).map(|i| i % 4).collect();
        assert_eq!(fraccion_en_bucle(&periodico, 8), 1.0);
    }

    #[test]
    fn los_bucles_miran_solo_los_tokens_generados() {
        let mut lineas: Vec<_> = (0..4).map(|i| linea(Fase::Prompt, i, 1, &[0, 1])).collect();
        for (n, tok) in [1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10]
            .into_iter()
            .enumerate()
        {
            let mut l = linea(Fase::Generado, 4 + n as u32, 1, &[0, 1]);
            l.token = tok;
            lineas.push(l);
        }
        let t = trazas(vec![("a", lineas)], 8);
        let b = bucles(&t);
        assert_eq!(b.por_prompt[0].tokens_generados, 18);
        assert!((b.por_prompt[0].fraccion - 16.0 / 18.0).abs() < 1e-12);
        assert!((b.total.unwrap() - 16.0 / 18.0).abs() < 1e-12);
    }

    #[test]
    fn los_pesos_se_miden_tal_como_vienen_y_renormalizados() {
        let mut l = linea(Fase::Prompt, 0, 1, &[0, 1, 2, 3, 4, 5, 6, 7]);
        // suma 0.5: pesos que no suman 1, como en OLMoE
        l.pesos[0] = vec![0.2, 0.1, 0.05, 0.05, 0.04, 0.03, 0.02, 0.01];
        let t = trazas(vec![("a", vec![l])], 8);
        let p = &analizar(&t, "x", None, None).fases[0].pesos.capas[0];
        assert!((p.suma_media - 0.5).abs() < 1e-6);
        assert!((p.top1 - 0.4).abs() < 1e-6);
        assert!((p.top2 - 0.6).abs() < 1e-6);
        assert!((p.top4 - 0.8).abs() < 1e-6);
    }

    #[test]
    fn las_fases_y_los_prompts_no_se_mezclan() {
        // Un prompt con 2 tokens de prompt iguales y 2 generados iguales entre si pero distintos
        // de los de prompt: el paso de una fase a la otra no cuenta como par seguido.
        let a = [0u8, 1];
        let b = [2u8, 3];
        let lineas = vec![
            linea(Fase::Prompt, 0, 1, &a),
            linea(Fase::Prompt, 1, 1, &a),
            linea(Fase::Generado, 2, 1, &b),
            linea(Fase::Generado, 3, 1, &b),
        ];
        let t = trazas(vec![("a", lineas)], 8);
        let informe = analizar(&t, "x", None, None);
        assert_eq!(
            fase_de(&informe, Fase::Prompt).solapamiento.total.valor,
            Some(2.0)
        );
        assert_eq!(
            fase_de(&informe, Fase::Generado).solapamiento.total.valor,
            Some(2.0)
        );
        assert_eq!(fase_de(&informe, Fase::Prompt).tokens, 2);
        assert_eq!(fase_de(&informe, Fase::Generado).tokens, 2);
    }

    #[test]
    fn el_informe_es_reproducible() {
        let mut azar = Azar::nuevo(5);
        let prompt = |azar: &mut Azar| -> Vec<_> {
            (0..60u32)
                .map(|i| {
                    let mut ids: Vec<u8> = (0..16).collect();
                    azar.barajar(&mut ids);
                    ids.truncate(4);
                    let fase = if i < 40 { Fase::Prompt } else { Fase::Generado };
                    linea(fase, i, 3, &ids)
                })
                .collect()
        };
        let t = trazas(
            vec![
                ("a", prompt(&mut azar)),
                ("b", prompt(&mut azar)),
                ("c", prompt(&mut azar)),
            ],
            16,
        );
        let uno = serde_json::to_string(&analizar(&t, "x", None, None)).unwrap();
        let dos = serde_json::to_string(&analizar(&t, "x", None, None)).unwrap();
        assert_eq!(uno, dos);
        assert!(uno.contains("\"semilla\":20261121"));
    }
}
