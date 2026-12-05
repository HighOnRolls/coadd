// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei equipo medir` (T1.12a): nucleos, RAM, ancho de banda de memoria, disco sin cache del
//! sistema y techo de tok/s de un modelo (bytes leidos por token contra el ancho de banda).

use std::fs::{File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Instant;

use serde::Serialize;

use crate::simulador::gguf::{self, Costos};

const MIB: usize = 1 << 20;
const ALINEACION: usize = 4096;

fn mediana(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn percentil95(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() as f64 * 0.95).ceil() as usize).clamp(1, v.len()) - 1]
}

// ---------------------------------------------------------------- memoria

/// Suma de un tramo con 4 acumuladores para que el cuello sea la memoria y no la dependencia.
fn sumar(tramo: &[u64]) -> u64 {
    let mut a = [0u64; 4];
    for c in tramo.as_chunks::<4>().0 {
        for (acc, x) in a.iter_mut().zip(c) {
            *acc = acc.wrapping_add(*x);
        }
    }
    a.iter().fold(0, |s, x| s.wrapping_add(*x))
}

/// GB/s (1e9 bytes) de leer `buffer` entero con `hilos` hilos; mediana de `repeticiones`.
pub fn ancho_banda_lectura(buffer: &[u64], hilos: usize, repeticiones: usize) -> f64 {
    let hilos = hilos.max(1);
    let por_hilo = (buffer.len() / hilos) / 4 * 4;
    let mut muestras = Vec::new();
    for _ in 0..repeticiones.max(1) {
        let t = Instant::now();
        let total = std::thread::scope(|s| {
            let hs: Vec<_> = (0..hilos)
                .map(|i| {
                    let tramo = &buffer[i * por_hilo..(i + 1) * por_hilo];
                    s.spawn(move || sumar(tramo))
                })
                .collect();
            hs.into_iter()
                .map(|h| h.join().unwrap_or(0))
                .fold(0u64, u64::wrapping_add)
        });
        let seg = t.elapsed().as_secs_f64();
        black_box(total);
        muestras.push((por_hilo * hilos * 8) as f64 / seg / 1e9);
    }
    mediana(&mut muestras)
}

// ---------------------------------------------------------------- RAM

/// (total, libre) en bytes. Sin dependencias nuevas: Windows pregunta a PowerShell, Linux lee /proc.
pub(crate) fn ram() -> (Option<u64>, Option<u64>) {
    #[cfg(windows)]
    {
        let orden = "$o=Get-CimInstance Win32_OperatingSystem; \"$($o.TotalVisibleMemorySize) $($o.FreePhysicalMemory)\"";
        let salida = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", orden])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .unwrap_or_default();
        let n: Vec<u64> = salida
            .split_whitespace()
            .filter_map(|x| x.parse::<u64>().ok())
            .map(|kib| kib * 1024)
            .collect();
        (n.first().copied(), n.get(1).copied())
    }
    #[cfg(not(windows))]
    {
        let texto = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let campo = |k: &str| {
            texto
                .lines()
                .find(|l| l.starts_with(k))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|x| x.parse::<u64>().ok())
                .map(|kib| kib * 1024)
        };
        (campo("MemTotal:"), campo("MemAvailable:"))
    }
}

// ---------------------------------------------------------------- disco

fn abrir_sin_cache(ruta: &Path) -> Result<File, String> {
    let mut o = OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.custom_flags(0x2000_0000); // FILE_FLAG_NO_BUFFERING
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(0x4000); // O_DIRECT (x86_64)
    }
    o.open(ruta).map_err(|e| format!("{}: {e}", ruta.display()))
}

/// Buffer alineado sin `unsafe`: un Vec de mas y un offset multiplo de 4096.
struct Alineado {
    v: Vec<u8>,
    inicio: usize,
    largo: usize,
}

impl Alineado {
    fn nuevo(largo: usize) -> Self {
        let v = vec![0u8; largo + ALINEACION];
        let inicio = v.as_ptr().align_offset(ALINEACION);
        Self { v, inicio, largo }
    }
    fn tramo(&mut self, n: usize) -> &mut [u8] {
        &mut self.v[self.inicio..self.inicio + n.min(self.largo)]
    }
}

