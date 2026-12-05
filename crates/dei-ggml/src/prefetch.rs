// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.11: prefetch del mapeo del bloque. llama.cpp pide por defecto leer el archivo entero por
//! adelantado al mapearlo; en Windows eso infla la memoria comprometida y el archivo de
//! paginacion (T2.18, T3.5b). El parche de `vendor/llama-cpp-sys-2` lo apaga con `LLAMA_PREFETCH=0`.

use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicU8, Ordering};

const GB: u64 = 1024 * 1024 * 1024;
/// Margen que `auto` deja libre antes de permitir el prefetch.
const MARGEN_AUTO: u64 = 2 * GB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoPrefetch {
    Auto,
    Si,
    No,
}

impl FromStr for ModoPrefetch {
    type Err = String;
    fn from_str(t: &str) -> Result<Self, String> {
        match t {
            "auto" => Ok(Self::Auto),
            "si" => Ok(Self::Si),
            "no" => Ok(Self::No),
            _ => Err(format!("--prefetch {t}: tiene que ser auto, si o no")),
        }
    }
}

static MODO: AtomicU8 = AtomicU8::new(0);

/// Fija el modo para todas las cargas siguientes del proceso.
pub fn fijar_modo(modo: ModoPrefetch) {
    MODO.store(modo as u8, Ordering::Relaxed);
}

fn modo_actual() -> ModoPrefetch {
    match MODO.load(Ordering::Relaxed) {
        1 => ModoPrefetch::Si,
        2 => ModoPrefetch::No,
        _ => ModoPrefetch::Auto,
    }
}

/// Decide si se hace prefetch. `auto`: no si el bloque no entra en la memoria disponible menos
/// 2 GB, o si hay tope y el bloque es mayor que el tope; sin dato de memoria, como llama.cpp.
pub fn decidir(
    modo: ModoPrefetch,
    bloque: u64,
    disponible: Option<u64>,
    tope: Option<u64>,
) -> bool {
    match modo {
        ModoPrefetch::Si => true,
        ModoPrefetch::No => false,
        ModoPrefetch::Auto => {
            let no_entra = disponible.is_some_and(|d| bloque > d.saturating_sub(MARGEN_AUTO));
            let pasa_tope = tope.is_some_and(|t| bloque > t);
            !(no_entra || pasa_tope)
        }
    }
}

/// Memoria fisica disponible ahora, en bytes (None si la plataforma no la informa).
pub fn memoria_disponible() -> Option<u64> {
    plataforma::disponible()
}

/// Decide y deja el resultado en `LLAMA_PREFETCH` para la proxima carga con mmap.
pub(crate) fn preparar(ruta: &Path) {
    let bloque = std::fs::metadata(ruta).map_or(0, |m| m.len());
    let (modo, disponible) = (modo_actual(), memoria_disponible());
    let hacer = decidir(modo, bloque, disponible, crate::tope_ram::tope_bytes());
    eprintln!(
        "prefetch del mapeo: {} (modo {modo:?}, bloque {:.1} GB, disponible {})",
        if hacer { "si" } else { "no" },
        bloque as f64 / GB as f64,
        disponible.map_or("?".to_string(), |d| format!(
            "{:.1} GB",
            d as f64 / GB as f64
        )),
    );
    // SAFETY: se fija antes de cargar y la variable solo la lee el parche de llama.cpp al mapear;
    // las cargas de un proceso son seriales (un hilo cargador) y el valor es siempre "0" o "1".
    unsafe { std::env::set_var("LLAMA_PREFETCH", if hacer { "1" } else { "0" }) };
}

#[cfg(windows)]
mod plataforma {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub fn disponible() -> Option<u64> {
        // SAFETY: MEMORYSTATUSEX se inicializa a ceros y dwLength lo exige la API antes de llamar.
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut m) != 0).then_some(m.ullAvailPhys)
        }
    }
}

#[cfg(not(windows))]
mod plataforma {
    pub fn disponible() -> Option<u64> {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb: u64 = t
            .lines()
            .find_map(|l| l.strip_prefix("MemAvailable:"))?
            .trim()
            .trim_end_matches("kB")
            .trim()
            .parse()
            .ok()?;
        Some(kb * 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_decide_por_memoria_y_tope() {
        let a = ModoPrefetch::Auto;
        assert!(decidir(a, 10 * GB, Some(20 * GB), None));
        assert!(!decidir(a, 10 * GB, Some(11 * GB), None)); // 10 > 11 - 2
        assert!(!decidir(a, 10 * GB, Some(40 * GB), Some(6 * GB))); // bloque > tope
        assert!(decidir(a, 10 * GB, Some(40 * GB), Some(12 * GB)));
        assert!(decidir(a, 10 * GB, None, None));
        assert!(!decidir(a, 1, Some(GB), None)); // disponible - 2 GB satura en 0
    }

    #[test]
    fn si_y_no_ignoran_todo() {
        assert!(decidir(ModoPrefetch::Si, 99 * GB, Some(1), Some(1)));
        assert!(!decidir(ModoPrefetch::No, 1, Some(99 * GB), None));
    }

    #[test]
    fn modo_se_parsea() {
        assert_eq!("no".parse(), Ok(ModoPrefetch::No));
        assert!("xx".parse::<ModoPrefetch>().is_err());
    }

    #[test]
    fn memoria_disponible_se_informa() {
        assert!(memoria_disponible().is_some_and(|d| d > 0));
    }
}
