// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Motor del simulador de dos nodos (T0.8): logica pura, sin leer archivos.
//!
//! # Formulas
//!
//! Unidades: el modelo tiene `capas + 1` unidades (la salida cuenta como una mas, igual que la
//! formula v3 de T0.7: 16 capas + salida = 17). Un bloque de `n` capas pesa
//! `frac = n / (capas + 1)`; el ultimo bloque suma 1 (lleva la salida).
//!
//! Saltos de red por pasada: se recorre el anillo `origen -> bloque 1 -> ... -> bloque k -> origen`
//! y cada cambio de nodo es un salto. Un reparto local tiene 0 saltos.
//!
//! * Bytes por salto: `n_embd * bytes_por_valor * tokens_de_la_pasada`; tiempo del salto
//!   `bytes * 8 / (ancho_banda_mbps * 1e3)` ms.
//! * Generacion, una pasada de `b` tokens en lote:
//!   `t = sum_bloques frac * t_nodo(b) + viajes * RTT + saltos * ms_salto(b)`, con
//!   `t_nodo(1) = ms_token_tg` y `t_nodo(b>1) = t_lote(b)`. Sin adivinar `b = 1`.
//! * Adivinar tokens: cada pasada verifica `b = D + 1` tokens y acepta `tokens_por_pasada` en
//!   promedio; las pasadas son `ceil(respuesta / tokens_por_pasada)`.
//! * Prefill sin pipeline (RPC): por cada trozo de `ubatch` tokens, cada bloque procesa el trozo
//!   entero y recien despues pasa al siguiente:
//!   `t = sum_bloques frac * ms_token_pp * n + viajes * RTT + saltos * ms_salto(n)`.
//! * Prefill en pipeline por trozos de `u` tokens: etapas = computo de cada bloque y cada salto
//!   (el enlace es otro recurso); el trozo `k` entra a una etapa cuando el trozo `k-1` la libero
//!   y el `k` termino la anterior. Con trozos iguales es `llenado + (n_trozos - 1) * etapa mas
//!   lenta`; la spec lo escribe `llenado + n_trozos * etapa`, que con un solo trozo no daria el
//!   tiempo sin pipeline (el test lo exige), asi que se usa la forma estandar. Los `viajes * RTT`
//!   se pagan una sola vez (el anillo se recorre en continuo).
//! * Retorno (T0.8j): el RPC devuelve al cliente los logits de cada token (`bytes_retorno_por_token`,
//!   n_vocab x 4 si el logit es f32). Suma `bytes * tokens * 8 / (ancho_banda_mbps * 1e3)` ms a
//!   cada pasada de generacion (`tokens` = tokens de la pasada: 1 sin adivinar) y una sola vez al
//!   prefill (solo vuelve el ultimo logit). Solo con red; con 0 bytes no cambia nada.
//! * RTT por viaje: despierto (lista o lognormal) o dormido (despertar). Sin latido, cada viaje
//!   paga el despertar con probabilidad `p_despertar`, y el primer viaje de la consulta tambien
//!   si hubo una pausa (`pausa_s > 0`). Con latido nada de eso ocurre. Las rafagas son un
//!   proceso de Poisson en tiempo simulado: durante `muestras_ms.len()` viajes seguidos el RTT
//!   es el de la rafaga observada.
//! * Percentiles: valor ordenado en la posicion `round(q * (n - 1))`, como en T0.7.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use rand_distr::{Distribution, LogNormal};
use serde::{Deserialize, Serialize};

/// Un nodo: tiempos para el modelo completo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nodo {
    pub nombre: String,
    /// ms para generar un token (modelo completo).
    pub ms_token_tg: f64,
    /// ms por token en prefill por lotes (`1000 / pp512`).
    pub ms_token_pp: f64,
    /// Puntos `(b, ms de la pasada completa)` de verificar un lote de `b` tokens.
    #[serde(default)]
    pub t_lote: Option<Vec<(u32, f64)>>,
}

