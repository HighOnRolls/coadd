# CLAUDE.md — reglas para trabajar en DEI

## Qué es
DEI (Distributed Expert Inference): runtime que reparte un modelo MoE entre máquinas
comunes, por bloques de capas (ADR 0015), y las coordina como una sola, también por
internet (ADR 0018). Licencia MPL-2.0.

## Quién decide qué
- **El usuario no programa.** Aporta ideas, dirección de producto y aprobaciones. No le pidas que lea código, que elija entre opciones técnicas ni que corra comandos que no sean imprescindibles (cosas de administrador, inicio de sesión, hardware).
- **Las decisiones de desarrollo las toma Opus (el orquestador)**: arquitectura, dependencias, diseño de módulos, cómo medir. Quedan registradas en un ADR o en la spec. Code implementa lo que dice la spec y, si aparece una decisión que la spec no cubre, para y la reporta (para Opus, no para el usuario).
- **Pasan por el usuario:** lo que cambia qué es DEI para la gente (alcance, quién puede participar, qué se promete), privacidad, licencia, costos y uso de equipos de otras personas.
- **Principios del usuario** (en caso de duda, elegí lo que más los cumpla):
  1. **Abierto:** nadie queda afuera. Cualquier equipo que pueda sostener una capa aporta; cualquier dispositivo puede ser terminal.
  2. **Honesto:** sin promesas. El programa dice qué es posible y a qué velocidad, con números medidos o estimados con el simulador.
  3. **Se organiza solo:** el sistema decide dónde aporta cada equipo (ligas, aporte según demanda); el usuario final no configura.
  4. **Con lo que la gente ya tiene:** hardware común, viejo o barato. Se mide el aporte, no la marca.

## Cómo se trabaja
- El repo está en `D:\dev\dei`. Si la sesión arrancó en otra carpeta (por ejemplo `C:\Users\Mateo` tras un corte del control remoto), hacé `cd D:\dev\dei` antes de cualquier otra cosa. No busques el repo en otro lado.
- Una tarea = una spec en docs/specs/. No hagas nada que la spec no pida.
  Si falta información, anotalo en el reporte; no inventes.
  Si el encargo con que te lanzan contradice la spec (máquinas, puertos, alcance), manda la spec; anotalo en Desvíos.
- Una rama por tarea: t/<id>-<slug>. PR a main; nunca mergees vos. El merge lo hace Opus (delegado por el usuario el 2026-11-25) cuando el CI está verde y revisó el PR; el usuario conserva el veto y puede revertir. Hasta el 1/1/2027 Actions no tiene minutos: "verde" = hook local (Windows) + tests en Linux.
- Si un test falla dos veces seguidas por la misma causa, pará y reportalo.
- Si aparece una decisión de diseño que la spec no cubre, pará y reportala.
- Nunca correr `find` ni búsquedas recursivas sobre un disco entero; buscar dentro del repo, o con `Get-ChildItem -Depth` acotado y con límite de tiempo.
- Todo muestreador se prueba 10 s antes de una corrida larga y escribe cada muestra al archivo en el momento (nunca acumular en memoria).
- Corridas de más de ~10 min: lanzarlas con `Start-Process` como proceso independiente y seguirlas con chequeos cortos (`/loop`), no como tareas en segundo plano de la sesión. Si quedan más de ~30 min de espera, no esperes en la sesión (cada turno de espera gasta cupo): dejá la corrida andando, anotá en `docs/reportes/<id>-en-curso.md` qué corre, dónde escribe y cómo se resume, commiteá y terminá; Opus retoma la tarea cuando termine la corrida.
- Reprocesar el crudo antes de volver a medir. Toda medición guarda su crudo completo (CSV o JSON tal como lo da la herramienta, sin resumir ni pisar; los resúmenes van en archivos aparte). Si se arregla un parser o un cálculo, primero se reprocesan los crudos existentes y se compara contra lo reportado; solo se vuelve a medir si el crudo no alcanza (falta una columna, la medición en sí estuvo mal). En el reporte se dice cuál de los dos caminos se tomó. Origen: T0.8f, el arreglo de la coma decimal se validó sobre el CSV de una corrida de 25 min en vez de repetirla.
- Si ves una herramienta, permiso, configuración o forma de trabajo que aceleraría el proceso (acceso, automatización, algo que evite una vuelta de ida y vuelta con el usuario), proponela al principio del reporte o apenas la detectes, no al final. Avisar de antemano es parte de la tarea.
- Toda validación (predicho contra medido) se compara también contra un **modelo nulo** trivial (por ejemplo "igual que el caso de ajuste" o "igual que la línea de base"), con su error en la misma tabla. Si el modelo no le gana al nulo, pasar el criterio no cuenta como validación; decilo en el reporte.
- La medición que valida una predicción corre sola: nada en paralelo (ni ping). El costo de lo que acompaña se mide en un paso aparte.

