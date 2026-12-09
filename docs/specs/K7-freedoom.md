# K7 — Freedoom en la espera (reemplaza a "Sumá 10")

**Modelo: Sonnet 5.5. Tope: 2 h. Hora de corte: 13:30.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Arrancá desde `t/k6-conversaciones-temas-anfitrion`. Reportá breve (5 líneas).

## Pedido del usuario
Las esperas (bajar y cortar el modelo) son largas: en la vista "Tu parte" (y en "Red" mientras el anfitrión prepara) reemplazar el minijuego por **Freedoom** jugable dentro de la app, **con partidas guardadas**.

## Reglas (decididas por Opus; no cambiar sin anotarlo)
- **Módulo opcional, no incluido en el zip:** botón "Jugar Freedoom mientras esperás (se baja una vez, ~30 MB)". Se baja a la carpeta de datos (`juegos/freedoom/`): el **WAD de Freedoom** (release oficial de `freedoom/freedoom` en GitHub; BSD-3) y un **motor Doom compilado a WebAssembly** que corra en el WebView (elegí uno mantenido y con licencia libre compatible con distribuirlo aparte; p. ej. un port de Chocolate Doom / PrBoom a wasm; los motores son GPL: se distribuyen como **programa aparte**, con su licencia y el enlace a su código, nunca enlazados al binario de Suma). Verificar sha256 de lo bajado (fijado en el código). Si no encontrás un motor wasm usable en ≤ 45 min, **pará y reportá** opciones (no escribas un motor propio).
- Corre en la página dentro de un `<canvas>` o contenedor aislado; teclado y ratón solo cuando tiene el foco; botón Pausa/Salir; sonido apagado por defecto.
- **Partidas guardadas** en `juegos/freedoom/guardadas/` vía API local (no `localStorage`); sobreviven a reiniciar la app.
- **No compite con la red:** si el nodo/anfitrión pasa a "sirviendo" o hay un pedido en curso, el juego se pausa solo y lo avisa ("tu PC está respondiendo para la red").
- `THIRD_PARTY.md`: Freedoom (BSD-3) y el motor (licencia, versión, URL del código), anotados como **excepción aprobada por el usuario a la regla de reutilización** (módulo opcional bajado aparte). Pantalla "Licencias" en la app con esos textos.
- "Sumá 10" se quita (y su récord deja de mostrarse; no borrar el archivo del usuario).

## Terminado
Bajada verificada, juego que arranca, partida guardada y recuperada tras reiniciar la app, pausa automática al servir (prueba con la red de 2 procesos Qwen3-0.6B), capturas en `docs/reportes/K7-crudos/`. fmt, clippy `-D warnings`, `cargo test --workspace` verdes. `docs/reportes/K7.md` (5 líneas). Commits con `-s`. Sin push ni PR. Nada corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + pasos de punta a punta (en el reporte).
