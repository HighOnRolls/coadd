# Parche local de libp2p-stream 0.5.0-alpha (T3.21)

Copia de `libp2p-stream` 0.5.0-alpha (MIT, rust-libp2p). Un solo cambio: `Shared::sender` elige
al azar entre las conexiones con el par; ahora prefiere las que no son de relay (`/p2p-circuit`).
Asi, con una conexion directa y otra de relay abiertas, los streams nuevos van por la directa y la
de relay puede seguir viva hasta que terminen los streams viejos.

Cambios: `shared.rs` (`relayed`, `sender`, `on_connection_established`) y `behaviour.rs` (pasa
`endpoint.is_relayed()`). Se descartan los tests y dev-dependencies del original.
