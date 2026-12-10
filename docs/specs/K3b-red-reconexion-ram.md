# K3b — Red: volver rápido tras un cambio de red, margen de RAM en el reparto y anfitrión que corta de su GGUF

**Modelo: Sonnet 5.5. Tope: 2 h 30 min. Hora de corte: 02:00.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. **No toques una red que esté corriendo en 4175–4177 ni `D:\dev\dei-resultados\kit-franco\`**; matar solo por PID propio. Arrancá desde la rama de K3a (`t/k3a-chat-ajustes`).

## Contexto (prueba real PC + MELINA, 8/12 19:00; log del anfitrión en `D:\dev\dei-resultados\kit-franco\anfitrion\logs\anfitrion.err.log`)
1. **Cambio de red a mitad de pedido:** MELINA pasó del cable al Wi-Fi del teléfono (~5 s de corte). El anfitrión marcó el nodo caído, reintentó la reconstrucción por el relay y falló con `Relay has no reservation for destination` hasta agotar **15 s** ("no volvio en 15 s"); el pedido se perdió. Minutos después el nodo volvió solo y los pedidos siguientes anduvieron por relay.
2. **Tope de RAM vs reparto:** la app pone por defecto un tope del 60 % de la RAM (~9,6–10,2 GB en 16 GB); el reparto le dio a MELINA 26 capas (~9,7 GB de working set) y el primer pedido falló en el nodo con `no se pudo crear el contexto: null reference from llama.cpp`. Subiendo el tope a 12 GB anduvo. Franco tiene 16 GB: le pasaría igual.
3. **El anfitrión bajó su propio bloque de Hugging Face** (8,3 GB, ~12 min) aunque tiene el GGUF entero en disco, porque el reparto cambió (0..23 → 0..21).

## Qué hacer
1. **Re-reserva rápida en el nodo:** cuando el nodo detecta que perdió la conexión al relay o cambiaron sus direcciones locales (cambio de interfaz), vuelve a reservar en los relays de la invitación de inmediato (y con reintentos cortos, 1–2 s), sin esperar al ciclo normal. **Plazo de reconstrucción en el coordinador:** en vez de 15 s fijos, esperar mientras el nodo esté volviendo (hasta un máximo configurable, por defecto 60 s) y avisar en el log. Test de integración en proceso: cortar la conexión del nodo al relay y medir que vuelve a reservar y que un pedido en curso se completa con el reintento a mitad de pedido (T3.15).
2. **Margen para el contexto en el reparto:** las capas asignadas a cada nodo tienen que entrar en `tope − margen`, donde el margen cubre KV + buffers de cómputo para el `n_ctx` configurado (calcularlo a partir de las dimensiones del modelo o, si es más simple, un valor conservador documentado). Test unitario del planificador con un nodo de tope 9,6 GB y Qwen3-30B Q4_K_M (dimensiones del GGUF) que no le asigne más de lo que entra.
3. **El anfitrión corta su bloque del GGUF local** cuando `--modelo` es el mismo archivo que la URL (mismo tamaño y hash ya verificados al arrancar) en vez de bajarlo. Medir el tiempo de corte.
4. Mensaje claro en el anfitrión y en la app cuando un pedido se pierde por caída ("el nodo X se desconectó; reintentando…" / "no volvió a tiempo").

## Terminado
`docs/reportes/K3b.md` con las cinco líneas de CLAUDE.md y evidencia de los 3 puntos (crudos en `docs/reportes/K3b-crudos/`). fmt, clippy `-D warnings`, test en verde. Commits con `-s`. Sin push ni PR. Nada tuyo corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + las pruebas de punta a punta (en el reporte).

## Predicción (Opus)
La re-reserva inmediata baja el regreso a < 5 s en local; el plazo de 60 s salva el pedido en curso; el margen saca 2–3 capas del nodo de 16 GB; cortar del GGUF local tarda 1–3 min en vez de ~12. **Nulo:** libp2p no avisa el cambio de interfaz y el nodo no se entera hasta que vence la conexión.