struct Xorshift(u64);
impl Xorshift {
    fn siguiente(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[derive(Debug, Serialize)]
pub struct Aleatoria {
    pub bloque_bytes: usize,
    pub lecturas: usize,
    pub mb_s: f64,
    pub iops: f64,
    pub latencia_mediana_us: f64,
    pub latencia_p95_us: f64,
}

#[derive(Debug, Serialize)]
pub struct Disco {
    pub archivo: String,
    pub archivo_bytes: u64,
    pub secuencial_bytes_leidos: u64,
    pub secuencial_mb_s: f64,
    pub aleatoria_4k: Aleatoria,
    pub aleatoria_64k: Aleatoria,
    pub clase: &'static str,
}

/// HDD / SSD / NVMe por los numeros: pocas IOPS aleatorias = disco con cabezal; secuencial alto = NVMe.
pub fn clasificar(sec_mb_s: f64, iops_4k: f64) -> &'static str {
    if iops_4k < 400.0 {
        "HDD"
    } else if sec_mb_s >= 1200.0 {
        "NVMe"
    } else {
        "SSD"
    }
}

fn secuencial(ruta: &Path, tamano: u64, tope: u64) -> Result<(u64, f64), String> {
    let mut f = abrir_sin_cache(ruta)?;
    let mut buf = Alineado::nuevo(MIB);
    let objetivo = tope.min(tamano) / MIB as u64 * MIB as u64;
    // Arranca a mitad del archivo (alineado) para no medir justo lo que pudo quedar en el cache del disco.
    let inicio = (tamano - objetivo) / 2 / MIB as u64 * MIB as u64;
    f.seek(SeekFrom::Start(inicio))
        .map_err(|e| format!("seek: {e}"))?;
    let t = Instant::now();
    let mut leidos = 0u64;
    while leidos < objetivo {
        let n = f
            .read(buf.tramo(MIB))
            .map_err(|e| format!("lectura secuencial: {e}"))?;
        if n == 0 {
            break;
        }
        leidos += n as u64;
    }
    Ok((leidos, leidos as f64 / t.elapsed().as_secs_f64() / 1e6))
}

fn aleatoria(ruta: &Path, tamano: u64, bloque: usize, n: usize) -> Result<Aleatoria, String> {
    let mut f = abrir_sin_cache(ruta)?;
    let mut buf = Alineado::nuevo(bloque);
    let mut rng = Xorshift(0x9E37_79B9_7F4A_7C15 ^ bloque as u64);
    let celdas = (tamano / bloque as u64).max(1);
    let mut lat = Vec::with_capacity(n);
    let t = Instant::now();
    for _ in 0..n {
        let off = rng.siguiente() % celdas * bloque as u64;
        let t1 = Instant::now();
        f.seek(SeekFrom::Start(off))
            .map_err(|e| format!("seek: {e}"))?;
        // El ultimo bloque puede quedar corto; cuenta igual.
        f.read(buf.tramo(bloque))
            .map_err(|e| format!("lectura aleatoria: {e}"))?;
        lat.push(t1.elapsed().as_secs_f64() * 1e6);
    }
    let seg = t.elapsed().as_secs_f64();
    Ok(Aleatoria {
        bloque_bytes: bloque,
        lecturas: n,
        mb_s: (n * bloque) as f64 / seg / 1e6,
        iops: n as f64 / seg,
        latencia_mediana_us: mediana(&mut lat.clone()),
        latencia_p95_us: percentil95(&mut lat),
    })
}

pub fn medir_disco(ruta: &Path) -> Result<Disco, String> {
    let tamano = std::fs::metadata(ruta)
        .map_err(|e| format!("{}: {e}", ruta.display()))?
        .len();
    if tamano < 64 * MIB as u64 {
        return Err(format!("{}: muy chico para medir disco", ruta.display()));
    }
    let (leidos, sec) = secuencial(ruta, tamano, 2 << 30)?;
    let a4 = aleatoria(ruta, tamano, 4096, 4000)?;
    let a64 = aleatoria(ruta, tamano, 65536, 2000)?;
    Ok(Disco {
        archivo: ruta.display().to_string(),
        archivo_bytes: tamano,
        secuencial_bytes_leidos: leidos,
        secuencial_mb_s: sec,
        clase: clasificar(sec, a4.iops),
        aleatoria_4k: a4,
        aleatoria_64k: a64,
    })
}

// ---------------------------------------------------------------- techo por token

#[derive(Debug, Serialize)]
pub struct Techo {
    pub modelo: String,
    pub expertos: u32,
    pub expertos_usados: u32,
    pub bytes_por_token: f64,
    pub bytes_por_token_sin_otros: f64,
    pub techo_tok_s: f64,
}

/// Bytes leidos por token en decode: atencion + router + fijo + k/e de los expertos + salida
/// + el resto de tensores de capa (normas, SSM, expertos compartidos de modelos hibridos).
///   El embedding no cuenta: por token se lee una fila.
pub fn bytes_por_token(c: &Costos, k: u32, e: u32) -> (f64, f64) {
    let f = f64::from(k) / f64::from(e);
    let sin_otros: f64 = c
        .capas
        .iter()
        .map(|l| l.atencion.bytes + l.router.bytes + l.fijo.bytes + f * l.expertos.bytes)
        .sum::<f64>()
        + c.salida.bytes;
    let otros: f64 = c.capas.iter().map(|l| l.otros.bytes).sum::<f64>() + c.otros.bytes;
    (sin_otros + otros, sin_otros)
}

pub fn techo_de_modelo(ruta: &Path, gb_s: f64) -> Result<Techo, String> {
    let (tensores, enteros) = gguf::leer_cabecera(ruta)?;
    let costos = gguf::costos_de_tensores(&tensores)?;
    // Cantidad de expertos: ultima dimension de un tensor de expertos apilados.
    let e = tensores
        .iter()
        .find(|t| t.nombre.contains("ffn_down_exps"))
        .and_then(|t| t.dims.last().copied())
        .ok_or("el GGUF no tiene tensores de expertos (ffn_down_exps)")?;
    let k = enteros
        .iter()
        .find(|(c, _)| c.ends_with(".expert_used_count"))
        .map(|(_, v)| *v)
        .ok_or("el GGUF no declara expert_used_count")?;
    let (e, k) = (
        u32::try_from(e).map_err(|x| x.to_string())?,
        u32::try_from(k).map_err(|x| x.to_string())?,
    );
    let (b, sin) = bytes_por_token(&costos, k, e);
    Ok(Techo {
        modelo: ruta
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        expertos: e,
        expertos_usados: k,
        bytes_por_token: b,
        bytes_por_token_sin_otros: sin,
        techo_tok_s: gb_s * 1e9 / b,
    })
}

// ---------------------------------------------------------------- comando

#[derive(Debug, Serialize)]
struct Informe {
    equipo: String,
    nucleos_fisicos: usize,
    nucleos_logicos: usize,
    ram_total_bytes: Option<u64>,
    ram_libre_bytes: Option<u64>,
    memoria_buffer_bytes: usize,
    memoria_gb_s_1_hilo: f64,
    memoria_gb_s_n_hilos: f64,
    memoria_hilos: usize,
    memoria_muestras: usize,
    disco: Option<Disco>,
    techo: Option<Techo>,
}

pub fn medir(archivo: Option<&Path>, modelo: Option<&Path>) -> Result<(), String> {
    println!("{}", medir_json(archivo, modelo)?);
    Ok(())
}

/// El JSON de `dei equipo medir` como texto (lo usa tambien la asignacion automatica, T3.6).
pub fn medir_json(archivo: Option<&Path>, modelo: Option<&Path>) -> Result<String, String> {
    let fisicos = num_cpus::get_physical();
    let (total, libre) = ram();
    // 1 GiB de u64, tocado (escrito) antes de medir para que las paginas existan.
    let mut buffer = vec![0u64; (1 << 30) / 8];
    for (i, x) in buffer.iter_mut().enumerate() {
        *x = i as u64;
    }
    let bw1 = ancho_banda_lectura(&buffer, 1, 5);
    let bwn = ancho_banda_lectura(&buffer, fisicos, 5);
    drop(buffer);
    let disco = archivo.map(medir_disco).transpose()?;
    let techo = modelo.map(|m| techo_de_modelo(m, bwn)).transpose()?;
    let informe = Informe {
        equipo: crate::bench::nombre_equipo(),
        nucleos_fisicos: fisicos,
        nucleos_logicos: num_cpus::get(),
        ram_total_bytes: total,
        ram_libre_bytes: libre,
        memoria_buffer_bytes: 1 << 30,
        memoria_gb_s_1_hilo: bw1,
        memoria_gb_s_n_hilos: bwn,
        memoria_hilos: fisicos,
        memoria_muestras: 5,
        disco,
        techo,
    };
    serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::simulador::gguf::{CapaCosto, Parte};

    fn parte(b: f64) -> Parte {
        Parte {
            params: 0.0,
            bytes: b,
        }
    }

    #[test]
    fn bytes_por_token_a_mano() {
        let capa = CapaCosto {
            atencion: parte(10.0),
            router: parte(2.0),
            fijo: parte(3.0),
            expertos: parte(80.0),
            otros: parte(1.0),
        };
        let c = Costos {
            capas: vec![capa; 4],
            salida: parte(20.0),
            embedding: parte(1000.0),
            otros: parte(5.0),
        };
        // por capa: 10+2+3 + 2/8*80 = 35; x4 = 140; + salida 20 = 160 (sin otros).
        let (con, sin) = bytes_por_token(&c, 2, 8);
        assert!((sin - 160.0).abs() < 1e-9);
        // otros: 4*1 + 5 = 9.
        assert!((con - 169.0).abs() < 1e-9);
    }

    #[test]
    fn clasifica_por_los_numeros() {
        assert_eq!(clasificar(150.0, 100.0), "HDD");
        assert_eq!(clasificar(500.0, 40_000.0), "SSD");
        assert_eq!(clasificar(3000.0, 200_000.0), "NVMe");
    }

    #[test]
    fn ancho_de_banda_de_un_buffer_chico_es_positivo() {
        let b = vec![1u64; 1 << 16];
        assert!(ancho_banda_lectura(&b, 2, 3) > 0.0);
    }

    #[test]
    fn mide_disco_sobre_un_archivo_temporal() {
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("x.bin");
        std::fs::write(&ruta, vec![7u8; 80 * MIB]).unwrap();
        let r = medir_disco(&ruta).unwrap();
        assert!(r.secuencial_mb_s > 0.0 && r.aleatoria_4k.iops > 0.0);
    }

    #[test]
    #[ignore = "necesita DEI_MODELO_PRUEBA (OLMoE)"]
    fn techo_de_olmoe() {
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("DEI_MODELO_PRUEBA");
        let t = techo_de_modelo(Path::new(&ruta), 20.0).unwrap();
        assert_eq!((t.expertos, t.expertos_usados), (64, 8));
        assert!(t.bytes_por_token > 5e8 && t.bytes_por_token < 2e9);
    }
}
