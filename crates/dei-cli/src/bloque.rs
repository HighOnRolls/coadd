// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei bloque`: cortar un GGUF por bloque de capas y medir bloques en serie (T1.1).

use std::path::{Path, PathBuf};

use dei_ggml::{Motor, correr_bloques, cortar_bloque};
use serde_json::json;

pub fn cortar(modelo: &Path, desde: u32, hasta: u32, salida: &Path) -> Result<(), String> {
    let r = cortar_bloque(modelo, desde, hasta, salida).map_err(|e| e.to_string())?;
    println!(
        "{}: capas {desde}..={hasta} de {} ({}), {} tensores, {:.1} MB; agregado que llama.cpp exige: {:.1} MB",
        salida.display(),
        r.capas_originales,
        r.arquitectura,
        r.tensores,
        r.bytes_archivo as f64 / 1e6,
        r.bytes_agregados as f64 / 1e6,
    );
    Ok(())
}

/// Velocidad de generacion (tokens/s) del modelo entero y de los bloques en serie, intercalados
/// para que la deriva del equipo caiga en los dos por igual. Imprime el crudo en JSON.
pub fn medir(
    motor: &Motor,
    entero: &Path,
    bloques: &[PathBuf],
    tokens: u32,
    repeticiones: u32,
    hilos: u32,
) -> Result<(), String> {
    let hilos = crate::hilos_efectivos(hilos);
    let entero = crate::cargar(motor, entero)?;
    let cargados = bloques
        .iter()
        .map(|b| crate::cargar(motor, b))
        .collect::<Result<Vec<_>, _>>()?;
    let refs: Vec<&dei_ggml::Modelo> = cargados.iter().collect();
    // Un token de arranque y `tokens` decodes de a uno, como `bench` (tg).
    let prompt = entero.tokenizar("The");
    let prompt = &prompt[..1];
    let tg = |m: &[&dei_ggml::Modelo]| -> Result<f64, String> {
        let r = correr_bloques(motor, m, prompt, tokens + 1, hilos).map_err(|e| e.to_string())?;
        Ok(f64::from(tokens) / (r.ms_generacion / 1000.0))
    };
    tg(&[&entero])?; // calentamiento, no se registra
    tg(&refs)?;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for _ in 0..repeticiones {
        a.push(tg(&[&entero])?);
        b.push(tg(&refs)?);
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "tokens": tokens,
            "hilos": hilos,
            "tg_entero_tps": a,
            "tg_bloques_tps": b,
        }))
        .map_err(|e| e.to_string())?
    );
    Ok(())
}
