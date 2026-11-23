// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Simulador grande (T0.8b): logica pura. Costo por bytes, N nodos en anillo, expertos en un
//! bloque (D5) y varios pedidos. No lee archivos.
//!
//! # Formulas
//!
//! * Bytes activos por token con `k` expertos usados de `E`:
//!   `sum_capas (atencion + router + fijo + k/E * expertos) + salida` (el embedding lee una fila:
//!   no cuenta).
//! * Generacion en un nodo: `tg = a + bytes_activos / BW`. Prefill por token:
//!   `pp = FLOPs_activos / FLOPS`, con `FLOPs_activos = 2 * parametros_activos`.
//! * Cada nodo se ajusta con UN dato (su tg128 y su pp512 de OLMoE con k = 8): `BW` y `FLOPS`.
//! * Anillo de `N` nodos: capas contiguas repartidas en proporcion a la RAM util de cada nodo;
//!   por token, `N` saltos de `RTT/2` (SUPUESTO) mas `hidden * 4 bytes / ancho_banda` por salto.
//!   Con `N = 1` no hay saltos.
//! * D5: la atencion, el router, los compartidos y la salida van en el nodo cabeza; los expertos
//!   en `m` nodos (la cabeza es uno de ellos y guarda `E/m`). Si algun experto elegido esta
//!   afuera, 1 RTT por capa (los remotos se consultan en paralelo). `P(remoto) = 1 - C(E/m, k) /
//!   C(E, k)` (hipergeometrica). El computo de expertos es optimista: reparto ideal entre `m`.
//! * T0.8d, desglose: ms/token = computo (`sum bytes_i / BW_i`) + red (`RTT/2` de los saltos y
//!   bytes por salto) + otros (el resto: la latencia fija `a`). Piso = bytes activos / BW de un
//!   nodo de referencia: lo que tardaria un solo nodo de esa BW leyendo lo mismo.
//! * T0.8d, colocacion: `PorRam` (la de T0.8b: capas en proporcion a la RAM util, en el orden
//!   dado) o `PorBw` (nodos por BW decreciente, cada uno lleno hasta su capacidad antes de pasar
//!   al siguiente; los nodos sin capas se sacan del anillo y no pagan salto).
//! * Varios pedidos `k` en el pipeline: intercalado = un pedido por etapa libre, periodo por
//!   token de cada pedido `max(latencia, k * etapa_mas_lenta)`; en lote = una pasada con los `k`
//!   tokens, computo `* t_lote(k)/t_lote(1)` y `k` veces los bytes por salto.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::Serialize;

use super::gguf::Costos;
use super::motor::{Dist, Estadistica, estadistica};

pub const META_TOK_S: f64 = 2.0;

/// Bytes activos por token con `k` expertos usados de `e`.
pub fn bytes_activos(c: &Costos, k: u32, e: u32) -> f64 {
    let f = f64::from(k) / f64::from(e);
    c.capas
        .iter()
        .map(|l| l.atencion.bytes + l.router.bytes + l.fijo.bytes + f * l.expertos.bytes)
        .sum::<f64>()
        + c.salida.bytes
}

/// Parametros activos por token.
pub fn params_activos(c: &Costos, k: u32, e: u32) -> f64 {
    let f = f64::from(k) / f64::from(e);
    c.capas
        .iter()
        .map(|l| l.atencion.params + l.router.params + l.fijo.params + f * l.expertos.params)
        .sum::<f64>()
        + c.salida.params
}

/// Bytes activos de una capa.
fn bytes_capa(c: &Costos, i: usize, k: u32, e: u32) -> f64 {
    let l = &c.capas[i];
    l.atencion.bytes
        + l.router.bytes
        + l.fijo.bytes
        + f64::from(k) / f64::from(e) * l.expertos.bytes
}

fn params_capa(c: &Costos, i: usize, k: u32, e: u32) -> f64 {
    let l = &c.capas[i];
    l.atencion.params
        + l.router.params
        + l.fijo.params
        + f64::from(k) / f64::from(e) * l.expertos.params
}

/// Bytes residentes de una capa (todos los expertos).
fn bytes_residentes(c: &Costos, i: usize) -> f64 {
    let l = &c.capas[i];
    l.atencion.bytes + l.router.bytes + l.fijo.bytes + l.expertos.bytes + l.otros.bytes
}

/// Fraccion del tiempo por bytes: `(expertos, atencion, router, salida)`; el resto son otros.
pub fn fracciones_predichas(c: &Costos, k: u32, e: u32) -> [f64; 4] {
    let f = f64::from(k) / f64::from(e);
    let total = bytes_activos(c, k, e);
    let suma = |g: fn(&super::gguf::CapaCosto) -> f64| c.capas.iter().map(g).sum::<f64>();
    [
        f * suma(|l| l.expertos.bytes) / total,
        suma(|l| l.atencion.bytes) / total,
        suma(|l| l.router.bytes) / total,
        c.salida.bytes / total,
    ]
}

