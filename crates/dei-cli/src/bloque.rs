// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei bloque`: cortar un GGUF por bloque de capas y medir bloques en serie (T1.1).

use std::path::{Path, PathBuf};

use dei_ggml::{Motor, TablaEmbedding, correr_bloques, cortar_bloque};
use serde_json::json;

pub fn cortar(
    modelo: &Path,
    desde: u32,
    hasta: u32,
    salida: &Path,
    sin_cabeza: bool,
) -> Result<(), String> {
    let r = cortar_bloque(modelo, desde, hasta, salida, sin_cabeza).map_err(|e| e.to_string())?;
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

/// Los bloques a comparar con el modelo entero (cualquiera puede ir vacio).
pub struct Casos<'a> {
    pub bloques: &'a [PathBuf],
    pub sin_cabeza: &'a [PathBuf],
}

/// Una repeticion: tokens/s y, por bloque, ms por token de [capas, cabeza y resto].
type Repeticion = (f64, Vec<[f64; 2]>);

/// Velocidad de generacion (tokens/s) del modelo entero y de los bloques en serie, intercalados
/// para que la deriva del equipo caiga en todos por igual. Imprime el crudo en JSON, con los ms
/// por token de las capas y de la cabeza de cada bloque no final.
pub fn medir(
    motor: &Motor,
    entero: &Path,
    casos: Casos<'_>,
    tokens: u32,
    repeticiones: u32,
    hilos: u32,
) -> Result<(), String> {
    let hilos = crate::hilos_efectivos(hilos);
    let cargar_todos = |rutas: &[PathBuf]| {
        rutas
            .iter()
            .map(|b| crate::cargar(motor, b))
            .collect::<Result<Vec<_>, _>>()
    };
    let normales = cargar_todos(casos.bloques)?;
    let sin_cabeza = cargar_todos(casos.sin_cabeza)?;
    let entero_modelo = crate::cargar(motor, entero)?;
    let mut tabla = if sin_cabeza.is_empty() {
        None
    } else {
        Some(TablaEmbedding::abrir(entero).map_err(|e| e.to_string())?)
    };
    // Un token de arranque y `tokens` decodes de a uno, como `bench` (tg).
    let prompt = entero_modelo.tokenizar("The");
    let prompt = &prompt[..1];
    let mut tg = |m: &[&dei_ggml::Modelo], con_tabla: bool| -> Result<Repeticion, String> {
        let t = if con_tabla { tabla.as_mut() } else { None };
        let r =
            correr_bloques(motor, m, t, prompt, tokens + 1, hilos).map_err(|e| e.to_string())?;
        let por_token = r
            .ms_partes
            .iter()
            .map(|(c, h)| [c / f64::from(tokens), h / f64::from(tokens)])
            .collect();
        Ok((f64::from(tokens) / (r.ms_generacion / 1000.0), por_token))
    };
    let (r_normales, r_sin) = (
        normales.iter().collect::<Vec<_>>(),
        sin_cabeza.iter().collect::<Vec<_>>(),
    );
    let enteros = [&entero_modelo];
    tg(&enteros, false)?; // calentamiento, no se registra
    if !normales.is_empty() {
        tg(&r_normales, false)?;
    }
    if !sin_cabeza.is_empty() {
        tg(&r_sin, true)?;
    }
    let (mut a, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..repeticiones {
        a.push(tg(&enteros, false)?.0);
        if !normales.is_empty() {
            b.push(tg(&r_normales, false)?);
        }
        if !sin_cabeza.is_empty() {
            c.push(tg(&r_sin, true)?);
        }
    }
    let tps = |v: &[Repeticion]| v.iter().map(|x| x.0).collect::<Vec<_>>();
    let partes = |v: &[Repeticion]| v.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "tokens": tokens,
            "hilos": hilos,
            "tg_entero_tps": a,
            "tg_bloques_tps": tps(&b),
            "tg_sin_cabeza_tps": tps(&c),
            // [repeticion][bloque] = [ms por token de capas, ms por token de cabeza y resto]
            "ms_token_bloques": partes(&b),
            "ms_token_sin_cabeza": partes(&c),
        }))
        .map_err(|e| e.to_string())?
    );
    Ok(())
}
