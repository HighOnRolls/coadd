// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ruteo de las trazas (T0.8b): `P(remoto)` por experto-id y fragilidad (saltear expertos
//! remotos de poco peso), para `dei simular grande`. Solo fase generada.
//!
//! Colocacion: el experto `id` vive en el nodo `id * m / E` (bloques contiguos de `E/m`). La
//! cabeza es cada uno de los `m` nodos por turno (se promedian), igual que la hipergeometrica.
//! Parte remota = suma de los pesos (renormalizados a 1 solo para esto) de los expertos que no
//! estan en la cabeza. Si la parte remota es menor que `u`, el viaje se saltea y se pierde esa
//! parte del peso. La calidad de la salida con expertos salteados NO esta medida.

use serde::{Deserialize, Serialize};

use crate::analisis::{Fase, Trazas};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilaRuteo {
    pub m: u32,
    /// Umbral `u` (fraccion del peso).
    pub u: f64,
    /// Fraccion de los pares token-capa que pagan un viaje.
    pub p_viaje: f64,
    /// `P(remoto)` sin saltear (u = 0).
    pub p_remoto: f64,
    /// Viajes evitados respecto de `u = 0` (fraccion).
    pub viajes_evitados: f64,
    /// Peso perdido medio en los pares donde se saltea.
    pub peso_perdido_si_saltea: f64,
    /// Peso perdido medio sobre todos los pares.
    pub peso_perdido_medio: f64,
    pub pares: u64,
}

pub fn resumir(t: &Trazas, ms: &[u32], us: &[f64]) -> Vec<FilaRuteo> {
    let e = t.e as u32;
    let mut filas = Vec::new();
    for &m in ms {
        let nodo = |id: u8| u32::from(id) * m / e;
        // Partes remotas de cada (par, cabeza).
        let mut remotas: Vec<f64> = Vec::new();
        for pr in &t.prompts {
            for paso in pr.pasos.iter().filter(|p| p.fase == Fase::Generado) {
                for capa in 0..t.capas {
                    let (ex, pe) = (&paso.expertos[capa], &paso.pesos[capa]);
                    let suma: f64 = pe.iter().map(|&x| f64::from(x)).sum();
                    if suma <= 0.0 {
                        continue;
                    }
                    for cabeza in 0..m {
                        let r: f64 = ex
                            .iter()
                            .zip(pe)
                            .filter(|(id, _)| nodo(**id) != cabeza)
                            .map(|(_, w)| f64::from(*w))
                            .sum();
                        remotas.push(r / suma);
                    }
                }
            }
        }
        let pares = remotas.len() as u64;
        let base = remotas.iter().filter(|r| **r > 0.0).count() as f64;
        for &u in us {
            let viajes = remotas.iter().filter(|r| **r > 0.0 && **r >= u).count() as f64;
            let salteados: Vec<f64> = remotas
                .iter()
                .copied()
                .filter(|r| *r > 0.0 && *r < u)
                .collect();
            let n = pares.max(1) as f64;
            filas.push(FilaRuteo {
                m,
                u,
                p_viaje: viajes / n,
                p_remoto: base / n,
                viajes_evitados: if base > 0.0 { 1.0 - viajes / base } else { 0.0 },
                peso_perdido_si_saltea: if salteados.is_empty() {
                    0.0
                } else {
                    salteados.iter().sum::<f64>() / salteados.len() as f64
                },
                peso_perdido_medio: salteados.iter().sum::<f64>() / n + 0.0,
                pares,
            });
        }
    }
    filas
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::analisis::pruebas::{por_capa, trazas};

    /// Una capa, E = 4, k = 2, pesos 0.9 y 0.1.
    fn trazas_a_mano(conjuntos: &[Vec<u8>]) -> Trazas {
        let mut l = por_capa(Fase::Generado, 0, &[conjuntos[0].clone()]);
        l.pesos = vec![vec![0.9, 0.1]];
        let mut v = vec![l];
        for (i, c) in conjuntos.iter().enumerate().skip(1) {
            let mut l = por_capa(Fase::Generado, i as u32, std::slice::from_ref(c));
            l.pesos = vec![vec![0.9, 0.1]];
            v.push(l);
        }
        trazas(vec![("x", v)], 4)
    }

    #[test]
    fn remoto_a_mano_con_m_2() {
        // m = 2, E = 4: nodo 0 = {0,1}, nodo 1 = {2,3}. Par {0,1}: remoto solo si la cabeza es 1
        // (todo remoto, parte 1.0); si la cabeza es 0, nada. Par {0,2}: parte remota 0.1 (cabeza
        // 0) o 0.9 (cabeza 1).
        let t = trazas_a_mano(&[vec![0, 1], vec![0, 2]]);
        let f = resumir(&t, &[2], &[0.0, 0.05, 0.5]);
        // 4 (par, cabeza): remotas 0, 1.0, 0.1, 0.9 -> 3 con viaje
        assert!((f[0].p_remoto - 0.75).abs() < 1e-9);
        assert!((f[0].p_viaje - 0.75).abs() < 1e-9);
        assert_eq!(f[0].viajes_evitados, 0.0);
        // u = 5 %: no saltea nada (la menor remota es 0.1)
        assert!((f[1].p_viaje - 0.75).abs() < 1e-9);
        // u = 50 %: saltea la de 0.1 -> quedan 2 viajes de 3
        assert!((f[2].p_viaje - 0.5).abs() < 1e-9);
        assert!((f[2].viajes_evitados - 1.0 / 3.0).abs() < 1e-9);
        assert!((f[2].peso_perdido_si_saltea - 0.1).abs() < 1e-6);
        assert!((f[2].peso_perdido_medio - 0.1 / 4.0).abs() < 1e-6);
    }

    #[test]
    fn m_1_y_u_0_no_cambian_nada() {
        let t = trazas_a_mano(&[vec![0, 1], vec![0, 2]]);
        let f = resumir(&t, &[1], &[0.0, 0.1]);
        assert!(
            f.iter()
                .all(|x| x.p_remoto == 0.0 && x.p_viaje == 0.0 && x.viajes_evitados == 0.0)
        );
        let g = resumir(&t, &[2], &[0.0]);
        assert_eq!(g[0].viajes_evitados, 0.0);
        assert_eq!(g[0].peso_perdido_medio, 0.0);
    }
}
