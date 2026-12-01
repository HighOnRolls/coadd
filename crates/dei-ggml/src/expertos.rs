// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Prefetch de expertos (T1.32): mapa de bytes de cada experto en el GGUF del bloque, registro
//! barato del ruteo por token (ventana de popularidad) e hilo que lee del disco los expertos mas
//! usados mientras el nodo espera el siguiente paso, para que queden en la cache del sistema.
//!
//! Todo es codigo seguro salvo la lectura del GGUF (FFI de `gguf_*`, igual que `TablaEmbedding`).
//! El prefetch usa lecturas posicionales (`seek_read` en Windows, `read_at` en Linux) y no el mmap
//! de llama.cpp: el crate `llama-cpp-2` no expone la direccion base, y obtenerla exigiria tocar el
//! vendor (ver docs/diseno/prefetch-expertos.md).

use std::collections::VecDeque;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use crate::{ErrorGgml, Liberar, cstring};

/// Franja contigua de un tensor 3D de expertos (`[ne0, ne1, n_expertos]`): el experto `e` ocupa
/// `bytes_por_experto` bytes desde `inicio + e * bytes_por_experto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorExpertos {
    pub capa: usize,
    pub nombre: String,
    /// Offset absoluto en el archivo.
    pub inicio: u64,
    pub bytes_por_experto: u64,
    pub n_expertos: u32,
}

impl TensorExpertos {
    pub fn bytes_totales(&self) -> u64 {
        self.bytes_por_experto * u64::from(self.n_expertos)
    }

    /// `(offset, bytes)` del experto `e`, o None si no existe.
    pub fn rango(&self, e: u32) -> Option<(u64, u64)> {
        (e < self.n_expertos).then(|| {
            (
                self.inicio + u64::from(e) * self.bytes_por_experto,
                self.bytes_por_experto,
            )
        })
    }
}

/// Rangos de bytes de cada experto de cada capa del archivo.
#[derive(Debug, Clone, Default)]
pub struct MapaExpertos {
    tensores: Vec<TensorExpertos>,
}

/// Tensores de expertos fusionados que reconoce el mapa.
const SUFIJOS: [&str; 4] = [
    "ffn_gate_exps.weight",
    "ffn_up_exps.weight",
    "ffn_down_exps.weight",
    "ffn_gate_up_exps.weight",
];

impl MapaExpertos {
    pub fn desde_tensores(tensores: Vec<TensorExpertos>) -> Self {
        MapaExpertos { tensores }
    }

    pub fn tensores(&self) -> &[TensorExpertos] {
        &self.tensores
    }

    pub fn n_capas(&self) -> usize {
        self.tensores.iter().map(|t| t.capa + 1).max().unwrap_or(0)
    }