impl Nodo {
    /// ms de una pasada de generacion con `b` tokens en lote (modelo completo).
    pub fn ms_lote(&self, b: u32) -> Result<f64, String> {
        if b <= 1 {
            return Ok(self.ms_token_tg);
        }
        let puntos = self
            .t_lote
            .as_ref()
            .filter(|p| p.len() >= 2)
            .ok_or_else(|| format!("el nodo {} no tiene t_lote para b = {b}", self.nombre))?;
        let mut p = puntos.clone();
        p.sort_by_key(|x| x.0);
        if let Some(exacto) = p.iter().find(|x| x.0 == b) {
            return Ok(exacto.1);
        }
        // shortcut: interpolacion lineal entre puntos y extrapolacion con la ultima pendiente;
        // mejorar si se miden lotes mayores que el ultimo punto.
        let (a, c) = match p.iter().position(|x| x.0 > b) {
            Some(0) => (p[0], p[1]),
            Some(i) => (p[i - 1], p[i]),
            None => (p[p.len() - 2], p[p.len() - 1]),
        };
        let pendiente = (c.1 - a.1) / f64::from(c.0 - a.0);
        Ok((a.1 + pendiente * (f64::from(b) - f64::from(a.0))).max(0.0))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeloSim {
    pub capas: u32,
    pub n_embd: u32,
    /// 4 = f32.
    pub bytes_por_valor: u32,
}

/// Bloque de capas `desde..=hasta` (base 0) en un nodo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bloque {
    pub nodo: String,
    pub desde: u32,
    pub hasta: u32,
}

/// Reparto en lista ordenada de bloques (un reparto local es un bloque con todas las capas).
/// `origen` es el nodo que inicia y recibe el resultado (por defecto el del primer bloque).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reparto {
    pub origen: Option<String>,
    pub bloques: Vec<Bloque>,
}

/// Distribucion del RTT en ms.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Dist {
    Constante(f64),
    Lista(Vec<f64>),
    LogNormal { mu: f64, sigma: f64 },
}

/// z del percentil 95 de la normal estandar.
const Z95: f64 = 1.644_853_626_951_472_7;

impl Dist {
    /// Lognormal con la mediana y el p95 dados.
    pub fn lognormal_de(mediana: f64, p95: f64) -> Dist {
        let mu = mediana.max(1e-9).ln();
        let sigma = ((p95.max(mediana).max(1e-9).ln() - mu) / Z95).max(0.0);
        Dist::LogNormal { mu, sigma }
    }

    pub fn muestra(&self, rng: &mut StdRng) -> f64 {
        match self {
            Dist::Constante(c) => *c,
            Dist::Lista(l) if l.is_empty() => 0.0,
            Dist::Lista(l) => l[rng.random_range(0..l.len())],
            Dist::LogNormal { mu, sigma } => {
                LogNormal::new(*mu, *sigma).map_or_else(|_| mu.exp(), |d| d.sample(rng))
            }
        }
    }

    fn escalada(&self, k: f64) -> Dist {
        match self {
            Dist::Constante(c) => Dist::Constante(c * k),
            Dist::Lista(l) => Dist::Lista(l.iter().map(|x| x * k).collect()),
            Dist::LogNormal { mu, sigma } => Dist::LogNormal {
                mu: mu + k.max(1e-9).ln(),
                sigma: *sigma,
            },
        }
    }
}

