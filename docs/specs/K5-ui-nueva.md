# K5 — UI nueva de la app (Suma): inicio, crear red, modo anfitrión, descarga con minijuego, chat con ajustes plegados

**Modelo: Sonnet 5.5. Tope: 2 h 30 min. Hora de corte: 05:30.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Arrancá desde la rama de K4 (`t/k4-recepcionista-v1`). Matar solo por PID propio.

## Contexto
El usuario aprobó un diseño (lienzo de Opus, no accesible desde acá: todo lo necesario está en esta spec). Se aplica a la página local que sirve `dei app` (`crates/dei-cli/src/app.rs` + su HTML embebido), que `dei-escritorio` muestra en su ventana. **No cambia el protocolo ni la lógica de red**: es la capa visual y los endpoints locales mínimos para alimentarla. Nombre del producto en la UI: **Suma** (DEI queda en lo técnico).

## Estilo
- Fondo de todas las pantallas **gris sólido `#D6D6D1` con símbolos matemáticos decorativos** (∑ ∫ π √ ∞ + ≈ Δ ÷ ∂ × =) en `#C4C4BF`, grandes (30–64 px), dispersos, `aria-hidden`, sin interceptar clics. **Excepto el chat**: fondo cálido `#F4EFE6`.
- Tarjetas blancas, radio 14–16 px. Tipos: Inter (texto), Space Grotesk (títulos y cifras), empaquetadas localmente (sin pedir a Google en tiempo de ejecución; si no hay licencia/archivo cómodo, usar fuentes del sistema y anotarlo).
- Acento verde azulado `#0F766E` (todo bien, botón principal), ámbar `#FFF7EB`/`#92400E` (avisos), rojo `#9B1C1C` solo para Detener/errores. Contraste ≥ 4,5:1. Botones reales, foco visible, sin emojis (iconos SVG en línea).
- Logo: dos círculos superpuestos (uno verde azulado, uno casi negro) + "Suma".
- Opciones avanzadas **detrás de un botón de engranaje** (panel plegable), no a la vista.

## Pantallas (una página con vistas; navegación arriba)
1. **Inicio:** burbuja de la **recepcionista** (la de K4) con su presentación + tres tarjetas: **Crear una red** · **Tengo una invitación** · **Buscar redes abiertas** (esta última: tarjeta visible con "Próximamente", sin lógica). Debajo, un **desplegable con símbolo de alerta "Privacidad y cómo funciona Suma"** (abierto la primera vez, plegado después) con la explicación técnica: el modelo se corta en bloques de capas y cada PC guarda uno; el texto entra por la primera PC; las demás reciben números intermedios de los que se puede reconstruir parte del texto; todo va cifrado entre PCs; conversaciones solo en tu PC (carpeta K4); sin servidores que lean mensajes, sin cuentas ni publicidad; usa CPU/RAM/red solo mientras aportás.
2. **Crear red → elegir modelo:** lista de modelos con tamaño, cuántas PCs de 16 GB hacen falta y velocidad estimada (ver tabla), uno marcado como recomendado, aviso de cuánto baja/corta tu PC. Catálogo en un archivo del código (`catalogo.rs` o JSON embebido):
   | Modelo | Tamaño | PCs 16 GB | tok/s estimado | Nota |
   |---|---|---|---|---|
   | Qwen3-30B-A3B Q4_K_M | 17,3 GB | 2 | 5–7 | recomendado |
   | Qwen4-35B-A3B Q4_K_M | 32,8 GB | 3 | 1–2 | experimental (todavía no corre repartido en DEI: marcarlo "próximamente") |
   | gpt-oss-120b MXFP4 | 59 GB | 4–5 | 2–3 | para redes grandes |
   "Crear la red" arranca el anfitrión (hoy: lo que hace `dei red crear`/`servir --automatico`) desde la app, con el GGUF local si existe (K3b) o bajándolo.
3. **Modo anfitrión ("Red"):** franja de estado grande ("Esperando miembros" / "Preparando" / **"Red lista: ya se puede usar"**) con **tok/s de la red** (última hora); tarjeta **Tu parte** con 4 pasos (esperando miembros → cortando/bajando tu parte X de Y GB → calentando → lista: capas A–B) y RAM/pedidos atendidos; tarjeta **Invitación** con el código enmascarado y botón **Copiar**; tabla **Miembros** (PC, capas y GB, estado sirviendo/preparando/caído, directo o relay, rtt) y botón **Detener la red**. Datos desde un endpoint local nuevo (`/api/red`) que lea el estado del coordinador (estado-red, salud, nodos).
4. **Miembro ("Tu parte"):** 4 pasos con barra de bajada ("5,1 de 9,5 GB · 6,2 MB/s · faltan ~12 min"), "pasa una sola vez", contadores de aporte (tiempo aportando, tokens servidos), y al lado, **mientras baja o arma, el minijuego "Sumá 10"**: un bloque abajo con un número que el jugador mueve con ← → (y botones en pantalla); caen números; atrapar los que suman 10 con el tuyo da puntos, los otros restan una vida (3 vidas); el número del bloque cambia al azar tras cada acierto. Ínfimo (JS puro en la página, < 200 líneas), **récord guardado localmente** (archivo en la carpeta de datos vía API local, no `localStorage`). Opciones (iniciar con Windows, aportar solo cuando no uso la PC, memoria máxima con deslizador) detrás del engranaje. Detalles técnicos plegados.
5. **Chat:** fondo cálido; barra con estado de la red y tok/s; lista de conversaciones a la izquierda (K4) con "Nueva conversación" y la ruta local; línea "Recepcionista: resumen al día (N tokens)"; mensajes; **Continuar** cuando llegó al límite (K3a) y **Retomar** cuando se cortó por una falla (reenvía el pedido con lo ya recibido como historial); los ajustes de K3a (contexto máximo, respuesta máxima, pensar, resumen de la recepcionista on/off, volver a valores por defecto) **detrás del botón Ajustes**.

## Terminado
`docs/reportes/K5.md` con las cinco líneas de CLAUDE.md + **capturas de cada pantalla** (Playwright o la herramienta que tengas, contra la app real con Qwen3-0.6B en 2 procesos; si no podés capturar, decilo) en `docs/reportes/K5-crudos/`. Revisión de accesibilidad básica (foco, etiquetas, contraste). fmt, clippy `-D warnings`, test en verde; tests de los endpoints nuevos (`/api/red`, récord). Commits con `-s`. Sin push ni PR. Nada tuyo corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + abrir la app (`dei app` o `dei-escritorio`) y recorrer las 5 vistas (pasos en el reporte).

## Predicción (Opus)
Entra en el tope si se reusa la página actual por vistas; lo más largo es `/api/red` y el arranque del anfitrión desde la app. **Nulo:** arrancar el anfitrión desde la app no entra en 2,5 h → dejar la vista con datos reales de un anfitrión lanzado por script y anotarlo.