    /// Rangos `(offset, bytes)` del experto `e` de la capa `capa` (uno por tensor: gate, up, down).
    pub fn rangos(&self, capa: usize, e: u32) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.tensores
            .iter()
            .filter(move |t| t.capa == capa)
            .filter_map(move |t| t.rango(e))
    }

    /// Lee del GGUF `ruta` los tensores `blk.N.ffn_{gate,up,down}_exps.weight`. Verifica que la
    /// franja de un experto (`row_size(tipo, ne0) * ne1`) multiplicada por `n_expertos` es el
    /// tamano del tensor: asi se comprueba que cada experto es contiguo.
    pub fn leer(ruta: &Path) -> Result<MapaExpertos, ErrorGgml> {
        use llama_cpp_sys_2 as sys;
        let err = |m: String| ErrorGgml::Bloque(m);
        let c_ruta = cstring(
            ruta.to_str()
                .ok_or_else(|| err(format!("{} no es UTF-8", ruta.display())))?,
        )?;
        let mut ctx: *mut sys::ggml_context = std::ptr::null_mut();
        // SAFETY: `ctx` es un puntero de salida valido y `c_ruta` termina en NUL.
        let gguf = unsafe {
            sys::gguf_init_from_file(
                c_ruta.as_ptr(),
                sys::gguf_init_params {
                    no_alloc: true,
                    ctx: &raw mut ctx,
                },
            )
        };
        let _liberar = Liberar {
            src: gguf,
            dst: std::ptr::null_mut(),
            ggml: ctx,
        };
        if gguf.is_null() {
            return Err(err(format!("{} no es un GGUF valido", ruta.display())));
        }
        let mut tensores = Vec::new();
        // SAFETY: `gguf` y `ctx` son validos hasta que `_liberar` se destruya; los nombres que
        // devuelve gguf viven en `gguf` y se copian enseguida; del tensor de `ctx` solo se leen
        // campos.
        let n = unsafe { sys::gguf_get_n_tensors(gguf) };
        for i in 0..n {
            // SAFETY: `i < n`; igual que arriba.
            let nombre = unsafe { std::ffi::CStr::from_ptr(sys::gguf_get_tensor_name(gguf, i)) }
                .to_string_lossy()
                .into_owned();
            let Some((capa, sufijo)) = nombre
                .strip_prefix("blk.")
                .and_then(|r| r.split_once('.'))
                .and_then(|(c, s)| Some((c.parse::<usize>().ok()?, s)))
            else {
                continue;
            };
            if !SUFIJOS.contains(&sufijo) {
                continue;
            }
            let c_nombre = cstring(&nombre)?;
            // SAFETY: igual que arriba; `t` se comprueba contra nulo antes de leerlo.
            let (tipo, ne, offset_datos, offset_tensor, tamano) = unsafe {
                let t = sys::ggml_get_tensor(ctx, c_nombre.as_ptr());
                if t.is_null() {
                    return Err(err(format!("{nombre} esta en el GGUF pero no en ggml")));
                }
                (
                    sys::gguf_get_tensor_type(gguf, i),
                    (*t).ne,
                    sys::gguf_get_data_offset(gguf) as u64,
                    sys::gguf_get_tensor_offset(gguf, i) as u64,
                    sys::gguf_get_tensor_size(gguf, i) as u64,
                )
            };
            if ne[3] != 1 || ne[2] <= 0 {
                return Err(err(format!(
                    "{nombre} no es un tensor 3D de expertos: {ne:?}"
                )));
            }
            // SAFETY: funcion pura de ggml sobre un tipo valido.
            let fila = unsafe { sys::ggml_row_size(tipo, ne[0]) } as u64;
            let por_experto = fila * u64::try_from(ne[1]).map_err(|e| err(e.to_string()))?;
            let n_expertos = u32::try_from(ne[2]).map_err(|e| err(e.to_string()))?;
            if por_experto * u64::from(n_expertos) != tamano {
                return Err(err(format!(
                    "{nombre}: {n_expertos} franjas de {por_experto} bytes no suman el tensor ({tamano})"
                )));
            }
            tensores.push(TensorExpertos {
                capa,
                nombre,
                inicio: offset_datos + offset_tensor,
                bytes_por_experto: por_experto,
                n_expertos,
            });
        }
        if tensores.is_empty() {
            return Err(err(format!(
                "{} no tiene tensores de expertos",
                ruta.display()
            )));
        }
        Ok(MapaExpertos { tensores })
    }
}

/// Expertos elegidos en los ultimos `ventana` tokens, por capa.
#[derive(Debug, Clone)]
pub struct VentanaPopularidad {
    ventana: usize,
    capas: Vec<VecDeque<Vec<u32>>>,
}

impl VentanaPopularidad {
    pub fn nueva(n_capas: usize, ventana: usize) -> Self {
        VentanaPopularidad {
            ventana: ventana.max(1),
            capas: vec![VecDeque::new(); n_capas],
        }
    }

    /// Anota los expertos de un token en una capa (capas fuera de rango se ignoran).
    pub fn anotar(&mut self, capa: usize, expertos: &[u32]) {
        let ventana = self.ventana;
        if let Some(c) = self.capas.get_mut(capa) {
            if c.len() == ventana {
                c.pop_front();
            }
            c.push_back(expertos.to_vec());
        }
    }

    /// Los `m` expertos mas frecuentes de la ventana en `capa`, de mayor a menor frecuencia;
    /// en empate, el de id menor (orden determinista).
    pub fn mas_usados(&self, capa: usize, m: usize) -> Vec<u32> {
        let Some(c) = self.capas.get(capa) else {
            return Vec::new();
        };
        let mut ids: Vec<u32> = c.iter().flatten().copied().collect();
        ids.sort_unstable();
        let mut cuentas: Vec<(u32, u32)> = Vec::new();
        for id in ids {
            match cuentas.last_mut() {
                Some((x, n)) if *x == id => *n += 1,
                _ => cuentas.push((id, 1)),
            }
        }
        cuentas.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        cuentas.into_iter().take(m).map(|(id, _)| id).collect()
    }
}

/// Registro compartido entre el callback de ggml (escribe) y el hilo de prefetch (lee).
#[derive(Debug)]
pub struct RegistroRuteo {
    ventana: Mutex<VentanaPopularidad>,
    /// Lecturas de `ffn_moe_topk` que no tenian la forma esperada (se ignoran, sin fallar).
    pub descartados: AtomicU64,
}

impl RegistroRuteo {
    pub fn nuevo(n_capas: usize, ventana: usize) -> Self {
        RegistroRuteo {
            ventana: Mutex::new(VentanaPopularidad::nueva(n_capas, ventana)),
            descartados: AtomicU64::new(0),
        }
    }

    pub fn anotar(&self, capa: usize, expertos: &[u32]) {
        self.ventana
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .anotar(capa, expertos);
    }

