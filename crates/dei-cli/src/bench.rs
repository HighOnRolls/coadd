// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei bench`: velocidad (pp, tg), RAM y tiempo de carga de un modelo.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dei_ggml::{Medicion, Motor, VERSION_LLAMA_CPP_2};
use serde::Serialize;

pub const TOKENS_PP: u32 = 512;
pub const TOKENS_TG: u32 = 128;

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
pub struct Estadistica {
    pub media: f64,
    pub desvio: f64,
}

#[derive(Serialize, Debug)]
pub struct Resultado {
    pub fecha: String,
    pub modelo: String,
    pub sha256: String,
    pub cpu: String,
    /// Hilos que se usaron de verdad.
    pub hilos: u32,
    /// Lo que se pidio con `--hilos` (0 = nucleos fisicos del equipo).
    pub hilos_pedidos: u32,
    pub repeticiones: u32,
    pub pp512_tps: Estadistica,
    pub tg128_tps: Estadistica,
    pub ram_tras_carga_mb: f64,
    pub ram_pico_mb: f64,
    pub carga_s: f64,
    pub llama_cpp_2: String,
    pub equipo: String,
}

/// Media y desvio muestral (n-1); con una sola muestra el desvio es 0.
pub fn estadistica(v: &[f64]) -> Estadistica {
    let n = v.len() as f64;
    let media = v.iter().sum::<f64>() / n;
    let desvio = if v.len() > 1 {
        (v.iter().map(|x| (x - media).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
    } else {
        0.0
    };
    Estadistica { media, desvio }
}

/// Memoria fisica actual del proceso, en bytes.
fn ram_bytes() -> u64 {
    memory_stats::memory_stats().map_or(0, |m| m.physical_mem as u64)
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Hilo que guarda el maximo de RAM fisica, muestreando cada 50 ms.
struct MuestreoRam {
    maximo: Arc<AtomicU64>,
    parar: Arc<AtomicBool>,
    hilo: std::thread::JoinHandle<()>,
}

impl MuestreoRam {
    fn iniciar() -> Self {
        let maximo = Arc::new(AtomicU64::new(ram_bytes()));
        let parar = Arc::new(AtomicBool::new(false));
        let (m, p) = (maximo.clone(), parar.clone());
        let hilo = std::thread::spawn(move || {
            while !p.load(Ordering::Relaxed) {
                m.fetch_max(ram_bytes(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        MuestreoRam {
            maximo,
            parar,
            hilo,
        }
    }

    fn terminar(self) -> u64 {
        self.parar.store(true, Ordering::Relaxed);
        let _ = self.hilo.join();
        self.maximo.fetch_max(ram_bytes(), Ordering::Relaxed);
        self.maximo.load(Ordering::Relaxed)
    }
}

/// Fecha y hora UTC en ISO 8601, sin dependencias (algoritmo de dias civiles de H. Hinnant).
pub fn fecha_iso(segundos: u64) -> String {
    let (dias, resto) = ((segundos / 86400) as i64, segundos % 86400);
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let anio = yoe + era * 400 + i64::from(mes <= 2);
    format!(
        "{anio:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    )
}

/// Nombre del equipo (variable de entorno COMPUTERNAME o HOSTNAME; vacio si no hay).
pub fn nombre_equipo() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
}

pub fn medir(
    motor: &Motor,
    ruta: &Path,
    hilos_pedidos: u32,
    repeticiones: u32,
) -> Result<Resultado, String> {
    if repeticiones == 0 {
        return Err("--repeticiones debe ser al menos 1".into());
    }
    let hilos = crate::hilos_efectivos(hilos_pedidos);
    let muestreo = MuestreoRam::iniciar();
    let inicio = Instant::now();
    let modelo = motor.cargar_modelo(ruta).map_err(|e| e.to_string())?;
    let carga_s = inicio.elapsed().as_secs_f64();
    let ram_tras_carga = ram_bytes();

    let una = || -> Result<Medicion, String> {
        modelo
            .medir(motor, TOKENS_PP, TOKENS_TG, hilos)
            .map_err(|e| e.to_string())
    };
    una()?; // calentamiento: no se cuenta
    let mut pp = Vec::new();
    let mut tg = Vec::new();
    for _ in 0..repeticiones {
        let m = una()?;
        pp.push(m.pp_tps);
        tg.push(m.tg_tps);
    }
    let ram_pico = muestreo.terminar();

    let segundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Ok(Resultado {
        fecha: fecha_iso(segundos),
        modelo: ruta
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        // Al final: leer 4 GB antes de cargar ensuciaria el tiempo de carga.
        sha256: dei_carga::sha256_archivo(ruta).map_err(|e| e.to_string())?,
        cpu: motor.info_sistema().trim().to_string(),
        hilos,
        hilos_pedidos,
        repeticiones,
        pp512_tps: estadistica(&pp),
        tg128_tps: estadistica(&tg),
        ram_tras_carga_mb: mb(ram_tras_carga),
        ram_pico_mb: mb(ram_pico),
        carga_s,
        llama_cpp_2: VERSION_LLAMA_CPP_2.to_string(),
        equipo: nombre_equipo(),
    })
}

pub fn tabla(r: &Resultado) -> String {
    format!(
        "modelo: {}\nequipo: {}  hilos: {}  repeticiones: {}\n\
         pp{TOKENS_PP}: {:.1} +- {:.1} tokens/s\n\
         tg{TOKENS_TG}: {:.1} +- {:.1} tokens/s\n\
         RAM tras la carga: {:.0} MB  pico: {:.0} MB\n\
         carga: {:.2} s",
        r.modelo,
        r.equipo,
        r.hilos,
        r.repeticiones,
        r.pp512_tps.media,
        r.pp512_tps.desvio,
        r.tg128_tps.media,
        r.tg128_tps.desvio,
        r.ram_tras_carga_mb,
        r.ram_pico_mb,
        r.carga_s
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn estadistica_conocida() {
        let e = estadistica(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]);
        assert_eq!(e.media, 5.0);
        assert!((e.desvio - 2.138_089_9).abs() < 1e-6);
        assert_eq!(estadistica(&[3.0]).desvio, 0.0);
    }

    #[test]
    fn fechas_conocidas() {
        assert_eq!(fecha_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(fecha_iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(fecha_iso(1_795_284_000), "2026-11-21T18:00:00Z");
    }

    #[test]
    fn la_ram_del_proceso_se_puede_leer() {
        assert!(ram_bytes() > 0);
    }
}