#[derive(Debug, Clone, Serialize)]
pub struct NodoGrande {
    pub nombre: String,
    /// Bytes por ms que lee de memoria (ajustado con un dato, o supuesto).
    pub bw_bytes_ms: f64,
    /// FLOPs por ms (ajustado con un dato, o supuesto).
    pub flops_ms: f64,
    /// RAM util para el modelo y el KV, en bytes.
    pub ram_util_bytes: f64,
    /// "medido" (ajustado con un dato de T0.7/T0.4) o "supuesto".
    pub origen: String,
}

/// Nodo con GPU (SUPUESTO: tipo RTX 3060): `bw_gb_s` GB/s de memoria, `tflops` de prefill.
pub fn nodo_gpu(nombre: &str, ram_util_gb: f64, bw_gb_s: f64, tflops: f64) -> NodoGrande {
    NodoGrande {
        nombre: nombre.to_string(),
        // 1 GB/s = 1e6 bytes/ms; 1 TFLOPS = 1e9 FLOPs/ms.
        bw_bytes_ms: bw_gb_s * 1e6,
        flops_ms: tflops * 1e9,
        ram_util_bytes: ram_util_gb * 1e9,
        origen: "supuesto".to_string(),
    }
}

/// Ajusta `BW` y `FLOPS` de un nodo con su tg y su pp de OLMoE (k = `k`).
#[allow(clippy::too_many_arguments)]
pub fn ajustar_nodo(
    nombre: &str,
    c: &Costos,
    k: u32,
    e: u32,
    a_ms: f64,
    ms_tg: f64,
    ms_pp_token: f64,
    ram_util_bytes: f64,
) -> NodoGrande {
    NodoGrande {
        nombre: nombre.to_string(),
        bw_bytes_ms: bytes_activos(c, k, e) / (ms_tg - a_ms).max(1e-9),
        flops_ms: 2.0 * params_activos(c, k, e) / ms_pp_token,
        ram_util_bytes,
        origen: "medido".to_string(),
    }
}

/// tg de un nodo solo con `k` expertos: `a + bytes / BW`.
pub fn tg_ms(n: &NodoGrande, c: &Costos, k: u32, e: u32, a_ms: f64) -> f64 {
    a_ms + bytes_activos(c, k, e) / n.bw_bytes_ms
}

/// pp por token de un nodo solo.
pub fn pp_ms_token(n: &NodoGrande, c: &Costos, k: u32, e: u32) -> f64 {
    2.0 * params_activos(c, k, e) / n.flops_ms
}

