// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.15: consultas al sistema por la API de Windows en vez de lanzar `powershell`/`tasklist`
//! (cada proceso hijo de uno sin consola abre una ventana si no lleva `CREATE_NO_WINDOW`).

use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW,
    RegSetKeyValueW,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, SetThreadPriority,
    THREAD_PRIORITY_BELOW_NORMAL,
};

/// (total, disponible) de RAM fisica en bytes.
pub fn ram_fisica() -> Option<(u64, u64)> {
    // SAFETY: `m` es local con `dwLength` correcto; GlobalMemoryStatusEx solo escribe dentro de ella.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut m) != 0).then_some((m.ullTotalPhys, m.ullAvailPhys))
    }
}

/// Memoria residente (working set) del proceso `pid`, en bytes.
pub fn memoria_de_proceso(pid: u32) -> Option<u64> {
    // SAFETY: el handle se abre y se cierra aca; `c` es local con `cb` correcto.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = GetProcessMemoryInfo(h, &mut c, c.cb);
        CloseHandle(h);
        (ok != 0).then_some(c.WorkingSetSize as u64)
    }
}

/// Bytes libres para el usuario en el disco de `ruta` (que tiene que existir).
pub fn espacio_libre(ruta: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let ancha: Vec<u16> = ruta.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut libre = 0u64;
    // SAFETY: `ancha` termina en 0 y vive durante la llamada; los otros dos punteros son nulos (opcionales).
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            ancha.as_ptr(),
            &mut libre,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(libre)
}

/// K4: baja la prioridad del hilo que llama (los hilos de calculo que cree despues la heredan
/// solo si el SO lo hace; el trabajo del hilo propio queda por debajo del resto de la PC).
pub fn bajar_prioridad_hilo() {
    // SAFETY: `GetCurrentThread` devuelve un pseudo-handle del hilo actual, que no se cierra.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

fn ancha(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// R1: valor de texto `nombre` de `HKCU\subclave`, o `None` si no existe (reemplaza `reg query`).
pub fn hkcu_leer(subclave: &str, nombre: &str) -> Option<String> {
    let (sub, nom) = (ancha(subclave), ancha(nombre));
    let mut bytes = 0u32;
    // SAFETY: `sub` y `nom` terminan en 0 y viven durante la llamada; con `pvdata` nulo solo se
    // escribe `bytes` (el tamano necesario).
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            nom.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
    let mut cap = (buf.len() * 2) as u32;
    // SAFETY: `buf` tiene `cap` bytes reales; RegGetValueW escribe como mucho `cap` y actualiza `cap`.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            nom.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut cap,
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

/// R1: escribe el valor de texto `nombre` en `HKCU\subclave` (la crea si falta; reemplaza `reg add`).
pub fn hkcu_escribir(subclave: &str, nombre: &str, valor: &str) -> Result<(), String> {
    let (sub, nom, val) = (ancha(subclave), ancha(nombre), ancha(valor));
    // SAFETY: las tres cadenas terminan en 0 y viven durante la llamada; `cbdata` es el largo en
    // bytes de `val` con su terminador, como pide REG_SZ.
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            nom.as_ptr(),
            REG_SZ,
            val.as_ptr().cast(),
            (val.len() * 2) as u32,
        )
    };
    if r == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("registro de Windows: error {r}"))
    }
}

/// R1: borra el valor `nombre` de `HKCU\subclave`; que no exista no es error (reemplaza `reg delete /v`).
pub fn hkcu_borrar_valor(subclave: &str, nombre: &str) -> Result<(), String> {
    let (sub, nom) = (ancha(subclave), ancha(nombre));
    // SAFETY: las dos cadenas terminan en 0 y viven durante la llamada.
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), nom.as_ptr()) };
    if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("registro de Windows: error {r}"))
    }
}

/// R1: borra la subclave `HKCU\subclave` con todo lo que tiene (limpieza de pruebas).
pub fn hkcu_borrar_clave(subclave: &str) {
    let sub = ancha(subclave);
    // SAFETY: `sub` termina en 0 y vive durante la llamada.
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, sub.as_ptr());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas_registro {
    use super::*;

    #[test]
    fn registro_escribe_lee_y_borra() {
        let k = format!(r"Software\Coadd-prueba-r1-{}", std::process::id());
        let orden = r#""C:\a b\x.exe" --puerto 1 ñ"#;
        assert_eq!(hkcu_leer(&k, "v"), None);
        hkcu_escribir(&k, "v", orden).unwrap();
        assert_eq!(hkcu_leer(&k, "v").as_deref(), Some(orden));
        hkcu_borrar_valor(&k, "v").unwrap();
        assert_eq!(hkcu_leer(&k, "v"), None);
        hkcu_borrar_valor(&k, "v").unwrap();
        hkcu_borrar_clave(&k);
    }
}
