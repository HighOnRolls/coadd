// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.5: tope de RAM del dueño. Windows: Job Object con limite de memoria comprometida y
//! maximo duro de working set; Linux: solo informa y avisa (sin limite duro, pendiente).
//! En los dos, un vigia mide la memoria residente cada segundo y avisa si pasa el tope.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

/// Memoria privada fija de un nodo con bloque cargado y una sesion (T2.18: 0,5-0,6 GB medidos).
pub const BASE_PRIVADA_BYTES: u64 = 640 * 1024 * 1024;

/// KV por token y por capa en f16 de Qwen3-30B-A3B (4 cabezas KV x 128 x K y V x 2 bytes).
/// Es una estimacion para ese modelo; con otro hay que leerlo del GGUF (pendiente).
pub const KV_BYTES_POR_TOKEN_CAPA: u64 = 2048;

#[derive(Debug, thiserror::Error)]
pub enum ErrorTope {
    #[error("el tope de RAM debe ser un numero positivo de GB, no {0}")]
    Invalido(f64),
    #[error("{llamada} fallo con el error de Windows {codigo}")]
    Windows { llamada: &'static str, codigo: u32 },
    #[error(
        "el tope de {tope:.1} GB no alcanza para el bloque {bloque}: hace falta {necesario:.1} GB"
    )]
    NoAlcanza {
        tope: f64,
        bloque: String,
        necesario: f64,
    },
}

/// Memoria que el proceso ve de si mismo, en bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoriaProceso {
    /// Working set (Windows) o RSS (Linux).
    pub residente: u64,
    /// Bytes privados (Windows); en Linux no se informa y vale 0.
    pub privada: u64,
}

/// Que se pudo aplicar de los dos mecanismos duros (Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aplicado {
    pub limite_comprometido: bool,
    pub maximo_working_set: bool,
}

pub fn bytes_de_gb(gb: f64) -> Result<u64, ErrorTope> {
    if !gb.is_finite() || gb <= 0.0 {
        return Err(ErrorTope::Invalido(gb));
    }
    Ok((gb * GB) as u64)
}

/// Rechaza un bloque cuya memoria privada (base + KV del contexto) no entra en el tope.
/// El tamano del bloque no cuenta: sus paginas se releen del disco (decision del 4/12).
pub fn comprobar_bloque(
    tope_bytes: u64,
    nombre: &str,
    capas: u32,
    contexto: u32,
) -> Result<(), ErrorTope> {
    let necesario =
        BASE_PRIVADA_BYTES + u64::from(capas) * u64::from(contexto) * KV_BYTES_POR_TOKEN_CAPA;
    if necesario > tope_bytes {
        return Err(ErrorTope::NoAlcanza {
            tope: tope_bytes as f64 / GB,
            bloque: nombre.to_string(),
            necesario: necesario as f64 / GB,
        });
    }
    Ok(())
}

/// Tope aplicado al proceso (0 = ninguno); lo lee `prefetch` (T3.11).
static TOPE_APLICADO: AtomicU64 = AtomicU64::new(0);

/// Tope de RAM aplicado a este proceso, en bytes.
pub fn tope_bytes() -> Option<u64> {
    Some(TOPE_APLICADO.load(Ordering::Relaxed)).filter(|&t| t > 0)
}

/// Aplica el tope al proceso actual y lanza el vigia. Devuelve que mecanismos duros quedaron.
/// Los que fallan se avisan por `stderr` y no impiden seguir (queda el vigia).
pub fn aplicar(tope_gb: f64) -> Result<Aplicado, ErrorTope> {
    let tope = bytes_de_gb(tope_gb)?;
    TOPE_APLICADO.store(tope, Ordering::Relaxed);
    let aplicado = plataforma::aplicar(tope);
    eprintln!(
        "tope de RAM {tope_gb} GB: limite comprometido={} maximo working set={}",
        aplicado.limite_comprometido, aplicado.maximo_working_set
    );
    std::thread::spawn(move || vigia(tope));
    Ok(aplicado)
}

fn vigia(tope: u64) {
    let mut excedido = false;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let Some(m) = plataforma::memoria() else {
            return;
        };
        let pasa = m.residente > tope;
        if pasa && !excedido {
            eprintln!(
                "AVISO: la memoria residente ({:.2} GB) paso el tope de {:.2} GB",
                m.residente as f64 / GB,
                tope as f64 / GB
            );
        }
        excedido = pasa;
    }
}

/// T3.15: mete este proceso en un Job Object con `KILL_ON_JOB_CLOSE`. Los hijos que lance despues lo
/// heredan, y si el proceso muere a la fuerza (Administrador de tareas, `Stop-Process -Force`) Windows
/// cierra el job y mata a los hijos. `true` si quedo aplicado; en otras plataformas no hace nada.
pub fn matar_hijos_al_morir() -> bool {
    plataforma::matar_hijos_al_morir()
}

