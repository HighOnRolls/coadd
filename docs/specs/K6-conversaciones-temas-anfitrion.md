# K6 — Conversaciones en AppData con import/export Markdown, personalización y chat del anfitrión

**Modelo: Sonnet 5.5. Tope: 2 h. Hora de corte: 11:00.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Arrancá desde `t/k5-ui-nueva`. Matar solo por PID propio. Reportá breve (las 5 líneas de CLAUDE.md, sin prosa extra).

## Decisiones del usuario (9/12)
1. **Conversaciones en AppData** (no en Documentos): `%LOCALAPPDATA%\Suma\conversaciones\` (o la carpeta de datos de la app si ya es AppData). Migrar automáticamente las que haya en `Documents\Suma\conversaciones` (K4) la primera vez y avisar en la página. Botones **Exportar a Markdown** (una conversación o todas, a la carpeta que elija el usuario: diálogo de guardado de Tauri/WebView o, si no hay, descarga del navegador) e **Importar desde Markdown** (formato que la propia exportación produce: título, fecha, turnos `## Vos` / `## Suma`; tolerante a archivos editados a mano). La ruta mostrada en el chat cambia a la nueva.
2. **El anfitrión chatea con su propia red desde la app:** chat directo contra la API local de su coordinador (`/v1` en el puerto de `puerto-api.txt`), sin unirse como miembro. Mismo chat, mismos ajustes, mismo guardado y resumen de la recepcionista.
3. **Personalización** (detrás del engranaje, sección "Apariencia"): tema **Claro** (actual: gris `#D6D6D1` con símbolos; chat cálido), **Oscuro** (fondo `#1C1D21`, símbolos `#2C2E33`, tarjetas `#26282D`, texto `#ECECE8`, mismo acento) y **Personalizado** (color de fondo, color de acento, y **imagen de fondo propia** que el usuario elige; se copia a la carpeta de datos y la sirve un endpoint local; con opción de oscurecerla para que el texto se lea). **Fuente**: Sistema / Inter / Space Grotesk / Monoespaciada, y **tamaño de texto** Normal / Grande / Muy grande. Se guarda en `ajustes.json`; contraste ≥ 4,5:1 en Claro y Oscuro (verificalo con código como en K5).

## Terminado
Tests nuevos (migración, export/import ida y vuelta con un archivo editado a mano, ajustes de apariencia, chat del anfitrión con la red de 2 procesos Qwen3-0.6B). fmt, clippy `-D warnings`, `cargo test --workspace` verdes. Capturas Claro / Oscuro / Personalizado con imagen en `docs/reportes/K6-crudos/`. `docs/reportes/K6.md` (5 líneas). Commits con `-s`. Sin push ni PR. Nada corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + la prueba de punta a punta (comando en el reporte).
