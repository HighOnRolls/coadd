// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Muestreo del ultimo nodo: greedy (temperatura 0) o temperatura + top_k + top_p con semilla.

use dei_red::mensajes::Muestreo;

/// Un muestreador por sesion: guarda el estado del generador entre tokens.
pub struct Muestreador {
    config: Option<Muestreo>,
    estado: u64,
}

impl Muestreador {
    /// `None` o `temperatura <= 0` es greedy.
    pub fn nuevo(config: Option<Muestreo>) -> Self {
        let estado = config.as_ref().map_or(0, |c| c.semilla);
        Self { config, estado }
    }

    /// SplitMix64 (S. Vigna, dominio publico) -> uniforme en [0, 1).
    fn uniforme(&mut self) -> f64 {
        self.estado = self.estado.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.estado;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn elegir(&mut self, logits: &[f32]) -> u32 {
        let Some(c) = self.config.clone().filter(|c| c.temperatura > 0.0) else {
            return argmax(logits);
        };
        let mut orden: Vec<usize> = (0..logits.len()).collect();
        orden.sort_by(|a, b| logits[*b].total_cmp(&logits[*a]));
        if c.top_k > 0 {
            orden.truncate(c.top_k as usize);
        }
        let maximo = logits[orden[0]];
        let mut p: Vec<f64> = orden
            .iter()
            .map(|i| (f64::from(logits[*i] - maximo) / f64::from(c.temperatura)).exp())
            .collect();
        let total: f64 = p.iter().sum();
        p.iter_mut().for_each(|x| *x /= total);
        // top_p: el menor prefijo cuya masa llega a top_p (>= 1 no corta nada).
        let mut corte = p.len();
        if c.top_p > 0.0 && c.top_p < 1.0 {
            let mut acum = 0.0;
            for (i, x) in p.iter().enumerate() {
                acum += x;
                if acum >= f64::from(c.top_p) {
                    corte = i + 1;
                    break;
                }
            }
        }
        let masa: f64 = p[..corte].iter().sum();
        let mut r = self.uniforme() * masa;
        for (i, x) in p[..corte].iter().enumerate() {
            r -= x;
            if r < 0.0 {
                return orden[i] as u32;
            }
        }
        orden[corte - 1] as u32
    }
}

/// Primer maximo (igual que `correr_bloques` de dei-ggml: los empates dan el id menor).
pub fn argmax(v: &[f32]) -> u32 {
    let mut mejor = 0;
    for (i, x) in v.iter().enumerate() {
        if *x > v[mejor] {
            mejor = i;
        }
    }
    mejor as u32
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn config(temperatura: f32, top_p: f32, top_k: u32, semilla: u64) -> Option<Muestreo> {
        Some(Muestreo {
            temperatura,
            top_p,
            top_k,
            semilla,
        })
    }

    #[test]
    fn greedy_con_temperatura_cero_o_sin_config() {
        let logits = [0.1, 3.0, 3.0, -1.0];
        assert_eq!(Muestreador::nuevo(None).elegir(&logits), 1);
        assert_eq!(
            Muestreador::nuevo(config(0.0, 0.9, 40, 5)).elegir(&logits),
            1
        );
    }

    #[test]
    fn con_semilla_fija_es_repetible_y_con_otra_cambia() {
        let logits: Vec<f32> = (0..200).map(|i| ((i * 37) % 11) as f32 * 0.3).collect();
        let secuencia = |semilla| {
            let mut m = Muestreador::nuevo(config(1.0, 0.95, 50, semilla));
            (0..40).map(|_| m.elegir(&logits)).collect::<Vec<_>>()
        };
        assert_eq!(secuencia(7), secuencia(7));
        assert_ne!(secuencia(7), secuencia(8));
    }

    #[test]
    fn top_k_y_top_p_acotan_los_candidatos() {
        let logits = [10.0, 9.0, 0.0, 0.0, 0.0];
        let mut m = Muestreador::nuevo(config(1.0, 1.0, 2, 1));
        assert!((0..200).all(|_| m.elegir(&logits) < 2));
        let mut m = Muestreador::nuevo(config(1.0, 0.5, 0, 1));
        assert!((0..200).all(|_| m.elegir(&logits) == 0));
    }
}