    pub fn mas_usados(&self, capa: usize, m: usize) -> Vec<u32> {
        self.ventana
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .mas_usados(capa, m)
    }
}

/// Ventana de popularidad de la spec: 16 tokens.
pub const VENTANA_TOKENS: usize = 16;

/// Bytes por lectura: chico para poder cortar rapido cuando llega el siguiente paso.
const TROZO: usize = 1 << 20;

/// Cuentas del hilo de prefetch, para medir.
#[derive(Debug, Default)]
pub struct EstadisticasPrefetch {
    pub trabajos: AtomicU64,
    pub bytes_leidos: AtomicU64,
    pub trabajos_cortados: AtomicU64,
    pub errores: AtomicU64,
}

/// Registro de ruteo + hilo que trae del disco los `m` expertos mas usados de cada capa.
pub struct Prefetch {
    mapa: Arc<MapaExpertos>,
    registro: Arc<RegistroRuteo>,
    m: usize,
    parar: Arc<AtomicBool>,
    envio: Option<SyncSender<Vec<(u64, u64)>>>,
    hilo: Option<JoinHandle<()>>,
    pub estadisticas: Arc<EstadisticasPrefetch>,
}

#[cfg(windows)]
fn leer_en(f: &File, buf: &mut [u8], pos: u64) -> std::io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(f, buf, pos)
}

#[cfg(unix)]
fn leer_en(f: &File, buf: &mut [u8], pos: u64) -> std::io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(f, buf, pos)
}

fn trabajar(
    archivo: File,
    rx: Receiver<Vec<(u64, u64)>>,
    parar: &AtomicBool,
    est: &EstadisticasPrefetch,
) {
    let mut buf = vec![0u8; TROZO];
    while let Ok(trabajo) = rx.recv() {
        est.trabajos.fetch_add(1, Ordering::Relaxed);
        'rangos: for (inicio, bytes) in trabajo {
            let mut pos = inicio;
            let fin = inicio + bytes;
            while pos < fin {
                if parar.load(Ordering::Relaxed) {
                    est.trabajos_cortados.fetch_add(1, Ordering::Relaxed);
                    break 'rangos;
                }
                let n = usize::try_from(fin - pos).map_or(TROZO, |r| r.min(TROZO));
                match leer_en(&archivo, &mut buf[..n], pos) {
                    Ok(0) => break,
                    Ok(leidos) => {
                        pos += leidos as u64;
                        est.bytes_leidos.fetch_add(leidos as u64, Ordering::Relaxed);
                    }
                    Err(_) => {
                        est.errores.fetch_add(1, Ordering::Relaxed);
                        break;
                    }
                }
            }
        }
    }
}

impl Prefetch {
    /// `ruta`: GGUF del bloque (el mismo que carga llama.cpp); `m`: expertos por capa a traer.
    pub fn nuevo(ruta: &Path, m: usize) -> Result<Prefetch, ErrorGgml> {
        let mapa = Arc::new(MapaExpertos::leer(ruta)?);
        let registro = Arc::new(RegistroRuteo::nuevo(mapa.n_capas(), VENTANA_TOKENS));
        let archivo = File::open(ruta).map_err(|e| ErrorGgml::Bloque(e.to_string()))?;
        let (tx, rx) = sync_channel(1);
        let parar = Arc::new(AtomicBool::new(false));
        let estadisticas = Arc::new(EstadisticasPrefetch::default());
        let (p, e) = (parar.clone(), estadisticas.clone());
        let hilo = std::thread::Builder::new()
            .name("dei-prefetch".into())
            .spawn(move || trabajar(archivo, rx, &p, &e))
            .map_err(|e| ErrorGgml::Bloque(e.to_string()))?;
        Ok(Prefetch {
            mapa,
            registro,
            m,
            parar,
            envio: Some(tx),
            hilo: Some(hilo),
            estadisticas,
        })
    }

    /// Para `abrir_bloque_con`: el callback de ggml anota aca el ruteo.
    pub fn registro(&self) -> Arc<RegistroRuteo> {
        self.registro.clone()
    }

    /// Antes de calcular un paso: corta el trabajo en curso (el disco es del calculo).
    pub fn detener(&self) {
        self.parar.store(true, Ordering::Relaxed);
    }

    /// Rangos a traer ahora: los `m` mas usados de cada capa, ordenados por offset (lectura
    /// secuencial en lo posible).
    pub fn rangos_a_traer(&self) -> Vec<(u64, u64)> {
        let mut r: Vec<(u64, u64)> = (0..self.mapa.n_capas())
            .flat_map(|capa| {
                self.registro
                    .mas_usados(capa, self.m)
                    .into_iter()
                    .flat_map(move |e| self.mapa.rangos(capa, e))
                    .collect::<Vec<_>>()
            })
            .collect();
        r.sort_unstable();
        r
    }

