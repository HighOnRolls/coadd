# R4 — El anfitrión sirve sin esperar miembros si el modelo le entra + URL del sitio

**Modelo: Sonnet 5.5. Tope: 1 h 30 min. Hora de corte: 10:30.** Solo la PC. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Base: `t/r3-red-chica-paridad` (leé `docs/reportes/R3.md`, Dudas b). Reporte de 5 líneas en `docs/reportes/R4.md`.

## Decisiones (Opus)
1. Si el modelo entra entero en el anfitrión, `red crear` **sirve enseguida**, sin esperar al primer miembro: el anfitrión puede chatear con su red desde la app aunque esté solo. Los miembros que lleguen después quedan de reserva (como R3). Si el modelo **no** entra, se mantiene lo de hoy (espera miembros; la app lo dice).
2. Replanificar en caliente (R3 Dudas a): **no** en esta versión; anotarlo en ARQUITECTURA.md como límite conocido.
3. La cuenta de GitHub es **HighOnRolls**: reemplazá `fastersing.github.io` por `highonrolls.github.io` en todo el repo (URL remota por defecto, docs/publico, tests, ADR nuevos si la citan). El sitio ya está publicado en `https://highonrolls.github.io/coadd/`.

## Terminado
Test: anfitrión solo con modelo entero responde a un chat de su app sin ningún miembro; después llega un miembro y queda de reserva y chatea. `grep -ri fastersing.github` = 0. fmt, clippy `-D warnings`, `cargo test --workspace` verdes. Commits con `-s`. Sin push ni PR. Nada tuyo corriendo al terminar (la app del usuario no se toca).
