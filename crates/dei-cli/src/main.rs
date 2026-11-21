// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "dei", about = "DEI: inferencia distribuida de expertos")]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Imprime la info del sistema que reporta llama.cpp.
    Info,
    /// Verifica que un archivo sea GGUF y muestra su version.
    Verificar { ruta: PathBuf },
}

fn main() -> ExitCode {
    match Cli::parse().comando {
        Comando::Info => match dei_ggml::Motor::iniciar() {
            Ok(motor) => {
                println!("{}", motor.info_sistema());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        Comando::Verificar { ruta } => match dei_carga::validar_gguf(&ruta) {
            Ok(version) => {
                println!("GGUF válido, versión {version}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
    }
}