## Windows y MELINA (errores que ya pasaron)
- Procesos: matá solo por el PID de lo que lanzaste vos. Nunca por nombre ni por patrón de línea de comandos (así se cayó el relay en T2.16 y se perdió una ronda de T3.5). `dei-relay.exe` y su vigía no se tocan.
- PowerShell no distingue mayúsculas en las variables: `$dir` y `$Dir` son la misma (rompió un merge y una ronda de E3c). Usá nombres distintos de verdad.
- Los `.ps1` se llaman con `powershell -NoProfile -ExecutionPolicy Bypass -File <script>` (la política de la PC los bloquea).
- Archivos de código o scripts: escribilos con la herramienta Write o Edit, no con heredoc de bash (se come las barras invertidas, T3.13).
- `Cargo.lock` modificado sin que la tarea toque dependencias: `git checkout -- Cargo.lock`, no lo commitees.
- MELINA (`ssh dei@192.168.1.166`): un proceso lanzado desde un `ssh` abierto muere al cerrarse el SSH; lanzá con `Start-Process` desprendido o con una tarea programada. La sesión de Windows es de otro usuario: logs y archivos compartidos en `C:\DEI`. Borrá al final los binarios y bloques que creaste.
- Puertos: cada tarea usa los de su spec (pruebas >= 4171). El 4001 es del relay.

## Idioma
- Todo en español: identificadores, comentarios, mensajes de error, commits, PR y docs/. Identificadores solo ASCII (anio, tamano). Excepciones: términos de dependencias o estándares (GGUF, tensor, token, backend, hash), el aviso MPL de cada archivo, el texto de LICENSE y el marcador `// SAFETY:` (clippy lo exige con ese texto exacto).

## Rust
- Toolchain fijado en rust-toolchain.toml (stable). Edición 2024.
- Después de clonar: `bash scripts/instalar-hooks.sh`. Nunca uses `git push --no-verify`.
- Antes de cada commit, los tres tienen que pasar:
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
- `unsafe` solo en el crate de FFI con ggml, y cada bloque con un comentario
  `// SAFETY:` que explique por qué es correcto.
- Sin unwrap()/expect() en código de biblioteca; sí en tests y ejemplos.
- Errores con thiserror en bibliotecas, anyhow solo en binarios.
- Tests que necesitan un modelo real: #[ignore] y leen la ruta de la
  variable DEI_MODELO_PRUEBA. Nunca descargan modelos solos.

## Encabezado de cada archivo fuente
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

## Commits
- Siempre `git commit -s` (DCO). Sin Signed-off-by el commit no entra.
- Mensajes cortos en infinitivo: "agregar separador de expertos gguf".

## Verificación antes de commitear
- Antes del primer commit de la rama, verificá `git config user.name` y `git config user.email`. Si alguno es un placeholder, pará y avisá.
- El mensaje de commit sale de un archivo UTF-8 sin BOM (`git commit -F archivo`). Revisalo con `git log -1 --format=%B` antes de pushear.
- Un commit por unidad que compile.
- Todo criterio numérico de la spec se mide; no se estima.
- Toda cifra derivada se recalcula con código, no a mano.
- Cada afirmación del reporte sobre el código se verifica con `grep`.
- Lo que se cita por commit se lee con `git show <commit>:<ruta>`, no del árbol de trabajo.
- Los nombres de archivo que salen del entorno (hostname, rutas) se arman con `format!`. Probá el caso vacío y el caso con punto.
- Los flotantes se comparan con tolerancia.

## Licencias y reutilización
- Copia directa: solo como dependencia (ggml/llama.cpp, rust-libp2p, Tauri).
- Adaptar código ajeno: solo MIT, Apache-2.0 o BSD, conservando el aviso de
  copyright, y anotándolo en THIRD_PARTY.md en el mismo commit.
- GPL, AGPL o sin licencia: prohibido copiar; solo leer como referencia.
- Toda idea tomada de otro proyecto se anota en THIRD_PARTY.md.

## No tocar sin una spec que lo pida
LICENSE, docs/decisiones/ (solo se agregan ADR nuevos), docs/PROTOCOLO.md,
rust-toolchain.toml, .github/workflows/, .githooks/.

## Nunca subir
Modelos (*.gguf, models/), secretos (.env, claves, tokens), binarios compilados.

## Reporte (al terminar cada tarea)
docs/reportes/<id>.md, cinco líneas exactas:
1. Hecho: qué quedó funcionando.
2. Pruebas: comando corrido y resultado.
3. Desvíos: qué hiciste distinto a la spec y por qué (o "ninguno").
4. Dudas: decisiones que tuviste que tomar o que quedaron abiertas.
5. Siguiente: qué conviene hacer después.
Si cambió algún módulo o interfaz, actualizá docs/ARQUITECTURA.md.

## Ahorro de tokens
- No leas crudos enteros (`*-crudos`, `*.jsonl`, CSV grandes): usá el script de resumen de la tarea o leé solo la cola.
- No imprimas salidas largas: filtrá (`Select-String`, `grep`) o guardá a archivo y leé las últimas líneas.
- `cargo test` pasa por el hook de `scripts/hooks/`, que deja solo fallos y `test result:`.
- Al terminar devolvé solo conclusiones (las cinco líneas del reporte), sin volcar logs.
- No releas archivos que ya leíste en la sesión.
- Línea base de consumo: `docs/reportes/T1.15-tokens-linea-base.md` (se regenera con `scripts/medir-tokens.py`).
