// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei relay`: relay v2 de libp2p con limites configurables (T1.10).

use std::path::Path;

use dei_red::transporte::cargar_o_crear_clave;
use dei_red::{ConfigRelay, Multiaddr, Red};

/// Arranca el relay y devuelve la `Red` (hay que mantenerla viva) y la direccion real de escucha.
pub async fn iniciar(
    escuchar: &str,
    clave: &Path,
    clave_red: Option<&Path>,
    limites: ConfigRelay,
) -> Result<(Red, Multiaddr), String> {
    let dir: Multiaddr = escuchar
        .parse()
        .map_err(|e| format!("multiaddr invalida: {e}"))?;
    let clave_red = clave_red
        .map(|r| dei_red::transporte::cargar_clave_red(r).map_err(|e| e.to_string()))
        .transpose()?;
    let clave = cargar_o_crear_clave(clave).map_err(|e| e.to_string())?;
    let red = Red::iniciar_con(clave, false, Some(limites), false, clave_red)
        .map_err(|e| e.to_string())?;
    let real = red.escuchar(dir).await.map_err(|e| e.to_string())?;
    Ok((red, real))
}

/// Corre hasta Ctrl+C. Los topes por defecto (`ConfigRelay::default`) son los de un relay publico (T3.19).
pub fn ejecutar(
    escuchar: &str,
    clave: &Path,
    clave_red: Option<&Path>,
    limites: ConfigRelay,
) -> Result<(), String> {
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let (red, real) = iniciar(escuchar, clave, clave_red, limites).await?;
        eprintln!(
            "relay: {} bytes y {} s por circuito, {} reservas ({} por par), {} circuitos ({} por par) como maximo",
            limites.max_circuito_bytes,
            limites.max_circuito_seg,
            limites.max_reservas,
            limites.max_reservas_por_par,
            limites.max_circuitos,
            limites.max_circuitos_por_par
        );
        eprintln!("escuchando en {real}/p2p/{}", red.peer_id);
        let _ = tokio::signal::ctrl_c().await;
        Ok(())
    })
}
