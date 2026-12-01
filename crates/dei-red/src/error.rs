// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ErrorRed {
    #[error("el cuadro mide {tamano} bytes y el limite es {limite}")]
    CuadroGrande { tamano: u64, limite: usize },
    #[error("longitud de cuadro invalida (varint mal formado)")]
    LongitudInvalida,
    #[error("el otro extremo cerro la conexion")]
    Cerrada,
    #[error("version mayor distinta: la remota es {remota}, la local es {local}")]
    Version { remota: u32, local: u32 },
    #[error("el otro extremo respondio error {codigo}: {detalle}")]
    Remoto { codigo: String, detalle: String },
    #[error("mensaje inesperado: {0}")]
    Inesperado(String),
    #[error("CBOR invalido: {0}")]
    Cbor(String),
    #[error("error de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("nodo {peer} caido ({causa}) tras {ms_desde_ultimo_latido} ms sin latido")]
    NodoCaido {
        peer: libp2p::PeerId,
        causa: crate::latido::CausaCaida,
        ms_desde_ultimo_latido: u64,
    },
    #[error("error de transporte: {0}")]
    Transporte(String),
}
