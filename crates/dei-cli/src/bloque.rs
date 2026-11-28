// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei bloque`: cortar un GGUF por bloque de capas y medir bloques en serie (T1.1).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use dei_ggml::{Modelo, Motor, TablaEmbedding, correr_bloques, cortar_bloque};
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

/// Modelos cargados ahora mismo y el maximo visto (para probar que nunca hay dos juegos a la vez).
static VIVOS: AtomicUsize = AtomicUsize::new(0);
static MAX_VIVOS: AtomicUsize = AtomicUsize::new(0);

/// Un modelo que se cuenta en `VIVOS` mientras existe.
struct Vivo(Modelo);

impl Vivo {
    fn cargar(motor: &Motor, ruta: &Path) -> Result<Vivo, String> {
        let m = crate::cargar(motor, ruta)?;
        MAX_VIVOS.fetch_max(VIVOS.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        Ok(Vivo(m))
    }
}

impl Drop for Vivo {
    fn drop(&mut self) {
        VIVOS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Velocidad de generacion (tokens/s) del modelo entero y de los bloques en serie. Imprime el
/// crudo en JSON, con los ms por token de las capas y de la cabeza de cada bloque no final.
///
/// Nunca hay mas de un juego de modelos cargado (T1.5b: con el entero y los bloques a la vez, un
/// modelo que no entra dos veces en RAM pagina y la medicion sale 2,5x mala). Por eso se mide
/// primero todo el entero, se libera, despues los bloques normales y al final los sin cabeza:
/// **se pierde el intercalado dentro del proceso**; el intercalado se hace entre procesos (varias
/// corridas de este comando con una sola variante cada una, como en los scripts de sesion).
pub fn medir(
    motor: &Motor,
    entero: &Path,
    casos: Casos<'_>,
    tokens: u32,
    repeticiones: u32,
    hilos: u32,
) -> Result<(), String> {
    let hilos = crate::hilos_efectivos(hilos);
    let mut tabla = if casos.sin_cabeza.is_empty() {
        None
    } else {
        Some(TablaEmbedding::abrir(entero).map_err(|e| e.to_string())?)
    };
    let mut prompt: Vec<i32> = Vec::new();
    // Un token de arranque y `tokens` decodes de a uno, como `bench` (tg).
    let mut tg = |m: &[&Modelo], prompt: &[i32], con_tabla: bool| -> Result<Repeticion, String> {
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
    // Carga `rutas`, mide y libera al volver. El primer modelo (el entero) da el token de arranque.
    let mut etapa = |rutas: &[PathBuf],
                     con_tabla: bool,
                     prompt: &mut Vec<i32>|
     -> Result<Vec<Repeticion>, String> {
        if rutas.is_empty() {
            return Ok(Vec::new());
        }
        let cargados = rutas
            .iter()
            .map(|b| Vivo::cargar(motor, b))
            .collect::<Result<Vec<_>, _>>()?;
        let m = cargados.iter().map(|v| &v.0).collect::<Vec<_>>();
        if prompt.is_empty() {
            prompt.extend_from_slice(&m[0].tokenizar("The")[..1]);
        }
        tg(&m, prompt, con_tabla)?; // calentamiento, no se registra
        (0..repeticiones)
            .map(|_| tg(&m, prompt, con_tabla))
            .collect()
    };
    let a = etapa(&[entero.to_path_buf()], false, &mut prompt)?;
    let b = etapa(casos.bloques, false, &mut prompt)?;
    let c = etapa(casos.sin_cabeza, true, &mut prompt)?;
    let a = a.iter().map(|x| x.0).collect::<Vec<_>>();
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn el_entero_se_libera_antes_de_cargar_los_bloques() {
        let ruta = PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").unwrap());
        let dir = std::env::temp_dir().join(format!("dei-t15b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (b0, b1) = (dir.join("b0.gguf"), dir.join("b1.gguf"));
        let r = cortar_bloque(&ruta, 0, 7, &b0, false).unwrap();
        cortar_bloque(&ruta, 8, r.capas_originales - 1, &b1, false).unwrap();
        let motor = Motor::iniciar().unwrap();
        let bloques = [b0, b1];
        let casos = Casos {
            bloques: &bloques,
            sin_cabeza: &[],
        };
        medir(&motor, &ruta, casos, 4, 1, 2).unwrap();
        // Antes del arreglo eran 3 (entero + 2 bloques); ahora el maximo es el juego mas grande.
        assert_eq!(MAX_VIVOS.load(Ordering::SeqCst), 2);
        assert_eq!(VIVOS.load(Ordering::SeqCst), 0);
        std::fs::remove_dir_all(dir).ok();
    }
}
