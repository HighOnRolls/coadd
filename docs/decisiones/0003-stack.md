# ADR-0003: Stack: Rust, ggml por FFI, rust-libp2p y Tauri 2
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
Se necesita un stack que corra en escritorio y móvil, con red P2P y memoria segura.
## Decisión
Rust + ggml por FFI + rust-libp2p + Tauri 2.
## Alternativas descartadas
- C++ + Qt: errores de memoria.
- Rust + Flutter: agrega un tercer lenguaje.
- Hivemind: no corre en móviles.
## Consecuencias
El `unsafe` queda confinado al crate de FFI con ggml. Un solo lenguaje de sistemas para núcleo, red y app.
