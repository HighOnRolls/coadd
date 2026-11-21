// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unica puerta a llama.cpp/ggml. Unico crate del workspace con `unsafe` permitido.

use std::ffi::CStr;

use llama_cpp_2::llama_backend::LlamaBackend;

/// Motor de llama.cpp: mantiene vivo el backend mientras exista.
pub struct Motor {
    _backend: LlamaBackend,
}

#[derive(Debug, thiserror::Error)]
pub enum ErrorGgml {
    #[error("no se pudo iniciar el motor de llama.cpp: {0}")]
    Inicio(String),
}

impl Motor {
    /// Inicia el backend de llama.cpp. Llamar una sola vez por proceso.
    pub fn iniciar() -> Result<Motor, ErrorGgml> {
        let _backend = LlamaBackend::init().map_err(|e| ErrorGgml::Inicio(e.to_string()))?;
        Ok(Motor { _backend })
    }

    /// Texto con la info del sistema que reporta llama.cpp (CPU, extensiones SIMD, backends).
    pub fn info_sistema(&self) -> String {
        // SAFETY: llama_print_system_info no recibe argumentos y devuelve un puntero a un
        // buffer estatico terminado en NUL, valido durante todo el proceso; se copia enseguida.
        unsafe {
            let ptr = llama_cpp_sys_2::llama_print_system_info();
            if ptr.is_null() {
                return String::new();
            }
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn el_motor_inicia_y_reporta_info() {
        let motor = Motor::iniciar().expect("el motor debe iniciar");
        assert!(!motor.info_sistema().trim().is_empty());
    }
}
