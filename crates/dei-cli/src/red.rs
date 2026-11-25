// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei red`: comandos de la capa de red (T1.2).

use std::path::PathBuf;

use clap::Subcommand;
use dei_red::Red;
use dei_red::eco;
use dei_red::transporte::cargar_o_crear_clave;

#[derive(Subcommand)]
pub enum AccionRed {
    /// Prueba de eco entre dos procesos: uno escucha, el otro manda activaciones al azar.
    Eco {
        /// Multiaddr donde escuchar (por ejemplo /ip4/127.0.0.1/tcp/4001).
        #[arg(
            long,
            conflicts_with = "conectar",
            required_unless_present = "conectar"
        )]
        escuchar: Option<String>,
        /// Multiaddr del nodo que escucha.
        #[arg(long)]
        conectar: Option<String>,
        /// Archivo de la identidad Ed25519 (se crea si no existe).
        #[arg(long)]
        clave: PathBuf,
        #[arg(long, default_value_t = 100)]
        pasos: u32,
        #[arg(long, default_value_t = 2048)]
        dim: u32,
        #[arg(long, default_value_t = 1)]
        semilla: u64,
        /// Descubrimiento por mDNS ademas de la direccion fija.
        #[arg(long)]
        mdns: bool,
    },
}

pub fn ejecutar(accion: AccionRed) -> Result<(), String> {
    let AccionRed::Eco {
        escuchar,
        conectar,
        clave,
        pasos,
        dim,
        semilla,
        mdns,
    } = accion;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let clave = cargar_o_crear_clave(&clave).map_err(|e| e.to_string())?;
        let red = Red::iniciar(clave, mdns).map_err(|e| e.to_string())?;
        if let Some(dir) = escuchar {
            let real = red
                .escuchar(
                    dir.parse()
                        .map_err(|e| format!("multiaddr invalida: {e}"))?,
                )
                .await
                .map_err(|e| e.to_string())?;
            eprintln!("escuchando en {real}/p2p/{}", red.peer_id);
            let entrantes = red.aceptar().map_err(|e| e.to_string())?;
            tokio::select! {
                _ = eco::servir(entrantes) => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        } else if let Some(dir) = conectar {
            let peer = red
                .conectar(
                    dir.parse()
                        .map_err(|e| format!("multiaddr invalida: {e}"))?,
                )
                .await
                .map_err(|e| e.to_string())?;
            let informe = eco::cliente(&red, peer, pasos, dim, semilla)
                .await
                .map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())?
            );
        }
        Ok(())
    })
}
