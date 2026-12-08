# K3a — Chat de la app: historial, límites configurables, pensamiento y avisos

**Modelo: Sonnet 5.5. Tope: 2 h 30 min. Hora de corte: 22:15.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. **No toques la red de prueba que está corriendo** (anfitrión en 4175–4177, carpeta `D:\dev\dei-resultados\kit-franco\`); matar solo por PID propio. Modelo de prueba: Qwen3-0.6B-Q8_0.

## Contexto (prueba real PC + MELINA, 8/12 19:00, Qwen3-30B Q4_K_M)
El chat "Usar el modelo" de la app (T3.17, `/dei/pedido-usuario/1`, `crates/dei-cli/src/usuario.rs`, página de `app.rs`) mostró: (1) **no recuerda la conversación** (hipótesis: manda solo el último mensaje); (2) **una respuesta larga quedó cortada y quieta sin aviso** (el anfitrión la marcó "atendida": tope `--max-tokens 1024` y Qwen3 piensa por defecto y gasta tokens en el razonamiento); (3) antes de que la red estuviera lista, el error decía "revisá internet" (`remote peer does not support /dei/pedido-usuario/1`: el protocolo se registra recién en `servir.rs` después de `conectar_nodos`).

## Qué hacer
1. **Historial:** el chat manda la conversación entera (roles user/assistant) y la plantilla del modelo la arma; si pasa el contexto máximo, se descartan los turnos más viejos (nunca el último mensaje) y la página lo avisa en una línea. Botón "Nueva conversación".
2. **Ajustes en la app, preseteados y editables por el usuario** (persisten en un `ajustes.json` en la carpeta de datos, como `tope.json`):
   - **Contexto máximo** (tokens de entrada + historial). Por defecto 8192.
   - **Respuesta máxima** (tokens). Por defecto 2048.
   - **Pensar antes de responder** (casilla). Por defecto **apagada** (Qwen3: `enable_thinking=false` en la plantilla o el mecanismo que corresponda; si el modelo no lo soporta, la casilla se oculta).
   El pedido lleva esos valores; el anfitrión los acota a sus propios topes (`--max-tokens`, `--max-prompt`) y responde cuáles aplicó; la página muestra "máximo permitido por esta red: X" si el del usuario era mayor. Subir los topes por defecto del anfitrión a `--max-tokens 4096` y `--max-prompt 16384`, revisando que el contexto (`n_ctx`) del coordinador y de los nodos alcance para eso (anotar la RAM extra que cuesta).
3. **Aviso de corte:** si la respuesta termina por el límite (finish_reason `length`), la página lo dice al final ("respuesta cortada: llegó al límite de N tokens; podés subirlo en Ajustes") y ofrece "Continuar".
4. **Red preparándose:** el anfitrión acepta `/dei/pedido-usuario/1` desde que arranca y, mientras no está listo, responde un error tipado "la red se está preparando (paso X)"; la página lo muestra así, sin culpar a internet. Mismo criterio para "calentando".
5. Actualizar PROTOCOLO.md (sección 5.7: campos nuevos, compatibles hacia atrás: un nodo viejo que no los manda usa los valores por defecto) y docs de la app.

## Terminado
`docs/reportes/K3a.md` con las cinco líneas de CLAUDE.md; prueba de punta a punta con Qwen3-0.6B en 2 procesos: conversación de 3 turnos que recuerda un dato del primero; respuesta cortada con aviso y "Continuar"; ajustes que persisten tras reiniciar la app; pedido antes de "listo" con el mensaje nuevo. Tests nuevos donde se pueda (acotado de valores, recorte de historial, error tipado). fmt, clippy `-D warnings`, test en verde. Commits con `-s`. Sin push ni PR. Nada tuyo corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + los pasos de punta a punta (copiados en el reporte).

## Predicción (Opus)
El historial y los ajustes salen en la página sin tocar el protocolo de nodos (solo 5.7). Con el pensamiento apagado, Qwen3 contesta directo. **Nulo:** la plantilla de Qwen3 no permite apagar el pensamiento por pedido.
