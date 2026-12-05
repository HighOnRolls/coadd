// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! E3c: lectura en lote de los expertos elegidos. Cuando el callback de ggml ve el top-k del
//! router de una capa (antes de que corra la capa de expertos), pide al sistema operativo, de un
//! solo llamado, las franjas gate/up/down de cada experto elegido (`PrefetchVirtualMemory` en
//! Windows, `madvise(MADV_WILLNEED)` en Linux) sobre el mapeo del bloque, para que el disco lea
//! franjas grandes en paralelo y no trozos chicos con profundidad de cola 1.
//!
//! La direccion base del mapeo no la expone `llama-cpp-2`: se deduce de un tensor de expertos que
//! el callback ve en el grafo (`data - offset en el archivo`). Solo se usa si esa memoria es un
//! mapeo de archivo (no una copia en el heap por el repack).

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};

use crate::expertos::MapaExpertos;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoLote {
    No = 0,
    /// Expertos elegidos de la capa que esta por correr.
    Capa = 1,
    /// Ademas, los mismos ids en la capa siguiente (especulativo).
    Siguiente = 2,
}

static MODO: AtomicU8 = AtomicU8::new(0);

/// Fija el modo para los bloques que se abran despues.
pub fn fijar_modo(modo: ModoLote) {
    MODO.store(modo as u8, Ordering::Relaxed);
}

pub fn modo_actual() -> ModoLote {
    match MODO.load(Ordering::Relaxed) {
        1 => ModoLote::Capa,
        2 => ModoLote::Siguiente,
        _ => ModoLote::No,
    }
}

#[derive(Debug, Default)]
pub struct EstadisticasLote {
    pub pedidos: AtomicU64,
    pub rangos: AtomicU64,
    pub bytes: AtomicU64,
    pub fallos: AtomicU64,
}

pub struct Lote {
    mapa: MapaExpertos,
    siguiente: bool,
    /// Direccion del byte 0 del archivo en memoria; 0 = todavia no se conoce.
    base: AtomicUsize,
    /// La memoria de los expertos no es un mapeo de archivo: no se pide nada.
    invalido: AtomicBool,
    pub estadisticas: EstadisticasLote,
}

impl Lote {
    pub fn nuevo(mapa: MapaExpertos, modo: ModoLote) -> Option<Lote> {
        (modo != ModoLote::No).then(|| Lote {
            mapa,
            siguiente: modo == ModoLote::Siguiente,
            base: AtomicUsize::new(0),
            invalido: AtomicBool::new(false),
            estadisticas: EstadisticasLote::default(),
        })
    }

    /// El callback vio el tensor de expertos `nombre` en la direccion `datos`.
    pub fn aprender(&self, nombre: &str, datos: usize) {
        if self.base.load(Ordering::Relaxed) != 0 || self.invalido.load(Ordering::Relaxed) {
            return;
        }
        let Some(t) = self.mapa.tensores().iter().find(|t| t.nombre == nombre) else {
            return;
        };
        let base = datos.wrapping_sub(t.inicio as usize);
        if es_mapeo_de_archivo(datos) {
            self.base.store(base, Ordering::Relaxed);
            eprintln!("lote-expertos: base del mapeo aprendida de {nombre}");
        } else {
            self.invalido.store(true, Ordering::Relaxed);
            eprintln!("lote-expertos: los expertos no estan en un mapeo de archivo; se apaga");
        }
    }

