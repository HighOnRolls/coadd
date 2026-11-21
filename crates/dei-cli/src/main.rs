// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

mod bench;
mod referencia;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use dei_ggml::{Modelo, Motor, OpcionesGeneracion};

const PROMPT_POR_DEFECTO: &str = "The three most important ideas in distributed computing are";

#[derive(Parser)]
#[command(name = "dei", about = "DEI: inferencia distribuida de expertos")]
struct Cli {
    /// Muestra los logs de llama.cpp (por defecto se descartan).
    #[arg(long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Imprime la info del sistema que reporta llama.cpp.
    Info,
    /// Verifica que un archivo sea GGUF y muestra su version.
    Verificar { ruta: PathBuf },
    /// Muestra los datos de arquitectura de un modelo GGUF.
    Modelo { ruta: PathBuf },
    /// Genera el JSON de referencia greedy (tokens, sha256 del modelo, CPU) y lo imprime.
    Referencia {
        ruta: PathBuf,
        /// De donde se bajo el modelo.
        #[arg(long)]
        origen: Option<String>,
        #[arg(long, default_value = PROMPT_POR_DEFECTO)]
        prompt: String,
        #[arg(long = "tokens", default_value_t = 64)]
        tokens: u32,
        /// 0 = lo que decida llama.cpp.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
    },
    /// Mide velocidad (pp512, tg128), RAM y tiempo de carga.
    Bench {
        ruta: PathBuf,
        #[arg(long, default_value_t = 3)]
        repeticiones: u32,
        /// 0 = lo que decida llama.cpp.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
        /// Imprime JSON en vez de tabla.
        #[arg(long)]
        json: bool,
    },
    /// Genera texto de forma determinista (greedy).
    Generar {
        ruta: PathBuf,
        #[arg(long, default_value = PROMPT_POR_DEFECTO)]
        prompt: String,
        #[arg(long = "tokens", default_value_t = 64)]
        tokens: u32,
        /// 0 = lo que decida llama.cpp.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match ejecutar(cli.comando, cli.verbose) {
        Ok(()) => ExitCode::SUCCESS,
        Err(mensaje) => {
            eprintln!("{mensaje}");
            ExitCode::FAILURE
        }
    }
}

fn ejecutar(comando: Comando, verbose: bool) -> Result<(), String> {
    match comando {
        Comando::Info => {
            let motor = iniciar_motor(verbose)?;
            println!("{}", motor.info_sistema());
        }
        Comando::Verificar { ruta } => {
            let version = dei_carga::validar_gguf(&ruta).map_err(|e| e.to_string())?;
            println!("GGUF válido, versión {version}");
        }
        Comando::Modelo { ruta } => {
            let motor = iniciar_motor(verbose)?;
            let modelo = cargar(&motor, &ruta)?;
            let info = modelo.info();
            println!("arquitectura: {}", info.arquitectura);
            println!(
                "parámetros: {:.2} mil millones",
                info.parametros as f64 / 1e9
            );
            println!("tamaño: {:.2} GB", info.tamano_bytes as f64 / 1e9);
            println!("capas: {}", info.capas);
            println!("expertos: {}", opcional(info.expertos));
            println!(
                "expertos usados por token: {}",
                opcional(info.expertos_usados)
            );
            println!("contexto de entrenamiento: {}", info.contexto_entrenamiento);
            println!("vocabulario: {}", info.vocabulario);
        }
        Comando::Referencia {
            ruta,
            origen,
            prompt,
            tokens,
            hilos,
        } => {
            let motor = iniciar_motor(verbose)?;
            let r = referencia::generar(&motor, &ruta, origen, &prompt, tokens, hilos)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
            );
        }
        Comando::Bench {
            ruta,
            repeticiones,
            hilos,
            json,
        } => {
            let motor = iniciar_motor(verbose)?;
            let r = bench::medir(&motor, &ruta, hilos, repeticiones)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
                );
            } else {
                println!("{}", bench::tabla(&r));
            }
        }
        Comando::Generar {
            ruta,
            prompt,
            tokens,
            hilos,
        } => {
            let motor = iniciar_motor(verbose)?;
            let modelo = cargar(&motor, &ruta)?;
            let opciones = OpcionesGeneracion {
                max_tokens: tokens,
                hilos,
                ..OpcionesGeneracion::default()
            };
            let g = modelo
                .generar(&motor, &prompt, &opciones)
                .map_err(|e| e.to_string())?;
            println!("{prompt}{}", g.texto);
            println!();
            println!("tokens del prompt: {}", g.tokens_prompt);
            println!("tokens generados: {}", g.tokens.len());
            println!(
                "prompt: {:.1} tokens/s",
                por_segundo(u64::from(g.tokens_prompt), g.ms_prompt)
            );
            println!(
                "generación: {:.1} tokens/s",
                por_segundo(g.tokens.len() as u64, g.ms_generacion)
            );
        }
    }
    Ok(())
}

fn iniciar_motor(verbose: bool) -> Result<Motor, String> {
    let mut motor = Motor::iniciar().map_err(|e| e.to_string())?;
    if !verbose {
        motor.silenciar_logs();
    }
    Ok(motor)
}

fn cargar(motor: &Motor, ruta: &Path) -> Result<Modelo, String> {
    motor.cargar_modelo(ruta).map_err(|e| e.to_string())
}

fn opcional(valor: Option<u32>) -> String {
    valor.map_or_else(|| "no aplica".to_string(), |v| v.to_string())
}

fn por_segundo(cantidad: u64, ms: f64) -> f64 {
    if ms > 0.0 {
        cantidad as f64 / (ms / 1000.0)
    } else {
        0.0
    }
}