/// Rafagas de RTT alto: Poisson de tasa `tasa_por_s`; cada una repite `muestras_ms`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rafagas {
    pub tasa_por_s: f64,
    pub muestras_ms: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Red {
    /// Viajes (RTT) que paga cada pasada completa.
    pub viajes_por_token: f64,
    pub ancho_banda_mbps: f64,
    /// Bytes que vuelven al origen por token (logits); 0 = no se modela.
    pub bytes_retorno_por_token: f64,
    pub despierto: Dist,
    pub dormido: Dist,
    /// Probabilidad de que un viaje pague el despertar (sin latido).
    pub p_despertar: f64,
    pub latido_ms: Option<f64>,
    pub pausa_s: f64,
    pub rafagas: Option<Rafagas>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Prefill {
    SinPipeline,
    Pipeline { trozo: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Adivinar {
    /// Tokens adivinados por pasada (se verifican `d + 1`).
    pub d: u32,
    pub tokens_por_pasada: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Consulta {
    pub prompt: u32,
    pub respuesta: u32,
    /// Tokens por pasada de prefill en RPC (`n_ubatch` de llama.cpp).
    pub ubatch: u32,
}

#[derive(Debug, Clone)]
pub struct Escenario {
    pub nodos: Vec<Nodo>,
    pub modelo: ModeloSim,
    pub reparto: Reparto,
    pub red: Red,
    pub prefill: Prefill,
    pub adivinar: Option<Adivinar>,
    pub consulta: Consulta,
}

/// Etapa de un pipeline: computo de un bloque o un salto de red.
enum Etapa {
    Computo { nodo: usize, frac: f64 },
    Salto,
}

/// Resultado de una corrida (una consulta).
#[derive(Debug, Clone, PartialEq)]
pub struct Corrida {
    pub prefill_ms: f64,
    pub generacion_ms: f64,
    pub consulta_ms: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Estadistica {
    pub media: f64,
    pub p50: f64,
    pub p95: f64,
}

/// Valor ordenado en la posicion `round(q * (n - 1))`.
pub fn percentil(ordenados: &[f64], q: f64) -> f64 {
    if ordenados.is_empty() {
        return 0.0;
    }
    let i = (q * (ordenados.len() - 1) as f64).round() as usize;
    ordenados[i.min(ordenados.len() - 1)]
}

pub fn estadistica(valores: &[f64]) -> Estadistica {
    let mut v = valores.to_vec();
    v.sort_by(f64::total_cmp);
    let media = if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    };
    Estadistica {
        media,
        p50: percentil(&v, 0.5),
        p95: percentil(&v, 0.95),
    }
}

/// Resumen de Monte Carlo de un escenario.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resumen {
    pub corridas: u32,
    pub ms_por_token: Estadistica,
    pub prefill_ms: Estadistica,
    pub consulta_ms: Estadistica,
    pub tok_s_p50: f64,
    pub tok_s_p95: f64,
    pub viajes_por_pasada: f64,
    pub pasadas_generacion: u32,
    pub texto_por_viaje: Option<f64>,
}

/// Estado de la red durante una consulta.
struct Sesion<'a> {
    red: &'a Red,
    rng: &'a mut StdRng,
    despierto: Dist,
    /// Reloj simulado (ms).
    t_ms: f64,
    ultimo_viaje_ms: f64,
    rafaga: Option<usize>,
    dormido_pendiente: bool,
}

impl Sesion<'_> {
    fn gastar(&mut self, ms: f64) {
        self.t_ms += ms;
    }

    /// RTT de un viaje; avanza el reloj.
    fn viaje(&mut self) -> f64 {
        let ms = self.muestra_viaje();
        self.t_ms += ms;
        ms
    }

    fn muestra_viaje(&mut self) -> f64 {
        if let Some(r) = &self.red.rafagas {
            if self.rafaga.is_none() && !r.muestras_ms.is_empty() {
                let dt = (self.t_ms - self.ultimo_viaje_ms).max(0.0);
                let p = 1.0 - (-r.tasa_por_s * dt / 1000.0).exp();
                if self.rng.random::<f64>() < p {
                    self.rafaga = Some(0);
                }
            }
            if let Some(i) = self.rafaga {
                self.rafaga = (i + 1 < r.muestras_ms.len()).then_some(i + 1);
                self.ultimo_viaje_ms = self.t_ms;
                return r.muestras_ms[i];
            }
        }
        self.ultimo_viaje_ms = self.t_ms;
        if self.red.latido_ms.is_none() {
            let pendiente = std::mem::take(&mut self.dormido_pendiente);
            if pendiente || self.rng.random::<f64>() < self.red.p_despertar {
                return self.red.dormido.muestra(self.rng);
            }
        }
        self.despierto.muestra(self.rng)
    }

    /// Suma de los viajes de una pasada (`viajes` puede ser fraccionario: la parte decimal es la
    /// probabilidad de un viaje mas).
    fn viajes(&mut self, viajes: f64) -> f64 {
        let mut n = viajes.floor();
        if viajes - n > 0.0 && self.rng.random::<f64>() < viajes - n {
            n += 1.0;
        }
        (0..n as u32).map(|_| self.viaje()).sum()
    }
}

impl Escenario {
    fn indice_nodo(&self, nombre: &str) -> Result<usize, String> {
        self.nodos
            .iter()
            .position(|n| n.nombre == nombre)
            .ok_or_else(|| format!("el reparto usa el nodo `{nombre}`, que no existe"))
    }

    /// Valida que los bloques cubran 0..capas sin huecos ni solapes y usen nodos existentes.
    pub fn validar(&self) -> Result<(), String> {
        let b = &self.reparto.bloques;
        if b.is_empty() {
            return Err("el reparto no tiene bloques".to_string());
        }
        let mut siguiente = 0;
        for bl in b {
            self.indice_nodo(&bl.nodo)?;
            if bl.desde != siguiente || bl.hasta < bl.desde {
                return Err(format!(
                    "el bloque {}..={} de {} no sigue al anterior (se esperaba desde {siguiente})",
                    bl.desde, bl.hasta, bl.nodo
                ));
            }
            siguiente = bl.hasta + 1;
        }
        if siguiente != self.modelo.capas {
            return Err(format!(
                "el reparto cubre {siguiente} capas y el modelo tiene {}",
                self.modelo.capas
            ));
        }
        if let Some(o) = &self.reparto.origen {
            self.indice_nodo(o)?;
        }
        Ok(())
    }

    /// `(indice de nodo, fraccion)` por bloque; la salida va con el ultimo.
    fn fracciones(&self) -> Result<Vec<(usize, f64)>, String> {
        let total = f64::from(self.modelo.capas + 1);
        let n = self.reparto.bloques.len();
        self.reparto
            .bloques
            .iter()
            .enumerate()
            .map(|(i, bl)| {
                let unidades =
                    f64::from(bl.hasta - bl.desde + 1) + f64::from(u32::from(i + 1 == n));
                Ok((self.indice_nodo(&bl.nodo)?, unidades / total))
            })
            .collect()
    }

    /// Nombres de los nodos en el anillo: origen, bloques y origen.
    fn anillo(&self) -> Vec<&str> {
        let origen = self
            .reparto
            .origen
            .as_deref()
            .or_else(|| self.reparto.bloques.first().map(|b| b.nodo.as_str()))
            .unwrap_or("");
        let mut v = vec![origen];
        v.extend(self.reparto.bloques.iter().map(|b| b.nodo.as_str()));
        v.push(origen);
        v
    }

    /// Cantidad de saltos de red por pasada.
    pub fn saltos(&self) -> u32 {
        self.anillo().windows(2).filter(|w| w[0] != w[1]).count() as u32
    }

    fn ms_salto(&self, tokens: u32) -> f64 {
        let bytes = f64::from(self.modelo.n_embd)
            * f64::from(self.modelo.bytes_por_valor)
            * f64::from(tokens);
        bytes * 8.0 / (self.red.ancho_banda_mbps * 1e3)
    }

    /// ms de devolver al origen los logits de `tokens` tokens.
    pub fn ms_retorno(&self, tokens: u32) -> f64 {
        self.red.bytes_retorno_por_token * f64::from(tokens) * 8.0
            / (self.red.ancho_banda_mbps * 1e3)
    }

    fn costo_red_fijo(&self, tokens: u32) -> f64 {
        f64::from(self.saltos()) * self.ms_salto(tokens)
    }

    fn computo_generacion(&self, b: u32) -> Result<f64, String> {
        self.fracciones()?
            .iter()
            .map(|&(i, f)| Ok(f * self.nodos[i].ms_lote(b)?))
            .sum()
    }

    fn computo_prefill(&self, n: u32) -> Result<f64, String> {
        Ok(self
            .fracciones()?
            .iter()
            .map(|&(i, f)| f * self.nodos[i].ms_token_pp * f64::from(n))
            .sum())
    }

    /// Etapas en orden: salto de entrada (si el origen no es el primer nodo), computo, saltos
    /// entre bloques y salto de vuelta.
    fn etapas(&self) -> Result<Vec<Etapa>, String> {
        let fr = self.fracciones()?;
        let anillo = self.anillo();
        let mut v = Vec::new();
        for (k, &(i, f)) in fr.iter().enumerate() {
            if anillo[k] != anillo[k + 1] {
                v.push(Etapa::Salto);
            }
            v.push(Etapa::Computo { nodo: i, frac: f });
        }
        if anillo[anillo.len() - 2] != anillo[anillo.len() - 1] {
            v.push(Etapa::Salto);
        }
        Ok(v)
    }

    /// Tiempo (sin RTT) del prefill de `n` tokens en pipeline con trozos de `u`.
    fn prefill_pipeline_ms(&self, n: u32, u: u32) -> Result<f64, String> {
        let etapas = self.etapas()?;
        let mut libre = vec![0.0f64; etapas.len()];
        let mut fin_ultimo = 0.0;
        let mut resto = n;
        while resto > 0 {
            let c = resto.min(u.max(1));
            resto -= c;
            let mut t: f64 = 0.0;
            for (e, l) in etapas.iter().zip(libre.iter_mut()) {
                let dur = match e {
                    Etapa::Computo { nodo, frac } => {
                        frac * self.nodos[*nodo].ms_token_pp * f64::from(c)
                    }
                    Etapa::Salto => self.ms_salto(c),
                };
                t = t.max(*l) + dur;
                *l = t;
            }
            fin_ultimo = t;
        }
        Ok(fin_ultimo)
    }

    /// Pasadas de generacion y tokens verificados por pasada.
    pub fn pasadas_generacion(&self) -> (u32, u32) {
        match &self.adivinar {
            None => (self.consulta.respuesta, 1),
            Some(a) => (
                (f64::from(self.consulta.respuesta) / a.tokens_por_pasada).ceil() as u32,
                a.d + 1,
            ),
        }
    }

    fn hay_red(&self) -> bool {
        self.saltos() > 0
    }

    /// Simula una consulta (prefill y generacion).
    pub fn simular_consulta(&self, rng: &mut StdRng) -> Result<Corrida, String> {
        self.validar()?;
        let red = &self.red;
        let con_red = self.hay_red();
        let mut s = Sesion {
            red,
            rng,
            despierto: red.despierto.clone(),
            t_ms: 0.0,
            ultimo_viaje_ms: 0.0,
            rafaga: None,
            dormido_pendiente: con_red && red.latido_ms.is_none() && red.pausa_s > 0.0,
        };
        let viajes = if con_red { red.viajes_por_token } else { 0.0 };
        let retorno = |tokens: u32| {
            if con_red {
                self.ms_retorno(tokens)
            } else {
                0.0
            }
        };
        let c = &self.consulta;
        match self.prefill {
            Prefill::SinPipeline => {
                let mut resto = c.prompt;
                while resto > 0 {
                    let n = resto.min(c.ubatch.max(1));
                    resto -= n;
                    s.gastar(self.computo_prefill(n)? + self.costo_red_fijo(n));
                    s.viajes(viajes);
                }
            }
            Prefill::Pipeline { trozo } => {
                s.gastar(self.prefill_pipeline_ms(c.prompt, trozo)?);
                s.viajes(viajes);
            }
        }
        s.gastar(retorno(1));
        let prefill_ms = s.t_ms;
        let (pasadas, b) = self.pasadas_generacion();
        let por_pasada = self.computo_generacion(b)? + self.costo_red_fijo(b) + retorno(b);
        for _ in 0..pasadas {
            s.gastar(por_pasada);
            s.viajes(viajes);
        }
        Ok(Corrida {
            prefill_ms,
            generacion_ms: s.t_ms - prefill_ms,
            consulta_ms: s.t_ms,
        })
    }

    /// Monte Carlo: `corridas` consultas con la misma semilla.
    pub fn montecarlo(&self, corridas: u32, semilla: u64) -> Result<Resumen, String> {
        let mut rng = StdRng::seed_from_u64(semilla);
        let (mut pf, mut tok, mut tot) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..corridas {
            let r = self.simular_consulta(&mut rng)?;
            pf.push(r.prefill_ms);
            tok.push(r.generacion_ms / f64::from(self.consulta.respuesta.max(1)));
            tot.push(r.consulta_ms);
        }
        let ms = estadistica(&tok);
        let por_s = |m: f64| if m > 0.0 { 1000.0 / m } else { 0.0 };
        let tpp = self.adivinar.as_ref().map_or(1.0, |a| a.tokens_por_pasada);
        let viajes = if self.hay_red() {
            self.red.viajes_por_token
        } else {
            0.0
        };
        Ok(Resumen {
            corridas,
            ms_por_token: ms,
            prefill_ms: estadistica(&pf),
            consulta_ms: estadistica(&tot),
            tok_s_p50: por_s(ms.p50),
            tok_s_p95: por_s(ms.p95),
            viajes_por_pasada: viajes,
            pasadas_generacion: self.pasadas_generacion().0,
            texto_por_viaje: (viajes > 0.0).then(|| tpp / viajes),
        })
    }

    /// Copia con el RTT despierto multiplicado por `k`.
    pub fn con_rtt_escalado(&self, k: f64) -> Escenario {
        let mut e = self.clone();
        e.red.despierto = e.red.despierto.escalada(k);
        e
    }
}

/// Biseccion de `f` (creciente) para que valga `objetivo` en `[lo, hi]`.
pub fn ajustar<F: Fn(f64) -> Result<f64, String>>(
    f: F,
    objetivo: f64,
    mut lo: f64,
    mut hi: f64,
) -> Result<f64, String> {
    let (f_lo, f_hi) = (f(lo)?, f(hi)?);
    if objetivo < f_lo || objetivo > f_hi {
        return Err(format!(
            "el objetivo {objetivo:.3} queda fuera del rango alcanzable [{f_lo:.3}, {f_hi:.3}]"
        ));
    }
    for _ in 0..80 {
        let m = 0.5 * (lo + hi);
        if f(m)? < objetivo {
            lo = m;
        } else {
            hi = m;
        }
    }
    Ok(0.5 * (lo + hi))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    pub(crate) fn nodo(nombre: &str, tg: f64, pp: f64) -> Nodo {
        Nodo {
            nombre: nombre.to_string(),
            ms_token_tg: tg,
            ms_token_pp: pp,
            t_lote: Some(vec![
                (1, tg * 1.3),
                (2, tg * 1.6),
                (5, tg * 2.5),
                (8, tg * 4.0),
            ]),
        }
    }

    fn red_base() -> Red {
        Red {
            viajes_por_token: 2.0,
            ancho_banda_mbps: f64::INFINITY,
            bytes_retorno_por_token: 0.0,
            despierto: Dist::Constante(0.0),
            dormido: Dist::Constante(0.0),
            p_despertar: 0.0,
            latido_ms: None,
            pausa_s: 0.0,
            rafagas: None,
        }
    }

    pub(crate) fn escenario(reparto: Vec<Bloque>, red: Red) -> Escenario {
        Escenario {
            nodos: vec![nodo("a", 40.0, 10.0), nodo("b", 50.0, 8.0)],
            modelo: ModeloSim {
                capas: 16,
                n_embd: 2048,
                bytes_por_valor: 4,
            },
            reparto: Reparto {
                origen: None,
                bloques: reparto,
            },
            red,
            prefill: Prefill::SinPipeline,
            adivinar: None,
            consulta: Consulta {
                prompt: 300,
                respuesta: 128,
                ubatch: 512,
            },
        }
    }

    fn bloque(n: &str, d: u32, h: u32) -> Bloque {
        Bloque {
            nodo: n.to_string(),
            desde: d,
            hasta: h,
        }
    }

    fn dos_nodos(red: Red) -> Escenario {
        escenario(vec![bloque("a", 0, 7), bloque("b", 8, 15)], red)
    }

    fn correr(e: &Escenario) -> Corrida {
        e.simular_consulta(&mut StdRng::seed_from_u64(1)).unwrap()
    }

    #[test]
    fn local_es_solo_computo() {
        let mut red = red_base();
        red.despierto = Dist::Constante(500.0);
        red.dormido = Dist::Constante(900.0);
        red.p_despertar = 1.0;
        red.pausa_s = 10.0;
        let e = escenario(vec![bloque("a", 0, 15)], red);
        let r = correr(&e);
        assert!((r.generacion_ms - 128.0 * 40.0).abs() < 1e-9);
        assert!((r.prefill_ms - 300.0 * 10.0).abs() < 1e-9);
    }

    #[test]
    fn capas_sin_red_suman_las_fracciones() {
        let mut red = red_base();
        red.viajes_por_token = 0.0;
        let e = dos_nodos(red);
        // a: 8 unidades de 17; b: 8 capas + salida = 9 unidades de 17.
        let esperado = 8.0 / 17.0 * 40.0 + 9.0 / 17.0 * 50.0;
        let r = correr(&e);
        assert!((r.generacion_ms / 128.0 - esperado).abs() < 1e-9);
    }

    #[test]
    fn rtt_constante_suma_v_por_r_por_pasada() {
        let mut red = red_base();
        red.despierto = Dist::Constante(7.0);
        red.viajes_por_token = 3.0;
        let con = correr(&dos_nodos(red.clone()));
        red.despierto = Dist::Constante(0.0);
        let sin = correr(&dos_nodos(red));
        assert!((con.generacion_ms - sin.generacion_ms - 128.0 * 3.0 * 7.0).abs() < 1e-9);
    }

    #[test]
    fn bytes_por_salto_usan_el_ancho_de_banda() {
        let mut red = red_base();
        red.viajes_por_token = 0.0;
        red.ancho_banda_mbps = 50.0;
        let e = dos_nodos(red);
        assert_eq!(e.saltos(), 2);
        // 2048 * 4 bytes * 8 bits / 50e6 bit/s = 1,31072 ms por salto.
        assert!((e.ms_salto(1) - 1.31072).abs() < 1e-9);
    }

    #[test]
    fn retorno_suma_la_formula_por_token_y_una_sola_vez_al_prefill() {
        let mut red = red_base();
        red.ancho_banda_mbps = 170.8;
        let sin = correr(&dos_nodos(red.clone()));
        red.bytes_retorno_por_token = 201_216.0;
        let con = correr(&dos_nodos(red.clone()));
        let ms = 201_216.0 * 8.0 / (170.8 * 1e3);
        assert!((con.generacion_ms - sin.generacion_ms - 128.0 * ms).abs() < 1e-6);
        assert!((con.prefill_ms - sin.prefill_ms - ms).abs() < 1e-6);
        // con adivinar vuelven los logits de los b tokens verificados
        let mut e = dos_nodos(red);
        e.adivinar = Some(Adivinar {
            d: 1,
            tokens_por_pasada: 2.0,
        });
        assert!((e.ms_retorno(2) - 2.0 * ms).abs() < 1e-9);
        // sin red no hay retorno
        let mut local = escenario(vec![bloque("a", 0, 15)], e.red.clone());
        local.red.ancho_banda_mbps = 170.8;
        let sin_ret = correr(&local);
        local.red.bytes_retorno_por_token = 0.0;
        assert_eq!(correr(&local), sin_ret);
    }

    #[test]
    fn adivinar_con_uno_y_d_cero_es_igual_que_sin_adivinar() {
        let mut e = dos_nodos(red_base());
        let base = correr(&e);
        e.adivinar = Some(Adivinar {
            d: 0,
            tokens_por_pasada: 1.0,
        });
        assert_eq!(correr(&e), base);
    }

    #[test]
    fn adivinar_usa_t_lote_y_divide_por_los_aceptados() {
        let mut red = red_base();
        red.viajes_por_token = 0.0;
        let mut e = dos_nodos(red);
        e.adivinar = Some(Adivinar {
            d: 1,
            tokens_por_pasada: 2.0,
        });
        let por_pasada = 8.0 / 17.0 * 40.0 * 1.6 + 9.0 / 17.0 * 50.0 * 1.6;
        let r = correr(&e);
        assert!((r.generacion_ms - 64.0 * por_pasada).abs() < 1e-9);
    }

    #[test]
    fn pipeline_con_un_trozo_es_igual_que_sin_pipeline() {
        let mut red = red_base();
        red.ancho_banda_mbps = 50.0;
        red.despierto = Dist::Constante(6.0);
        let mut e = dos_nodos(red);
        let sin = correr(&e);
        e.prefill = Prefill::Pipeline { trozo: 300 };
        let con = correr(&e);
        assert!((sin.prefill_ms - con.prefill_ms).abs() < 1e-9);
    }

    #[test]
    fn pipeline_con_trozos_es_mas_rapido_y_cumple_llenado_mas_etapa() {
        let mut red = red_base();
        red.viajes_por_token = 0.0;
        let mut e = dos_nodos(red);
        let sin = correr(&e).prefill_ms;
        e.prefill = Prefill::Pipeline { trozo: 50 };
        let con = correr(&e).prefill_ms;
        assert!(con < sin);
        // 6 trozos de 50; etapas: a 8/17*10*50, b 9/17*8*50 (sin red). Llenado + 5 * mas lenta.
        let (ea, eb): (f64, f64) = (8.0 / 17.0 * 500.0, 9.0 / 17.0 * 400.0);
        assert!((con - (ea + eb + 5.0 * ea.max(eb))).abs() < 1e-6);
    }

    #[test]
    fn con_latido_nunca_hay_despertar() {
        let mut red = red_base();
        red.despierto = Dist::Constante(5.0);
        red.dormido = Dist::Constante(1e6);
        red.p_despertar = 1.0;
        red.pausa_s = 10.0;
        red.latido_ms = Some(100.0);
        let r = correr(&dos_nodos(red.clone()));
        assert!(r.consulta_ms < 1e5);
        red.latido_ms = None;
        assert!(correr(&dos_nodos(red)).consulta_ms > 1e5);
    }

    #[test]
    fn la_pausa_hace_pagar_el_despertar_solo_al_primer_viaje() {
        let mut red = red_base();
        red.dormido = Dist::Constante(100.0);
        red.pausa_s = 10.0;
        let con = correr(&dos_nodos(red.clone())).consulta_ms;
        red.pausa_s = 0.0;
        let sin = correr(&dos_nodos(red)).consulta_ms;
        assert!((con - sin - 100.0).abs() < 1e-9);
    }

    #[test]
    fn misma_semilla_mismo_resumen() {
        let mut red = red_base();
        red.despierto = Dist::lognormal_de(6.0, 12.0);
        red.dormido = Dist::Lista(vec![70.0, 80.0, 120.0]);
        red.p_despertar = 0.1;
        let e = dos_nodos(red);
        assert_eq!(e.montecarlo(50, 7).unwrap(), e.montecarlo(50, 7).unwrap());
        assert_ne!(e.montecarlo(50, 7).unwrap(), e.montecarlo(50, 8).unwrap());
    }

    #[test]
    fn rafagas_repiten_las_muestras_observadas() {
        let mut red = red_base();
        red.despierto = Dist::Constante(5.0);
        red.viajes_por_token = 1.0;
        red.rafagas = Some(Rafagas {
            tasa_por_s: 1e9,
            muestras_ms: vec![100.0, 200.0],
        });
        let e = dos_nodos(red);
        // Con tasa enorme una rafaga empieza apenas termina la anterior: 100, 200, 100, 200...
        let r = correr(&e);
        let pasadas = 128.0 + 1.0; // una de prefill y 128 de generacion
        assert!(r.consulta_ms > pasadas * 5.0 * 10.0);
    }

    #[test]
    fn lognormal_respeta_mediana_y_p95() {
        let d = Dist::lognormal_de(6.0, 12.0);
        let mut rng = StdRng::seed_from_u64(3);
        let mut v: Vec<f64> = (0..20000).map(|_| d.muestra(&mut rng)).collect();
        v.sort_by(f64::total_cmp);
        assert!((percentil(&v, 0.5) - 6.0).abs() < 0.3);
        assert!((percentil(&v, 0.95) - 12.0).abs() < 0.6);
    }

    #[test]
    fn percentil_usa_la_posicion_redondeada() {
        let v: Vec<f64> = (0..100).map(f64::from).collect();
        assert_eq!(percentil(&v, 0.95), 94.0); // round(0,95 * 99) = 94
    }

    #[test]
    fn ms_lote_interpola_y_extrapola() {
        let n = nodo("a", 40.0, 10.0);
        assert_eq!(n.ms_lote(1).unwrap(), 40.0);
        assert_eq!(n.ms_lote(2).unwrap(), 64.0);
        assert!((n.ms_lote(3).unwrap() - 96.0 * (64.0 + (100.0 - 64.0) / 3.0) / 96.0).abs() < 1e-9);
        assert!(n.ms_lote(12).unwrap() > n.ms_lote(8).unwrap());
        let sin = Nodo { t_lote: None, ..n };
        assert!(sin.ms_lote(3).is_err());
    }

    #[test]
    fn validar_rechaza_huecos_y_nodos_desconocidos() {
        let e = escenario(vec![bloque("a", 0, 6), bloque("b", 8, 15)], red_base());
        assert!(e.validar().is_err());
        let e = escenario(vec![bloque("x", 0, 15)], red_base());
        assert!(e.validar().is_err());
        let e = escenario(vec![bloque("a", 0, 14)], red_base());
        assert!(e.validar().is_err());
    }

    #[test]
    fn el_origen_remoto_agrega_el_salto_de_entrada() {
        let mut e = escenario(vec![bloque("b", 0, 15)], red_base());
        e.reparto.origen = Some("a".to_string());
        assert_eq!(e.saltos(), 2);
        assert_eq!(escenario(vec![bloque("b", 0, 15)], red_base()).saltos(), 0);
    }

    #[test]
    fn ajustar_encuentra_el_objetivo_y_avisa_si_no_alcanza() {
        let x = ajustar(|v| Ok(3.0 * v + 1.0), 7.0, 0.0, 10.0).unwrap();
        assert!((x - 2.0).abs() < 1e-9);
        assert!(ajustar(Ok, 20.0, 0.0, 10.0).is_err());
    }
}
