// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Modulos de DEI: los comparten `dei` (main.rs) y `dei-app` (src/bin/dei-app.rs).

// Los modulos eran privados de main.rs; al hacerlos `pub` solo para que `dei` y `dei-app` los compartan,
// algunos tipos internos quedan "mas privados" que sus metodos. No es una API publica.
#![allow(private_interfaces)]

use std::path::Path;

use dei_ggml::{Modelo, Motor, PoliticaFlash};

pub mod analisis;
pub mod api;
pub mod app;
pub mod automatico;
pub mod bajar;
pub mod bench;
pub mod bloque;
pub mod catalogo;
pub mod conversaciones;
pub mod crear;
pub mod equipo;
pub mod espacio;
pub mod estimador;
pub mod generar;
pub mod invitacion;
pub mod manifiesto;
pub mod muestreo;
pub mod nodo;
pub mod plan;
pub mod planificar;
pub mod recepcionista;
pub mod red;
pub mod referencia;
pub mod relay;
pub mod respaldo;
pub mod rutas;
pub mod servir;
pub mod simulador;
pub mod transferencia;
pub mod trazar;
pub mod usuario;

pub const PROMPT_POR_DEFECTO: &str = "The three most important ideas in distributed computing are";

/// Hilos que se le pasan a llama.cpp: los pedidos, o los nucleos fisicos si se pidio 0.
/// llama.cpp con 0 usa un 4 fijo (`GGML_DEFAULT_N_THREADS`), no los nucleos del equipo.
pub fn hilos_efectivos(pedidos: u32) -> u32 {
    if pedidos > 0 {
        pedidos
    } else {
        u32::try_from(num_cpus::get_physical()).unwrap_or(1).max(1)
    }
}

pub fn iniciar_motor(verbose: bool) -> Result<Motor, String> {
    let mut motor = Motor::iniciar().map_err(|e| e.to_string())?;
    if !verbose {
        motor.silenciar_logs();
    }
    Ok(motor)
}

/// Como `iniciar_motor`, y deja en el log la configuracion del repack de pesos (T1.31).
pub fn iniciar_motor_repack(
    verbose: bool,
    sin_repack: bool,
    flash_attn: PoliticaFlash,
) -> Result<Motor, String> {
    let motor = iniciar_motor(verbose)?;
    motor.sin_repack(sin_repack);
    motor.flash_attn(flash_attn);
    eprintln!("configuracion: {}", texto_repack(sin_repack));
    eprintln!("configuracion: flash_attn={}", flash_attn.texto());
    Ok(motor)
}

pub fn texto_repack(sin_repack: bool) -> &'static str {
    if sin_repack {
        "repack=apagado (--sin-repack)"
    } else {
        "repack=encendido"
    }
}

pub fn cargar(motor: &Motor, ruta: &Path) -> Result<Modelo, String> {
    motor.cargar_modelo(ruta).map_err(|e| e.to_string())
}