/// Memoria actual del proceso (None si la plataforma no la informa).
pub fn memoria() -> Option<MemoriaProceso> {
    plataforma::memoria()
}

#[cfg(windows)]
mod plataforma {
    use super::{Aplicado, MemoriaProceso};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // QUOTA_LIMITS_HARDWS_MIN_DISABLE (2) | QUOTA_LIMITS_HARDWS_MAX_ENABLE (4)
    const HARDWS: u32 = 2 | 4;

    fn aviso(llamada: &str) {
        // SAFETY: GetLastError no tiene precondiciones.
        let codigo = unsafe { GetLastError() };
        eprintln!("AVISO: {llamada} fallo con el error de Windows {codigo}");
    }

    pub fn aplicar(tope: u64) -> Aplicado {
        let mut r = Aplicado {
            limite_comprometido: false,
            maximo_working_set: false,
        };
        // SAFETY: llamadas de Win32 con punteros a locales validos; el handle del job se deja
        // abierto a proposito (el limite vale mientras el proceso viva) y se cierra si falla.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                aviso("CreateJobObjectW");
            } else {
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
                info.ProcessMemoryLimit = tope as usize;
                let ok = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&info).cast(),
                    std::mem::size_of_val(&info) as u32,
                );
                if ok == 0 {
                    aviso("SetInformationJobObject");
                    CloseHandle(job);
                } else if AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
                    aviso("AssignProcessToJobObject");
                    CloseHandle(job);
                } else {
                    r.limite_comprometido = true;
                }
            }
            // minimo chico (64 MB) para no exigir privilegios; maximo duro = tope.
            if SetProcessWorkingSetSizeEx(GetCurrentProcess(), 64 << 20, tope as usize, HARDWS) == 0
            {
                aviso("SetProcessWorkingSetSizeEx");
            } else {
                r.maximo_working_set = true;
            }
        }
        r
    }

    pub fn matar_hijos_al_morir() -> bool {
        // SAFETY: llamadas de Win32 con punteros a locales validos; el handle del job se deja abierto
        // a proposito (al morir el proceso Windows lo cierra y mata a los procesos del job) y se
        // cierra si algo falla.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                aviso("CreateJobObjectW");
                return false;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of_val(&info) as u32,
            ) == 0
            {
                aviso("SetInformationJobObject");
                CloseHandle(job);
                return false;
            }
            if AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
                aviso("AssignProcessToJobObject");
                CloseHandle(job);
                return false;
            }
            true
        }
    }

    pub fn memoria() -> Option<MemoriaProceso> {
        // SAFETY: `c` es una estructura local con `cb` correcto; GetProcessMemoryInfo solo
        // escribe dentro de ella (la version EX empieza igual que PROCESS_MEMORY_COUNTERS).
        unsafe {
            let mut c: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let ok = GetProcessMemoryInfo(
                GetCurrentProcess(),
                std::ptr::from_mut(&mut c).cast::<PROCESS_MEMORY_COUNTERS>(),
                c.cb,
            );
            (ok != 0).then_some(MemoriaProceso {
                residente: c.WorkingSetSize as u64,
                privada: c.PrivateUsage as u64,
            })
        }
    }
}

#[cfg(not(windows))]
mod plataforma {
    use super::{Aplicado, MemoriaProceso};

    // Pendiente (T3.5): sin limite duro en Linux; solo se informa y avisa.
    pub fn aplicar(_tope: u64) -> Aplicado {
        Aplicado {
            limite_comprometido: false,
            maximo_working_set: false,
        }
    }

    pub fn matar_hijos_al_morir() -> bool {
        false
    }

    pub fn memoria() -> Option<MemoriaProceso> {
        let s = std::fs::read_to_string("/proc/self/statm").ok()?;
        let paginas: u64 = s.split_whitespace().nth(1)?.parse().ok()?;
        // shortcut: pagina de 4 KiB fija, subir a sysconf si aparece una plataforma distinta.
        Some(MemoriaProceso {
            residente: paginas * 4096,
            privada: 0,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn rechaza_tope_invalido() {
        assert!(bytes_de_gb(0.0).is_err());
        assert!(bytes_de_gb(f64::NAN).is_err());
        assert_eq!(bytes_de_gb(1.0).unwrap(), 1 << 30);
    }

    #[test]
    fn bloque_que_no_entra_da_mensaje_claro() {
        let tope = bytes_de_gb(0.5).unwrap();
        let e = comprobar_bloque(tope, "18-47", 30, 2048)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("el tope de 0.5 GB no alcanza para el bloque 18-47"),
            "{e}"
        );
        assert!(comprobar_bloque(bytes_de_gb(10.0).unwrap(), "18-47", 30, 2048).is_ok());
    }

    #[test]
    fn memoria_del_proceso_se_informa() {
        let m = memoria().unwrap();
        assert!(m.residente > 0);
    }
}
