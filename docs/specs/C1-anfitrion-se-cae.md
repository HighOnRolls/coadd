# C1 — El anfitrión se cae en silencio y no rearranca con claves reutilizadas

**Modelo: Sonnet 5.5. Tope: 2 h 30 min. Hora de corte: 13:00.** Solo la PC; MELINA no se usa. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par` (ya compilado con el vendor b13043: compilación incremental). Puertos 4185–4189 / 8166–8169. **No uses 4175–4177** (son los del kit de Franco) ni `D:\dev\dei-resultados\relay-pc\relay.key` (trabajá con copias en `D:\dev\tmp\c1\`).

Método: superpowers systematic-debugging (causa raíz antes de arreglar; una hipótesis por vez; evidencia en crudos).

## Síntoma (T4.0d, 8/12, rama `t/4.0d-msix-tras-reinicio`)
1. El anfitrión (`dei red crear`, binario de main, fuera del MSIX) **se cerró sin pánico ni error en el log en 3 de 4 corridas**, siempre cuando el nodo ya se había presentado y estaba bajando/cortando su bloque. Modelo Qwen3-0.6B-Q8_0, RAM del anfitrión declarada 0,3 GB, puertos 4180/4181/4182.
2. Rearrancarlo **reusando las claves** falla siempre: `coordinador: relay …: error de transporte: el listener se cerro`, código 1.
Crudos: `docs/reportes/T4.0d-crudos/anfitrion-corrida4-murio.err.log`, `anfitrion-reinicio-falla.err.log` (leer con `git show t/4.0d-msix-tras-reinicio:<ruta>` desde `D:\dev\dei-f3`, o desde esa rama).
Por qué importa: el kit de la prueba con Franco (`scripts/puerta3/arrancar-anfitrion.ps1 -ClaveRelay`, rama `t/k1-kit-franco`) reusa `relay.key` siempre, y la prueba por internet no puede depender de que el anfitrión no se caiga.

## Qué hacer
1. **Reproducir** las dos fallas con el flujo de T4.0d/K1 (anfitrión + un nodo local por la LAN, Qwen3-0.6B), N ≥ 5 corridas. Guardar el código de salida del proceso (¿0, 1, 0xC0000005, 0xC0000409, matado por Job Object?), `estado-red.log`, stdout/stderr y el Visor de eventos (Application Error / WER) de cada caída.
2. **Hipótesis a descartar de a una** (anotar evidencia): (a) el Job Object / tope de RAM con 0,3 GB declarado mata al anfitrión (o a su hijo) cuando sube el uso; (b) pánico en un hilo no principal que termina el proceso sin log (revisar `panic = "abort"`, hook de pánico, `stderr` cerrado o redirigido); (c) el relay embebido en el coordinador y el puerto: al reusar `relay.key` + mismo puerto, ¿quedó el puerto en TIME_WAIT o un proceso huérfano escuchando (`Get-NetTCPConnection`)? (d) la identidad del relay coincide con la del coordinador (mismo PeerId para dos listeners) cuando se pasan claves; (e) carrera con el nodo local al presentarse.
3. **Arreglar la causa raíz** con un test que falle antes y pase después (unitario o de integración en `dei-red`/`dei-cli`). Si la caída resulta ser el tope de RAM simulado (0,3 GB) y no un bug, el arreglo es: mensaje claro en el log antes de salir + que el kit no declare menos RAM que la mínima real, y documentarlo.
4. Además, **que una caída nunca sea silenciosa:** el anfitrión escribe la causa (error o pánico) en el log antes de salir.

## Terminado
`docs/reportes/C1.md` con las cinco líneas de CLAUDE.md: causa raíz con evidencia, arreglo, test nuevo y N corridas después del arreglo sin caídas (≥ 5, incluido un rearranque reusando las claves). Crudos en `docs/reportes/C1-crudos/`. fmt, clippy `-D warnings` y test en verde. Commits con `-s`. Sin push ni PR. Nada corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + el script de reproducción que armes (dejarlo en `scripts/` o en los crudos, con el comando en el reporte).

## Predicción (Opus)
Dos causas distintas: la caída silenciosa = el tope de RAM simulado (0,3 GB) que hace saltar el Job Object o una salida por error no registrada; el "listener se cerro" = el puerto del relay todavía ocupado (proceso huérfano o el mismo PeerId en dos listeners). **Nulo:** no se reproduce en 5 corridas.