    /// Despues de responder un paso: pide al hilo traer los expertos. Si el hilo sigue ocupado con
    /// el pedido anterior, este se descarta (best effort).
    pub fn disparar(&self) {
        if self.m == 0 {
            return;
        }
        self.parar.store(false, Ordering::Relaxed);
        if let Some(tx) = &self.envio {
            let _ = tx.try_send(self.rangos_a_traer());
        }
    }
}

impl Drop for Prefetch {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        self.envio = None;
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn tensor(capa: usize, inicio: u64, por: u64, n: u32) -> TensorExpertos {
        TensorExpertos {
            capa,
            nombre: format!("blk.{capa}.t"),
            inicio,
            bytes_por_experto: por,
            n_expertos: n,
        }
    }

    #[test]
    fn rangos_de_un_tensor_son_contiguos_y_cubren_todo() {
        let t = tensor(0, 1000, 64, 8);
        let mut esperado = t.inicio;
        for e in 0..8 {
            let (o, b) = t.rango(e).unwrap();
            assert_eq!(o, esperado);
            esperado += b;
        }
        assert_eq!(esperado, t.inicio + t.bytes_totales());
        assert_eq!(t.rango(8), None);
    }

    #[test]
    fn el_mapa_da_un_rango_por_tensor_de_la_capa() {
        let m = MapaExpertos::desde_tensores(vec![
            tensor(0, 0, 10, 4),
            tensor(0, 40, 20, 4),
            tensor(1, 120, 10, 4),
        ]);
        assert_eq!(m.n_capas(), 2);
        assert_eq!(m.rangos(0, 2).collect::<Vec<_>>(), vec![(20, 10), (80, 20)]);
        assert_eq!(m.rangos(1, 0).collect::<Vec<_>>(), vec![(120, 10)]);
        assert_eq!(m.rangos(1, 4).count(), 0);
        assert_eq!(m.rangos(2, 0).count(), 0);
    }

    #[test]
    fn la_ventana_cuenta_y_olvida() {
        let mut v = VentanaPopularidad::nueva(2, 3);
        v.anotar(0, &[1, 2]);
        v.anotar(0, &[2, 3]);
        v.anotar(0, &[2, 1]);
        // 2 x3, 1 x2, 3 x1
        assert_eq!(v.mas_usados(0, 2), vec![2, 1]);
        assert_eq!(v.mas_usados(0, 10), vec![2, 1, 3]);
        // el cuarto token empuja afuera al primero ([1, 2]): quedan 3 x3, 2 x2, 1 x1
        v.anotar(0, &[3, 3]);
        assert_eq!(v.mas_usados(0, 2), vec![3, 2]);
        assert!(v.mas_usados(1, 4).is_empty());
        assert!(v.mas_usados(9, 4).is_empty());
        v.anotar(9, &[1]); // fuera de rango: se ignora
    }

    #[test]
    fn empate_se_resuelve_por_id_menor() {
        let mut v = VentanaPopularidad::nueva(1, 4);
        v.anotar(0, &[7, 5, 6]);
        assert_eq!(v.mas_usados(0, 2), vec![5, 6]);
    }

    #[test]
    fn el_hilo_lee_los_rangos_pedidos_y_corta_al_detener() {
        let dir = std::env::temp_dir().join(format!("dei-t132-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("datos.bin");
        std::fs::write(&ruta, vec![7u8; 3 * TROZO]).unwrap();
        let est = Arc::new(EstadisticasPrefetch::default());
        let parar = Arc::new(AtomicBool::new(false));
        let (tx, rx) = sync_channel(1);
        let (p, e) = (parar.clone(), est.clone());
        let archivo = File::open(&ruta).unwrap();
        let h = std::thread::spawn(move || trabajar(archivo, rx, &p, &e));
        tx.send(vec![(0, 100), (TROZO as u64, 50)]).unwrap();
        drop(tx);
        h.join().unwrap();
        assert_eq!(est.bytes_leidos.load(Ordering::Relaxed), 150);
        assert_eq!(est.trabajos_cortados.load(Ordering::Relaxed), 0);
        // con `parar` activo no lee nada
        let est2 = Arc::new(EstadisticasPrefetch::default());
        let (tx, rx) = sync_channel(1);
        let archivo = File::open(&ruta).unwrap();
        let (p, e) = (Arc::new(AtomicBool::new(true)), est2.clone());
        let h = std::thread::spawn(move || trabajar(archivo, rx, &p, &e));
        tx.send(vec![(0, 100)]).unwrap();
        drop(tx);
        h.join().unwrap();
        assert_eq!(est2.bytes_leidos.load(Ordering::Relaxed), 0);
        assert_eq!(est2.trabajos_cortados.load(Ordering::Relaxed), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
