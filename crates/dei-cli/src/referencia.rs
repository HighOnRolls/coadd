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
    /// Hilos que se usaron de verdad.
    pub hilos: u32,
    /// Lo que se pidio con `--hilos` (0 = nucleos fisicos del equipo).
    pub hilos_pedidos: u32,
    pub tokens: Vec<i32>,
    pub texto: String,
}

pub fn generar(
    motor: &Motor,
    ruta: &Path,
    origen: Option<String>,
    prompt: &str,
    max_tokens: u32,
    hilos_pedidos: u32,
) -> Result<Referencia, String> {
    let sha256_modelo = dei_carga::sha256_archivo(ruta).map_err(|e| e.to_string())?;
    let modelo = motor.cargar_modelo(ruta).map_err(|e| e.to_string())?;
    let hilos = crate::hilos_efectivos(hilos_pedidos);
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
        hilos_pedidos,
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
pub(crate) mod tests {
    use super::*;
    use dei_ggml::{Modelo, OpcionesTraza};
    use std::sync::OnceLock;

    const JSON: &str = include_str!("../../../docs/benchmarks/referencia-greedy.json");

    /// Un solo Motor por proceso: llama.cpp no admite iniciar el backend dos veces.
    pub(crate) fn motor() -> &'static Motor {
        static MOTOR: OnceLock<Motor> = OnceLock::new();
        MOTOR.get_or_init(|| {
            let mut motor = Motor::iniciar().unwrap();
            motor.silenciar_logs();
            motor
        })
    }

    fn ruta_de_entorno() -> String {
        std::env::var("DEI_MODELO_PRUEBA")
            .expect("falta la variable DEI_MODELO_PRUEBA con la ruta del GGUF de OLMoE")
    }

    /// Carga el modelo y, una sola vez por proceso, comprueba que sea el de la referencia.
    fn modelo_de_referencia(esperada: &Referencia) -> Modelo {
        static VERIFICADO: OnceLock<()> = OnceLock::new();
        let ruta = ruta_de_entorno();
        VERIFICADO.get_or_init(|| {
            let sha = dei_carga::sha256_archivo(Path::new(&ruta)).unwrap();
            assert_eq!(
                sha, esperada.sha256_modelo,
                "el modelo de DEI_MODELO_PRUEBA no es el de la referencia: no se comparan tokens de otro archivo"
            );
        });
        motor().cargar_modelo(Path::new(&ruta)).unwrap()
    }

    #[test]
    fn el_json_de_referencia_se_lee_y_se_reescribe_igual() {
        let r: Referencia = serde_json::from_str(JSON).unwrap();
        let de_vuelta = serde_json::to_string_pretty(&r).unwrap() + "\n";
        assert_eq!(de_vuelta, JSON);
    }

    #[test]
    fn la_referencia_guarda_hilos_explicitos() {
        // Con hilos explicitos la referencia se repite igual en cualquier equipo.
        let r: Referencia = serde_json::from_str(JSON).unwrap();
        assert!(r.hilos > 0);
        assert_eq!(r.hilos, crate::hilos_efectivos(r.hilos));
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
        let ruta = ruta_de_entorno();
        let actual = generar(
            motor(),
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

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn con_solo_tiempos_los_tokens_son_los_de_la_referencia() {
        let esperada: Referencia = serde_json::from_str(JSON).unwrap();
        let modelo = modelo_de_referencia(&esperada);
        let opciones = OpcionesGeneracion {
            max_tokens: esperada.max_tokens,
            hilos: esperada.hilos,
            ..OpcionesGeneracion::default()
        };
        let (g, traza) = modelo
            .generar_trazado(
                motor(),
                &esperada.prompt,
                &opciones,
                OpcionesTraza {
                    tiempos: true,
                    ruteo: false,
                },
            )
            .unwrap();
        assert!(!traza.tiempos.is_empty());
        if let Some(i) = primera_diferencia(&g.tokens, &esperada.tokens) {
            panic!(
                "con solo tiempos los tokens difieren desde la posicion {i}: esperado {:?}, obtenido {:?}",
                esperada.tokens.get(i),
                g.tokens.get(i)
            );
        }
    }

    /// Con `ruteo` se piden logits de todo el prompt y los kernels pueden cambiar: si los
    /// tokens difieren no es un error, pero se informa (el reporte de T0.5 lo menciona).
    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn con_ruteo_se_informa_si_los_tokens_difieren_de_la_referencia() {
        let esperada: Referencia = serde_json::from_str(JSON).unwrap();
        let modelo = modelo_de_referencia(&esperada);
        let opciones = OpcionesGeneracion {
            max_tokens: esperada.max_tokens,
            hilos: esperada.hilos,
            ..OpcionesGeneracion::default()
        };
        let (g, traza) = modelo
            .generar_trazado(
                motor(),
                &esperada.prompt,
                &opciones,
                OpcionesTraza {
                    tiempos: false,
                    ruteo: true,
                },
            )
            .unwrap();
        assert!(!traza.ruteo.is_empty());
        match primera_diferencia(&g.tokens, &esperada.tokens) {
            None => eprintln!("INFO: con ruteo los tokens son identicos a la referencia"),
            Some(i) => eprintln!(
                "INFO: con ruteo los tokens difieren de la referencia desde la posicion {i}: esperado {:?}, obtenido {:?}",
                esperada.tokens.get(i),
                g.tokens.get(i)
            ),
        }
    }
}
