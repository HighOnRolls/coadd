// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei-app.exe` (T3.8): lo mismo que `dei app`, pero sin ventana de consola.
//! Los avisos y errores van a `<carpeta de datos>\dei-app.log`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

use clap::Parser;
use dei_cli::app::{OpcionesApp, avisar, crear_acceso, ejecutar};
use dei_cli::invitacion::carpeta_datos;

#[derive(Parser)]
#[command(name = "dei-app", about = "Coadd: pagina local, sin consola")]
struct Opciones {
    /// Puerto de la pagina.
    #[arg(long, default_value_t = 8140)]
    puerto: u16,
    /// Carpeta de datos (por defecto %LOCALAPPDATA%\Coadd).
    #[arg(long)]
    carpeta: Option<PathBuf>,
    /// No abrir el navegador (para pruebas).
    #[arg(long)]
    sin_navegador: bool,
    /// Crea el acceso directo "Coadd" en el Escritorio y el menu Inicio, y sale.
    #[arg(long)]
    crear_acceso: bool,
}

fn principal(o: Opciones) -> Result<(), String> {
    if o.crear_acceso {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        return crear_acceso(&exe, None);
    }
    // T3.15: si dei-app muere a la fuerza, Windows mata al nodo hijo (no queda huerfano ni traba el .exe).
    dei_ggml::tope_ram::matar_hijos_al_morir();
    ejecutar(OpcionesApp {
        puerto: o.puerto,
        carpeta: o.carpeta,
        sin_navegador: o.sin_navegador,
    })
}

fn main() -> std::process::ExitCode {
    // Sin consola, clap no tiene donde imprimir sus errores: se registran en el log.
    let o = match Opciones::try_parse() {
        Ok(o) => o,
        Err(e) => {
            if let Ok(c) = carpeta_datos(None) {
                avisar(&c, &e.to_string());
            }
            return std::process::ExitCode::from(2);
        }
    };
    let carpeta = carpeta_datos(o.carpeta.as_deref());
    match principal(o) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(m) => {
            if let Ok(c) = carpeta {
                avisar(&c, &format!("error: {m}"));
            }
            std::process::ExitCode::FAILURE
        }
    }
}
