# K4 — Recepcionista v1: modelo chico local, primer chat, conversaciones guardadas y resumen de contexto

**Modelo: Sonnet 5.5. Tope: 2 h 30 min. Hora de corte: 06:00.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Arrancá desde la rama de K3b (`t/k3b-red-reconexion-ram`). Matar solo por PID propio.

## Contexto
Decisiones del usuario (8/12): la **recepcionista** es un modelo chico y especializado que corre **local en cada PC** (cabe en cualquier máquina). **Se descarga primero**, antes del modelo grande, y habilita enseguida un **primer chat local** que arranca con un prompt que explica qué es Suma. En segundo plano **resume el contexto** de cada conversación, para que los mensajes no queden desconectados sin mandar todo el historial a la red. Las **conversaciones se guardan solo en la PC** (`Documentos\Suma\conversaciones`). Diseño de referencia: `claude/decisiones-2026-12-08-app.md` (proyecto) — en esta tarea no se rediseña la UI, se agregan las piezas a la página actual de la app (`app.rs`) con el estilo existente.

## Qué hacer
1. **Descarga primero:** al abrir la app por primera vez (o si falta), baja la recepcionista **Qwen3-0.6B Q8_0** (`https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf`; tamaño y sha256 fijados en el código, verificados) a la carpeta de datos, con progreso, antes de unirse o crear una red. Si ya está, no baja nada.
2. **Chat local "Recepcionista":** disponible apenas termina la descarga, sin red. Corre con el motor local (`dei-ggml`, un solo proceso, 2 hilos, prioridad baja), sin tope compartido con el nodo. Prompt de sistema en `crates/dei-cli/src/recepcionista_prompt.md` (incluido en el binario): qué es Suma, cómo funciona (bloques de capas, quien aporta usa), privacidad nivel A (los otros nodos procesan partes de lo que escribís; no escribas nada que no le dirías al grupo; las conversaciones quedan solo en tu PC), y que el modelo grande llega cuando termine de bajar. Primer mensaje de la recepcionista: una presentación de 3–4 frases. Pensamiento apagado.
3. **Conversaciones guardadas localmente:** cada conversación (chat de la red y chat de la recepcionista) se guarda como JSON en `%USERPROFILE%\Documents\Suma\conversaciones\` (un archivo por conversación: id, título, fecha, turnos, resumen). Lista de conversaciones en la página, abrir una, y botón **"Borrar todas"** con confirmación.
4. **Resumen en segundo plano:** después de cada respuesta del chat de la red, la recepcionista actualiza el resumen de esa conversación (≤ 300 tokens, en el idioma de la conversación) cuando la PC está ociosa. Al mandar un pedido, si el historial no entra en el contexto máximo (K3a), se manda **resumen + últimos turnos** en vez de recortar a ciegas; la página lo indica ("usando resumen de la recepcionista").
5. Medir y anotar: RAM y CPU de la recepcionista en la PC, tiempo de un resumen, tok/s del chat local.

## Terminado
`docs/reportes/K4.md` con las cinco líneas de CLAUDE.md y evidencia de los 5 puntos (crudos en `docs/reportes/K4-crudos/`): descarga verificada; chat local que se presenta y responde "¿qué es Suma?" sin red; conversación guardada y recuperada tras reiniciar la app; resumen generado y usado cuando el historial supera el contexto (prueba con contexto máximo bajo, Qwen3-0.6B también como modelo de la red en 2 procesos). Tests nuevos (guardado/lectura de conversaciones, armado de resumen + últimos turnos). fmt, clippy `-D warnings`, test en verde. Commits con `-s`. Sin push ni PR. Nada tuyo corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + los pasos de punta a punta (en el reporte).

## Predicción (Opus)
Qwen3-0.6B Q8 usa ~0,9 GB de RAM y da 25–40 tok/s local en la PC; un resumen tarda 5–15 s. **Nulo:** el resumen de 0,6B pierde el dato clave de la conversación (prueba: un dato del primer turno tiene que sobrevivir al resumen).
