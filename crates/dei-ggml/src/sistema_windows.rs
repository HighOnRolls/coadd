// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.15: consultas al sistema por la API de Windows en vez de lanzar `powershell`/`tasklist`
//! (cada proceso hijo de uno sin consola abre una ventana si no lleva `CREATE_NO_WINDOW`).

use std::path::Path;

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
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
