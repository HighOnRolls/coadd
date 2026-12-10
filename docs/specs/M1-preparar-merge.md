# M1 — Preparar el merge de la cadena K2–K8 + arreglo de reapertura de la app

**Modelo: Sonnet 5.5. Tope: 2 h. Hora de corte: 09:45.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Arrancá desde `t/k8-actualizaciones-catalogo-firmado` (contiene toda la cadena desde `3ffcc0c`). Reporte breve (5 líneas).

## Qué hacer
1. **Bug (usuario, prueba en MELINA):** después de abrir y cerrar la app, el acceso directo no la vuelve a abrir hasta matar el proceso a mano. Causa probable: cerrar la ventana la manda a la bandeja (T4.1) y el segundo lanzamiento choca con la instancia viva y sale sin mostrar nada. Arreglo esperado: **una sola instancia** (`tauri-plugin-single-instance` o equivalente): un segundo lanzamiento trae al frente la ventana existente (la muestra si estaba en la bandeja). Verificá además que "Salir" (bandeja y `/api/salir`) termine `dei-escritorio`, `dei.exe` hijo y WebView2 (sin procesos colgados). Test o prueba de punta a punta con evidencia (lanzar → cerrar ventana → lanzar de nuevo → ventana visible; Salir → 0 procesos).
2. **Golden de OLMoE:** regenerar `tests/golden/olmoe.json` con el vendor b13043 (decisión de Opus: la divergencia desde el token 34 viene de upstream) y que `olmoe_entero_da_los_tokens_del_golden` pase.
3. Verificación completa: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (y los `--ignored` de paridad por bloques de OLMoE/Qwen3-0.6B como en Q4.4).
4. **Push y PR (sin mergear):** `powershell -ExecutionPolicy Bypass -File D:\dev\dei-resultados\opus\push-rama.ps1 t/m1-cadena-k8` desde la rama nueva `t/m1-cadena-k8` (el hook compila llama.cpp: ~40 min, normal). Abrí el PR a `main` con `gh pr create` (título "Cadena 8–10/12: llama.cpp b13043, kit puerta 3, chat, recepcionista, UI Suma, Freedoom, actualizaciones firmadas"; cuerpo: lista de K2–K8 + M1 y que la verificación es hook local + tests en Linux de Opus). **No mergees.**
5. Rearmá el zip (`cargo build --release -p dei-cli --bins` + `scripts\empaquetar-escritorio.ps1`) y dejalo en `D:\dev\dei-resultados\kit-melina\` reemplazando el anterior.

## Terminado
PR abierto con su número en el reporte; `docs/reportes/M1.md` (5 líneas); nada corriendo.
