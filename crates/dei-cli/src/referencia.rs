// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Salida de referencia greedy: se regenera con `dei referencia` y se verifica en un test.

use std::path::Path;

use dei_ggml::{Motor, OpcionesGeneracion, VERSION_LLAMA_CPP_2};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Referencia {
    pub modelo: String,
    pub sha256_modelo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origen: Option<String>,
    pub llama_cpp_2: String,
    pub cpu: String,
    pub prompt: String,
    pub max_tokens: u32,
    pub hilos: u32,
    pub tokens: Vec<i32>,
    pub texto: String,
}

pub fn generar(
    motor: &Motor,
    ruta: &Path,
    origen: Option<String>,
    prompt: &str,
    max_tokens: u32,
    hilos: u32,
) -> Result<Referencia, String> {
    let sha256_modelo = dei_carga::sha256_archivo(ruta).map_err(|e| e.to_string())?;
    let modelo = motor.cargar_modelo(ruta).map_err(|e| e.to_string())?;
    let opciones = OpcionesGeneracion {
        max_tokens,
        hilos,
        ..OpcionesGeneracion::default()
    };
    let g = modelo
        .generar(motor, prompt, &opciones)
        .map_err(|e| e.to_string())?;
    Ok(Referencia {
        modelo: ruta
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        sha256_modelo,
        origen,
        llama_cpp_2: VERSION_LLAMA_CPP_2.to_string(),
        cpu: motor.info_sistema().trim().to_string(),
        prompt: prompt.to_string(),
        max_tokens,
        hilos,
        tokens: g.tokens,
        texto: g.texto,
    })
}

/// Primera posicion donde difieren dos secuencias (o el largo menor si una es prefijo de la otra).
#[cfg(test)]
fn primera_diferencia(a: &[i32], b: &[i32]) -> Option<usize> {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .or_else(|| (a.len() != b.len()).then_some(a.len().min(b.len())))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const JSON: &str = include_str!("../../../docs/benchmarks/referencia-greedy.json");

    #[test]
    fn el_json_de_referencia_se_lee_y_se_reescribe_igual() {
        let r: Referencia = serde_json::from_str(JSON).unwrap();
        let de_vuelta = serde_json::to_string_pretty(&r).unwrap() + "\n";
        assert_eq!(de_vuelta, JSON);
    }

    #[test]
    fn primera_diferencia_casos() {
        assert_eq!(primera_diferencia(&[1, 2, 3], &[1, 2, 3]), None);
        assert_eq!(primera_diferencia(&[1, 2, 3], &[1, 9, 3]), Some(1));
        assert_eq!(primera_diferencia(&[1, 2], &[1, 2, 3]), Some(2));
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn tokens_iguales_a_la_referencia() {
        let esperada: Referencia = serde_json::from_str(JSON).unwrap();
        let ruta = std::env::var("DEI_MODELO_PRUEBA")
            .expect("falta la variable DEI_MODELO_PRUEBA con la ruta del GGUF de OLMoE");
        let mut motor = Motor::iniciar().unwrap();
        motor.silenciar_logs();
        let actual = generar(
            &motor,
            Path::new(&ruta),
            None,
            &esperada.prompt,
            esperada.max_tokens,
            esperada.hilos,
        )
        .unwrap();
        assert_eq!(
            actual.sha256_modelo, esperada.sha256_modelo,
            "el modelo de DEI_MODELO_PRUEBA no es el de la referencia: no se comparan tokens de otro archivo"
        );
        if let Some(i) = primera_diferencia(&actual.tokens, &esperada.tokens) {
            panic!(
                "los tokens difieren desde la posicion {i}: esperado {:?}, obtenido {:?}",
                esperada.tokens.get(i),
                actual.tokens.get(i)
            );
        }
    }
}
