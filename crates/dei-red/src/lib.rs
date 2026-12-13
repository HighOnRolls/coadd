// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Capa de red de DEI: mensajes del PROTOCOLO v0, cuadros y transporte libp2p.

pub mod cuadro;
pub mod datos;
pub mod eco;
pub mod error;
pub mod latido;
pub mod mensajes;
pub mod miembro;
pub mod transporte;

pub use error::ErrorRed;
pub use libp2p::multiaddr;
pub use libp2p::{Multiaddr, PeerId};
pub use mensajes::{Mensaje, Sobre, VERSION_MAYOR};
pub use transporte::{Conexion, ConfigRelay, MSG_CIRCUITO_CORTADO, PROTOCOLO, Red};