/// Nodos de un anillo de `n`: principal, MELINA y el resto chicos.
pub fn mezcla(
    n: usize,
    principal: &NodoGrande,
    melina: &NodoGrande,
    chico: &NodoGrande,
) -> Vec<NodoGrande> {
    (0..n)
        .map(|i| match i {
            0 => principal.clone(),
            1 => melina.clone(),
            _ => {
                let mut c = chico.clone();
                c.nombre = format!("chico{}", i - 1);
                c
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct Carga {
    /// Tokens de contexto por pedido (para el KV).
    pub contexto: u32,
    pub pedidos: u32,
    /// Bytes de KV por token y por capa.
    pub kv_token_capa: f64,
}

/// Capas por nodo (contiguas, en proporcion a la RAM util). `Err` = no entra.
pub fn asignar(c: &Costos, nodos: &[NodoGrande], carga: &Carga) -> Result<Vec<u32>, String> {
    let l = c.capas.len();
    let kv_capa = carga.kv_token_capa * f64::from(carga.contexto) * f64::from(carga.pedidos);
    let total: f64 = (0..l)
        .map(|i| bytes_residentes(c, i) + kv_capa)
        .sum::<f64>()
        + c.salida.bytes
        + c.otros.bytes;
    let ram: f64 = nodos.iter().map(|n| n.ram_util_bytes).sum();
    if total > ram {
        return Err(format!(
            "no entra: hacen falta {:.1} GB y los {} nodos suman {:.1} GB",
            total / 1e9,
            nodos.len(),
            ram / 1e9
        ));
    }
    let mut reparto = vec![0u32; nodos.len()];
    let mut usado = vec![0.0f64; nodos.len()];
    let mut i = 0;
    for capa in 0..l {
        let b = bytes_residentes(c, capa) + kv_capa;
        // Pasa al siguiente nodo cuando este llego a su parte proporcional.
        while i + 1 < nodos.len() && usado[i] + b / 2.0 > nodos[i].ram_util_bytes * total / ram {
            i += 1;
        }
        reparto[i] += 1;
        usado[i] += b;
    }
    usado[nodos.len() - 1] += c.salida.bytes + c.otros.bytes;
    for (n, u) in nodos.iter().zip(&usado) {
        if *u > n.ram_util_bytes {
            return Err(format!(
                "no entra: el nodo {} necesitaria {:.1} GB y tiene {:.1} GB",
                n.nombre,
                u / 1e9,
                n.ram_util_bytes / 1e9
            ));
        }
    }
    Ok(reparto)
}

/// Como se reparten las capas entre los nodos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Colocacion {
    /// En proporcion a la RAM util, en el orden dado (T0.8b).
    PorRam,
    /// Los nodos de mayor BW primero, cada uno lleno hasta su capacidad.
    PorBw,
}

/// Anillo ya colocado: los nodos en el orden del recorrido y las capas de cada uno.
#[derive(Debug, Clone)]
pub struct Anillo {
    pub nodos: Vec<NodoGrande>,
    pub reparto: Vec<u32>,
}

/// Colocacion "por BW": ordena los nodos por BW decreciente (estable) y llena cada uno hasta su
/// RAM util con capas contiguas. La salida y los otros van al ultimo nodo con capas, o a uno
/// siguiente solo para ellos si ahi no caben. Los nodos que quedan sin nada se sacan del anillo.
pub fn asignar_por_bw(c: &Costos, nodos: &[NodoGrande], carga: &Carga) -> Result<Anillo, String> {
    let kv_capa = carga.kv_token_capa * f64::from(carga.contexto) * f64::from(carga.pedidos);
    let mut orden = nodos.to_vec();
    orden.sort_by(|a, b| b.bw_bytes_ms.total_cmp(&a.bw_bytes_ms));
    let mut reparto = vec![0u32; orden.len()];
    let mut usado = vec![0.0f64; orden.len()];
    let mut i = 0;
    for capa in 0..c.capas.len() {
        let b = bytes_residentes(c, capa) + kv_capa;
        while i < orden.len() && usado[i] + b > orden[i].ram_util_bytes {
            i += 1;
        }
        if i == orden.len() {
            let ram: f64 = orden.iter().map(|n| n.ram_util_bytes).sum();
            return Err(format!(
                "no entra: la capa {capa} no cabe en el espacio que queda de los {} nodos ({:.1} GB)",
                orden.len(),
                ram / 1e9
            ));
        }
        reparto[i] += 1;
        usado[i] += b;
    }
    let cola = c.salida.bytes + c.otros.bytes;
    let mut ultimo = i.min(orden.len() - 1);
    if usado[ultimo] + cola > orden[ultimo].ram_util_bytes {
        ultimo += 1;
        if ultimo == orden.len() || cola > orden[ultimo].ram_util_bytes {
            return Err("no entra: la salida no cabe despues de las capas".to_string());
        }
    }
    orden.truncate(ultimo + 1);
    reparto.truncate(ultimo + 1);
    Ok(Anillo {
        nodos: orden,
        reparto,
    })
}

/// Coloca el modelo en `nodos` con la colocacion pedida.
pub fn colocar(
    c: &Costos,
    nodos: &[NodoGrande],
    carga: &Carga,
    col: Colocacion,
) -> Result<Anillo, String> {
    match col {
        Colocacion::PorRam => asignar(c, nodos, carga).map(|reparto| Anillo {
            nodos: nodos.to_vec(),
            reparto,
        }),
        Colocacion::PorBw => asignar_por_bw(c, nodos, carga),
    }
}

/// Cantidad minima de nodos (de la `mezcla`) para que el modelo entre; `None` si pasa de `tope`.
pub fn nodos_minimos(
    c: &Costos,
    principal: &NodoGrande,
    melina: &NodoGrande,
    chico: &NodoGrande,
    carga: &Carga,
    tope: usize,
) -> Option<usize> {
    (1..=tope).find(|&n| asignar(c, &mezcla(n, principal, melina, chico), carga).is_ok())
}

/// Red del escenario grande.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct RedGrande {
    /// RTT despierto (mediana) en ms.
    pub rtt_ms: f64,
    /// Cociente p95 / mediana del RTT (de los pings medidos de T0.7): da la dispersion.
    pub dispersion_p95: f64,
    pub ancho_banda_mbps: f64,
}

impl RedGrande {
    fn dist_medio_rtt(&self) -> Dist {
        Dist::lognormal_de(self.rtt_ms / 2.0, self.rtt_ms / 2.0 * self.dispersion_p95)
    }

    pub fn ms_salto(&self, hidden: u32, tokens: u32) -> f64 {
        f64::from(hidden) * 4.0 * f64::from(tokens) * 8.0 / (self.ancho_banda_mbps * 1e3)
    }
}

/// Tiempos de computo del anillo (sin red).
pub struct Computo {
    /// `a_ms` mas el computo de los nodos.
    pub tg_ms: f64,
    pub pp_ms_token: f64,
    /// Bytes activos por token del anillo (todas las capas mas la salida).
    pub bytes_activos: f64,
    /// Piso: `bytes_activos / BW` del nodo de referencia (ver `con_piso`); 0 hasta que se fija.
    pub piso_ms: f64,
    /// Tiempo de computo de cada nodo en una pasada de generacion.
    pub etapas_tg: Vec<f64>,
}

pub fn computo_anillo(
    c: &Costos,
    nodos: &[NodoGrande],
    reparto: &[u32],
    k: u32,
    e: u32,
    a_ms: f64,
) -> Computo {
    let (mut tg, mut pp) = (a_ms, 0.0);
    let mut bytes_total = 0.0;
    let mut etapas = Vec::new();
    let mut capa = 0usize;
    for (idx, (n, &cant)) in nodos.iter().zip(reparto).enumerate() {
        let (mut b, mut p) = (0.0, 0.0);
        for _ in 0..cant {
            b += bytes_capa(c, capa, k, e);
            p += params_capa(c, capa, k, e);
            capa += 1;
        }
        if idx + 1 == nodos.len() {
            b += c.salida.bytes;
            p += c.salida.params;
        }
        bytes_total += b;
        let t = b / n.bw_bytes_ms;
        etapas.push(t);
        tg += t;
        pp += 2.0 * p / n.flops_ms;
    }
    Computo {
        tg_ms: tg,
        pp_ms_token: pp,
        bytes_activos: bytes_total,
        piso_ms: 0.0,
        etapas_tg: etapas,
    }
}

impl Computo {
    /// Fija el piso con la BW (bytes/ms) del nodo de referencia.
    pub fn con_piso(mut self, bw_ref_bytes_ms: f64) -> Self {
        self.piso_ms = self.bytes_activos / bw_ref_bytes_ms;
        self
    }
}

/// Saltos por pasada de un anillo de `n` nodos (los que tienen capas).
pub fn saltos_anillo(reparto: &[u32]) -> u32 {
    // El ultimo nodo lleva la salida aunque no tenga capas.
    let n = reparto.len();
    let activos = reparto
        .iter()
        .enumerate()
        .filter(|(i, x)| **x > 0 || i + 1 == n)
        .count() as u32;
    if activos <= 1 { 0 } else { activos }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Consulta {
    pub prompt: u32,
    pub respuesta: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultadoAnillo {
    pub ms_por_token: Estadistica,
    pub tok_s_p50: f64,
    pub tok_s_p95: f64,
    pub prefill_ms: f64,
    pub consulta_ms: f64,
    pub margen_p50_tok_s: f64,
    pub margen_p95_tok_s: f64,
    pub saltos: u32,
    /// Desglose del ms/token medio: computo de los nodos (`sum bytes_i / BW_i`), RTT/2 de los
    /// saltos, bytes de los saltos y otros (lo que queda: la latencia fija `a`).
    pub computo_ms: f64,
    pub rtt_ms: f64,
    pub bytes_ms: f64,
    pub otros_ms: f64,
    /// Piso: bytes activos / BW del nodo de referencia (0 si no se fijo con `con_piso`).
    pub piso_ms: f64,
}

fn por_s(ms: f64) -> f64 {
    if ms > 0.0 { 1000.0 / ms } else { 0.0 }
}

/// Monte Carlo del anillo: cada corrida es una respuesta entera; se informa el ms/token medio.
pub fn simular_anillo(
    comp: &Computo,
    saltos: u32,
    hidden: u32,
    red: &RedGrande,
    consulta: &Consulta,
    corridas: u32,
    semilla: u64,
) -> ResultadoAnillo {
    let mut rng = StdRng::seed_from_u64(semilla);
    let medio = red.dist_medio_rtt();
    let fijo = comp.tg_ms + f64::from(saltos) * red.ms_salto(hidden, 1);
    let mut por_token = Vec::new();
    for _ in 0..corridas {
        let mut total = 0.0;
        for _ in 0..consulta.respuesta {
            total += fijo + (0..saltos).map(|_| medio.muestra(&mut rng)).sum::<f64>();
        }
        por_token.push(total / f64::from(consulta.respuesta.max(1)));
    }
    let ms = estadistica(&por_token);
    // Prefill sin pipeline (como el RPC): el prompt entero pasa por cada nodo y por cada salto.
    let prefill = comp.pp_ms_token * f64::from(consulta.prompt)
        + f64::from(saltos) * (red.rtt_ms / 2.0 + red.ms_salto(hidden, consulta.prompt));
    let consulta_ms = prefill + ms.media * f64::from(consulta.respuesta);
    let computo_ms: f64 = comp.etapas_tg.iter().sum();
    let rtt_ms = ms.media - fijo;
    let bytes_ms = f64::from(saltos) * red.ms_salto(hidden, 1);
    let otros = ms.media - computo_ms - rtt_ms - bytes_ms;
    ResultadoAnillo {
        ms_por_token: ms,
        tok_s_p50: por_s(ms.p50),
        tok_s_p95: por_s(ms.p95),
        prefill_ms: prefill,
        consulta_ms,
        margen_p50_tok_s: por_s(ms.p50) - META_TOK_S,
        margen_p95_tok_s: por_s(ms.p95) - META_TOK_S,
        saltos,
        computo_ms,
        rtt_ms,
        bytes_ms,
        otros_ms: if otros.abs() < 1e-9 { 0.0 } else { otros },
        piso_ms: comp.piso_ms,
    }
}

// ---------------------------------------------------------------- D5: expertos en un bloque

/// `P(los k elegidos caen todos en los `s` expertos de la cabeza)`, hipergeometrica.
pub fn p_todos_locales(e: u32, s: u32, k: u32) -> f64 {
    if k > s {
        return 0.0;
    }
    (0..k)
        .map(|i| f64::from(s - i) / f64::from(e - i))
        .product()
}

/// `P(remoto)` con `m` nodos de expertos (la cabeza guarda `ceil(E/m)`).
pub fn p_remoto_hipergeometrica(e: u32, m: u32, k: u32) -> f64 {
    if m <= 1 {
        return 0.0;
    }
    1.0 - p_todos_locales(e, e.div_ceil(m), k)
}

/// ms/token de D5 (determinista, RTT mediano): cabeza + expertos en paralelo + RTT por capa
/// si algun elegido es remoto.
#[allow(clippy::too_many_arguments)]
pub fn tg_d5_ms(
    c: &Costos,
    cabeza: &NodoGrande,
    k: u32,
    e: u32,
    m: u32,
    p_remoto: f64,
    hidden: u32,
    red: &RedGrande,
    a_ms: f64,
) -> f64 {
    let f = f64::from(k) / f64::from(e);
    let fijo_cabeza: f64 = c
        .capas
        .iter()
        .map(|l| l.atencion.bytes + l.router.bytes + l.fijo.bytes)
        .sum::<f64>()
        + c.salida.bytes;
    let expertos: f64 = c.capas.iter().map(|l| f * l.expertos.bytes).sum();
    // Con prob. (1-p) todo es local (un solo nodo lee los k); con prob. p se reparte en m.
    let t_expertos =
        expertos / cabeza.bw_bytes_ms * ((1.0 - p_remoto) + p_remoto / f64::from(m.max(1)));
    let viaje = red.rtt_ms + 2.0 * red.ms_salto(hidden, 1);
    a_ms + fijo_cabeza / cabeza.bw_bytes_ms + t_expertos + c.capas.len() as f64 * p_remoto * viaje
}

/// Nodos de expertos que hacen falta con `ram_util` por nodo (todos iguales): la cabeza guarda
/// atencion, router, compartidos, salida y KV de todas las capas ademas de `E/m` de expertos.
pub fn m_minimo(c: &Costos, ram_util: f64, carga: &Carga, tope: u32) -> Option<u32> {
    let kv = carga.kv_token_capa
        * f64::from(carga.contexto)
        * f64::from(carga.pedidos)
        * c.capas.len() as f64;
    let fijo: f64 = c
        .capas
        .iter()
        .map(|l| l.atencion.bytes + l.router.bytes + l.fijo.bytes + l.otros.bytes)
        .sum::<f64>()
        + c.salida.bytes
        + c.otros.bytes
        + kv;
    let expertos: f64 = c.capas.iter().map(|l| l.expertos.bytes).sum();
    (1..=tope).find(|&m| fijo + expertos / f64::from(m) <= ram_util)
}

/// D5 sobre una lista de nodos: la cabeza es el nodo 0 (atencion, router, compartidos, salida y
/// KV) y los expertos se reparten en proporcion a la RAM libre. Devuelve la fraccion de los
/// expertos que guarda la cabeza.
pub fn asignar_d5(c: &Costos, nodos: &[NodoGrande], carga: &Carga) -> Result<f64, String> {
    let kv = carga.kv_token_capa
        * f64::from(carga.contexto)
        * f64::from(carga.pedidos)
        * c.capas.len() as f64;
    let fijo: f64 = c
        .capas
        .iter()
        .map(|l| l.atencion.bytes + l.router.bytes + l.fijo.bytes + l.otros.bytes)
        .sum::<f64>()
        + c.salida.bytes
        + c.otros.bytes
        + kv;
    let expertos: f64 = c.capas.iter().map(|l| l.expertos.bytes).sum();
    if fijo > nodos[0].ram_util_bytes {
        return Err(format!(
            "la cabeza no cabe: necesita {:.1} GB fuera de los expertos y tiene {:.1} GB",
            fijo / 1e9,
            nodos[0].ram_util_bytes / 1e9
        ));
    }
    let libre: Vec<f64> = nodos
        .iter()
        .enumerate()
        .map(|(i, n)| n.ram_util_bytes - if i == 0 { fijo } else { 0.0 })
        .collect();
    let suma: f64 = libre.iter().sum();
    if suma < expertos {
        return Err(format!(
            "no entra: expertos {:.1} GB y RAM libre {:.1} GB",
            expertos / 1e9,
            suma / 1e9
        ));
    }
    Ok(libre[0] / suma)
}

/// Menor `n` (de la `mezcla`) para D5 y la fraccion de expertos de la cabeza.
pub fn nodos_minimos_d5(
    c: &Costos,
    principal: &NodoGrande,
    melina: &NodoGrande,
    chico: &NodoGrande,
    carga: &Carga,
    tope: usize,
) -> Option<(usize, f64)> {
    (1..=tope).find_map(|n| {
        asignar_d5(c, &mezcla(n, principal, melina, chico), carga)
            .ok()
            .map(|s| (n, s))
    })
}

// ---------------------------------------------------------------- varios pedidos

/// Interpola el cociente `t_lote(b)/t_lote(1)` de una lista `(b, ms)` ordenada.
pub fn razon_lote(puntos: &[(u32, f64)], b: u32) -> Option<f64> {
    let base = puntos.iter().find(|p| p.0 == 1)?.1;
    if let Some(p) = puntos.iter().find(|p| p.0 == b) {
        return Some(p.1 / base);
    }
    let sup = puntos.iter().find(|p| p.0 > b)?;
    let inf = puntos.iter().rev().find(|p| p.0 < b)?;
    let t = f64::from(b - inf.0) / f64::from(sup.0 - inf.0);
    Some((inf.1 + t * (sup.1 - inf.1)) / base)
}

/// Varios pedidos en el anillo, intercalados o en lote.
#[allow(clippy::too_many_arguments)]
pub fn simular_pedidos(
    comp: &Computo,
    saltos: u32,
    hidden: u32,
    red: &RedGrande,
    k: u32,
    en_lote: bool,
    razon: f64,
    respuesta: u32,
    corridas: u32,
    semilla: u64,
) -> (f64, Estadistica) {
    let mut rng = StdRng::seed_from_u64(semilla);
    let medio = red.dist_medio_rtt();
    let kf = f64::from(k);
    let (computo, bytes_k) = if en_lote {
        (comp.tg_ms * razon, k)
    } else {
        (comp.tg_ms, 1)
    };
    let salto = red.ms_salto(hidden, bytes_k);
    // Etapa mas lenta: computo de un nodo (en lote, con el cociente) o el enlace ocupado.
    let etapa =
        comp.etapas_tg.iter().copied().fold(0.0, f64::max) * if en_lote { razon } else { 1.0 };
    let etapa = etapa.max(red.ms_salto(hidden, bytes_k));
    let mut muestras = Vec::new();
    for _ in 0..corridas {
        let mut total = 0.0;
        for _ in 0..respuesta {
            let latencia = computo
                + f64::from(saltos) * salto
                + (0..saltos).map(|_| medio.muestra(&mut rng)).sum::<f64>();
            total += if en_lote {
                latencia
            } else {
                latencia.max(kf * etapa)
            };
        }
        muestras.push(total / f64::from(respuesta.max(1)));
    }
    let ms = estadistica(&muestras);
    (kf * por_s(ms.media), ms)
}

/// Cuantos pedidos entran segun la RAM libre despues de los pesos.
pub fn pedidos_que_entran(c: &Costos, nodos: &[NodoGrande], kv_pedido: f64) -> u32 {
    let pesos: f64 = (0..c.capas.len())
        .map(|i| bytes_residentes(c, i))
        .sum::<f64>()
        + c.salida.bytes
        + c.otros.bytes;
    let ram: f64 = nodos.iter().map(|n| n.ram_util_bytes).sum();
    if kv_pedido <= 0.0 || ram <= pesos {
        return 0;
    }
    ((ram - pesos) / kv_pedido).floor() as u32
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::simulador::gguf::{CapaCosto, Parte};

    fn p(x: f64) -> Parte {
        Parte {
            params: x,
            bytes: x,
        }
    }

    pub(crate) fn costos_chico() -> Costos {
        let capa = CapaCosto {
            atencion: p(10.0),
            router: p(2.0),
            fijo: p(0.0),
            expertos: p(80.0),
            otros: p(0.0),
        };
        Costos {
            capas: vec![capa; 4],
            salida: p(20.0),
            embedding: p(20.0),
            otros: p(0.0),
        }
    }

    fn nodo(nombre: &str, bw: f64, ram: f64) -> NodoGrande {
        NodoGrande {
            nombre: nombre.into(),
            bw_bytes_ms: bw,
            flops_ms: 1000.0,
            ram_util_bytes: ram,
            origen: "supuesto".into(),
        }
    }

    fn red0() -> RedGrande {
        RedGrande {
            rtt_ms: 10.0,
            dispersion_p95: 1.0,
            ancho_banda_mbps: f64::INFINITY,
        }
    }

    const CONS: Consulta = Consulta {
        prompt: 10,
        respuesta: 8,
    };

    #[test]
    fn bytes_activos_a_mano_y_el_ajuste_del_nodo_lo_reproduce() {
        let c = costos_chico();
        // por capa 10 + 2 + 2/8*80 = 32; x4 = 128; + salida 20 = 148.
        assert!((bytes_activos(&c, 2, 8) - 148.0).abs() < 1e-9);
        let n = ajustar_nodo("x", &c, 2, 8, 0.0, 74.0, 1.0, 1e9);
        assert!((tg_ms(&n, &c, 2, 8, 0.0) - 74.0).abs() < 1e-9);
        // con k = 8 se lee todo el modelo activo: 4*(10+2+80)+20 = 388
        assert!((tg_ms(&n, &c, 8, 8, 0.0) - 194.0).abs() < 1e-9);
        let f = fracciones_predichas(&c, 2, 8);
        assert!((f[0] - 80.0 / 148.0).abs() < 1e-9);
        assert!((f[3] - 20.0 / 148.0).abs() < 1e-9);
    }

    #[test]
    fn hipergeometrica_contra_conteo_exacto() {
        // E = 8, cabeza con s = 4 (m = 2), k = 3: cuenta de subconjuntos.
        let (e, s, k) = (8u32, 4u32, 3usize);
        let (mut dentro, mut total) = (0u32, 0u32);
        for mask in 0u32..(1 << e) {
            if mask.count_ones() as usize != k {
                continue;
            }
            total += 1;
            if mask >> s == 0 {
                dentro += 1;
            }
        }
        let exacto = f64::from(dentro) / f64::from(total);
        assert!((p_todos_locales(e, s, k as u32) - exacto).abs() < 1e-12);
        assert!((p_remoto_hipergeometrica(e, 2, k as u32) - (1.0 - exacto)).abs() < 1e-12);
        assert_eq!(p_remoto_hipergeometrica(e, 1, 3), 0.0);
        assert_eq!(p_todos_locales(8, 2, 3), 0.0);
    }

    #[test]
    fn m_igual_a_1_no_tiene_viajes_ni_efecto_de_expertos() {
        let c = costos_chico();
        let n = nodo("a", 10.0, 1e9);
        let mut red = red0();
        red.rtt_ms = 1000.0;
        let d5 = tg_d5_ms(
            &c,
            &n,
            2,
            8,
            1,
            p_remoto_hipergeometrica(8, 1, 2),
            8,
            &red,
            0.0,
        );
        assert!((d5 - bytes_activos(&c, 2, 8) / 10.0).abs() < 1e-9);
    }

    #[test]
    fn un_nodo_no_tiene_saltos_y_n_nodos_pagan_n_medios_rtt() {
        let c = costos_chico();
        let nodos = vec![
            nodo("a", 10.0, 1e9),
            nodo("b", 10.0, 1e9),
            nodo("c", 10.0, 1e9),
        ];
        let carga = Carga {
            contexto: 0,
            pedidos: 1,
            kv_token_capa: 0.0,
        };
        let r = asignar(&c, &nodos, &carga).unwrap();
        assert_eq!(r.iter().sum::<u32>(), 4);
        let comp = computo_anillo(&c, &nodos, &r, 2, 8, 0.0);
        let uno = simular_anillo(&comp, 0, 8, &red0(), &CONS, 3, 1);
        assert!((uno.ms_por_token.p50 - comp.tg_ms).abs() < 1e-9);
        let tres = simular_anillo(&comp, saltos_anillo(&r), 8, &red0(), &CONS, 3, 1);
        // RTT constante (dispersion 1): 3 saltos de RTT/2.
        assert!((tres.ms_por_token.p50 - comp.tg_ms - 3.0 * 5.0).abs() < 1e-6);
    }

    #[test]
    fn no_entra_y_nodos_minimos() {
        let c = costos_chico(); // residentes: 4*92 + 20 = 388
        let carga = Carga {
            contexto: 0,
            pedidos: 1,
            kv_token_capa: 0.0,
        };
        let (a, b, ch) = (
            nodo("p", 1.0, 100.0),
            nodo("m", 1.0, 100.0),
            nodo("c", 1.0, 100.0),
        );
        assert!(
            asignar(&c, std::slice::from_ref(&a), &carga)
                .unwrap_err()
                .contains("no entra")
        );
        assert_eq!(nodos_minimos(&c, &a, &b, &ch, &carga, 10), Some(5));
        assert_eq!(nodos_minimos(&c, &a, &b, &ch, &carga, 3), None);
    }

    #[test]
    fn un_pedido_en_lote_o_intercalado_es_lo_mismo_que_uno_solo() {
        let c = costos_chico();
        let nodos = vec![nodo("a", 10.0, 1e9), nodo("b", 10.0, 1e9)];
        let carga = Carga {
            contexto: 0,
            pedidos: 1,
            kv_token_capa: 0.0,
        };
        let r = asignar(&c, &nodos, &carga).unwrap();
        let comp = computo_anillo(&c, &nodos, &r, 2, 8, 0.0);
        let s = saltos_anillo(&r);
        let solo = simular_anillo(&comp, s, 8, &red0(), &CONS, 3, 1)
            .ms_por_token
            .media;
        for lote in [false, true] {
            let (_, ms) = simular_pedidos(&comp, s, 8, &red0(), 1, lote, 1.0, 8, 3, 1);
            assert!((ms.media - solo).abs() < 1e-9);
        }
    }

    #[test]
    fn razon_de_lote_interpola() {
        let pts = [(1, 50.0), (2, 70.0), (4, 110.0), (8, 190.0)];
        assert!((razon_lote(&pts, 4).unwrap() - 2.2).abs() < 1e-12);
        assert!((razon_lote(&pts, 3).unwrap() - 1.8).abs() < 1e-12);
        assert!(razon_lote(&pts, 16).is_none());
    }

    #[test]
    fn misma_semilla_mismo_resultado() {
        let c = costos_chico();
        let nodos = vec![nodo("a", 10.0, 1e9), nodo("b", 10.0, 1e9)];
        let carga = Carga {
            contexto: 0,
            pedidos: 1,
            kv_token_capa: 0.0,
        };
        let r = asignar(&c, &nodos, &carga).unwrap();
        let comp = computo_anillo(&c, &nodos, &r, 2, 8, 0.0);
        let mut red = red0();
        red.dispersion_p95 = 2.0;
        let a = simular_anillo(&comp, 2, 8, &red, &CONS, 20, 5);
        let b = simular_anillo(&comp, 2, 8, &red, &CONS, 20, 5);
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }

    fn carga0() -> Carga {
        Carga {
            contexto: 0,
            pedidos: 1,
            kv_token_capa: 0.0,
        }
    }

    #[test]
    fn por_bw_llena_primero_el_nodo_rapido_y_saca_del_anillo_los_que_quedan_vacios() {
        let c = costos_chico(); // 4 capas de 92 y salida de 20
        let nodos = vec![
            nodo("lento", 1.0, 210.0),
            nodo("rapido", 10.0, 210.0),
            nodo("medio", 5.0, 210.0),
        ];
        let a = asignar_por_bw(&c, &nodos, &carga0()).unwrap();
        let nombres: Vec<&str> = a.nodos.iter().map(|n| n.nombre.as_str()).collect();
        assert_eq!(nombres, ["rapido", "medio"]);
        assert_eq!(a.reparto, [2, 2]);
        // Por RAM las capas se reparten entre los tres: un salto mas.
        let ram = colocar(&c, &nodos, &carga0(), Colocacion::PorRam).unwrap();
        assert_eq!(ram.nodos.len(), 3);
        assert!(saltos_anillo(&a.reparto) < saltos_anillo(&ram.reparto));
        let ya = colocar(&c, &nodos, &carga0(), Colocacion::PorBw).unwrap();
        assert_eq!(ya.reparto, a.reparto);
    }

    #[test]
    fn por_bw_manda_la_salida_a_un_nodo_aparte_si_no_cabe_y_dice_cuando_no_entra() {
        let c = costos_chico();
        // Dos nodos de 184 aguantan las 4 capas pero no la salida: va a un tercero sin capas.
        let tres = vec![
            nodo("a", 3.0, 184.0),
            nodo("b", 2.0, 184.0),
            nodo("c", 1.0, 30.0),
        ];
        let a = asignar_por_bw(&c, &tres, &carga0()).unwrap();
        assert_eq!(a.reparto, [2, 2, 0]);
        assert_eq!(saltos_anillo(&a.reparto), 3);
        let dos = &tres[..2];
        assert!(
            asignar_por_bw(&c, dos, &carga0())
                .unwrap_err()
                .contains("no entra")
        );
        // Una capa que no cabe en ningun nodo.
        let chicos = vec![nodo("x", 1.0, 50.0), nodo("y", 1.0, 50.0)];
        assert!(asignar_por_bw(&c, &chicos, &carga0()).is_err());
    }

    #[test]
    fn el_nodo_gpu_convierte_unidades_y_la_colocacion_por_bw_lo_pone_primero() {
        let g = nodo_gpu("gpu", 11.0, 360.0, 12.0);
        assert!((g.bw_bytes_ms - 360e6).abs() < 1e-3);
        assert!((g.flops_ms - 12e9).abs() < 1e-3);
        assert!((g.ram_util_bytes - 11e9).abs() < 1e-3);
        assert_eq!(g.origen, "supuesto");
        let c = costos_chico();
        let mut gpu = g;
        gpu.ram_util_bytes = 210.0;
        let nodos = vec![nodo("cpu", 1.0, 210.0), gpu];
        let a = asignar_por_bw(&c, &nodos, &carga0()).unwrap();
        assert_eq!(a.nodos[0].nombre, "gpu");
    }

    #[test]
    fn el_desglose_suma_el_total_el_piso_es_bytes_sobre_bw_y_otros_es_la_latencia_fija() {
        let c = costos_chico();
        let nodos = vec![nodo("a", 10.0, 1e9), nodo("b", 5.0, 1e9)];
        let r = asignar(&c, &nodos, &carga0()).unwrap();
        let comp = computo_anillo(&c, &nodos, &r, 2, 8, 3.0).con_piso(10.0);
        let mut red = red0();
        red.dispersion_p95 = 2.0;
        red.ancho_banda_mbps = 1.0;
        let res = simular_anillo(&comp, saltos_anillo(&r), 8, &red, &CONS, 50, 7);
        let suma = res.computo_ms + res.rtt_ms + res.bytes_ms + res.otros_ms;
        assert!((suma - res.ms_por_token.media).abs() < 1e-6);
        assert!((res.otros_ms - 3.0).abs() < 1e-6);
        assert!((res.piso_ms - bytes_activos(&c, 2, 8) / 10.0).abs() < 1e-9);
        assert!((comp.bytes_activos - bytes_activos(&c, 2, 8)).abs() < 1e-9);
        // El nodo lento (BW 5) hace que el computo supere al piso de la BW de referencia (10).
        assert!(res.computo_ms > res.piso_ms);
    }
}