    /// Pide la lectura de los expertos `ids` de la capa `capa` (y de la siguiente, si
    /// corresponde). Best effort: un fallo solo se cuenta.
    pub fn pedir(&self, capa: usize, ids: &[u32]) {
        let base = self.base.load(Ordering::Relaxed);
        if base == 0 || ids.is_empty() {
            return;
        }
        let capas = if self.siguiente { 2 } else { 1 };
        let mut r: Vec<(usize, usize)> = (capa..capa + capas)
            .flat_map(|c| ids.iter().flat_map(move |&e| self.mapa.rangos(c, e)))
            .map(|(o, n)| (base.wrapping_add(o as usize), n as usize))
            .collect();
        r.sort_unstable();
        let est = &self.estadisticas;
        est.pedidos.fetch_add(1, Ordering::Relaxed);
        est.rangos.fetch_add(r.len() as u64, Ordering::Relaxed);
        est.bytes
            .fetch_add(r.iter().map(|x| x.1 as u64).sum(), Ordering::Relaxed);
        if !pedir_rangos(&r) {
            est.fallos.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(windows)]
fn es_mapeo_de_archivo(dir: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery};
    // SAFETY: `info` es un buffer de salida valido del tamano que se declara; VirtualQuery acepta
    // cualquier direccion y devuelve 0 si no puede informar.
    unsafe {
        let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let n = VirtualQuery(
            dir as *const _,
            &mut info,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        );
        n != 0 && info.Type == MEM_MAPPED
    }
}

#[cfg(windows)]
fn pedir_rangos(r: &[(usize, usize)]) -> bool {
    use windows_sys::Win32::System::Memory::{PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let v: Vec<WIN32_MEMORY_RANGE_ENTRY> = r
        .iter()
        .map(|&(d, n)| WIN32_MEMORY_RANGE_ENTRY {
            VirtualAddress: d as *mut _,
            NumberOfBytes: n,
        })
        .collect();
    // SAFETY: `v` vive durante la llamada; las direcciones salen del mapeo del bloque y la API
    // solo da una pista de lectura (no accede a la memoria desde este hilo).
    unsafe { PrefetchVirtualMemory(GetCurrentProcess(), v.len(), v.as_ptr(), 0) != 0 }
}

#[cfg(not(windows))]
fn es_mapeo_de_archivo(_dir: usize) -> bool {
    // shortcut: en Linux no se verifica el tipo de memoria; madvise sobre heap es inocuo.
    true
}

#[cfg(not(windows))]
fn pedir_rangos(r: &[(usize, usize)]) -> bool {
    unsafe extern "C" {
        fn madvise(addr: *mut std::ffi::c_void, len: usize, advice: i32) -> i32;
    }
    const MADV_WILLNEED: i32 = 3;
    const PAGINA: usize = 4096;
    let mut ok = true;
    for &(d, n) in r {
        let ini = d & !(PAGINA - 1);
        // SAFETY: madvise(WILLNEED) es solo una pista; con rango no mapeado devuelve error.
        ok &= unsafe { madvise(ini as *mut _, n + (d - ini), MADV_WILLNEED) } == 0;
    }
    ok
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::expertos::TensorExpertos;

    fn mapa() -> MapaExpertos {
        let t = |capa: usize, nombre: &str, inicio: u64| TensorExpertos {
            capa,
            nombre: nombre.into(),
            inicio,
            bytes_por_experto: 100,
            n_expertos: 4,
        };
        MapaExpertos::desde_tensores(vec![
            t(0, "blk.0.ffn_gate_exps.weight", 1000),
            t(1, "blk.1.ffn_gate_exps.weight", 2000),
        ])
    }

    #[test]
    fn modo_no_no_crea_lote() {
        assert!(Lote::nuevo(mapa(), ModoLote::No).is_none());
    }

    #[test]
    fn sin_base_no_pide() {
        let l = Lote::nuevo(mapa(), ModoLote::Capa).unwrap();
        l.pedir(0, &[1]);
        assert_eq!(l.estadisticas.pedidos.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn pide_la_capa_y_la_siguiente_ordenado() {
        // Direcciones falsas: solo se cuentan los pedidos, no se valida la llamada al sistema.
        let l = Lote::nuevo(mapa(), ModoLote::Siguiente).unwrap();
        l.base.store(1 << 40, Ordering::Relaxed);
        l.pedir(0, &[3, 1]);
        let e = &l.estadisticas;
        assert_eq!(e.pedidos.load(Ordering::Relaxed), 1);
        assert_eq!(e.rangos.load(Ordering::Relaxed), 4); // 2 expertos x 2 capas
        assert_eq!(e.bytes.load(Ordering::Relaxed), 400);
        // la capa 1 no existe tras la ultima: solo la capa 1 del mapa
        l.pedir(1, &[0]);
        assert_eq!(e.rangos.load(Ordering::Relaxed), 5);
    }
}
