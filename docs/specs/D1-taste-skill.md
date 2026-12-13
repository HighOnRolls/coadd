# D1 — Pasada de diseño gráfico con Taste Skill sobre la app Suma

**Modelo: Sonnet 5.5. Tope: 2 h. Hora de corte: 01:30.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Arrancá desde la rama de S1 (`t/s1-auditoria-seguridad`). Reporte breve (5 líneas).

## Contexto
El usuario pidió correr **Taste Skill** (github.com/leonxlnx/taste-skill, MIT, v2.5.x) sobre el diseño gráfico de la app. Opus la clonó en `D:\dev\herramientas\taste-skill\` (commit 952435f). Leé sus instrucciones desde `D:\dev\herramientas\taste-skill\skills\taste-skill\SKILL.md` y sus `references/`; **no la copies a `.claude/skills`** del repo ni de tu usuario. **No instales sus hooks ni plugins** (su `gate.mjs` es un Stop hook): usá sus instrucciones y, si querés, sus scripts de chequeo (`copy-lint`, `consistency`, `shoot`) a mano, con Node 22 y Edge (`CHROME_PATH`).
Ojo: la skill está pensada para **sitios web de empresas**; Suma es una **app de escritorio** (página local en WebView2). Tomá lo que aplique: jerarquía, tipografía, paleta, espaciado, consistencia, microcopia, estados, accesibilidad. No conviertas la app en una landing page.

## Reglas que no cambian (decisiones del usuario)
- Nombre provisorio en pantalla "Suma" (todavía no hay nombre definitivo: dejá el nombre en **una sola constante** fácil de cambiar).
- Fondo gris sólido con símbolos matemáticos (tema Claro), Oscuro y Personalizado (K6); chat con fondo propio; 5 vistas (K5); ajustes plegados detrás de engranajes; Freedoom en la espera; aviso de privacidad nivel A; contraste ≥ 4,5:1.
- Nada de fuentes o fotos bajadas de internet en tiempo de ejecución; si la skill sugiere fuentes, empaquetalas solo si son OFL y anotalas en THIRD_PARTY.md.

## Qué hacer
1. Aplicar la skill a la página (`crates/dei-cli/src/pagina.html` y lo que corresponda): revisión de cada vista, ajustes de tipografía/escala/espaciado/color/estados vacíos/microcopia, sin cambiar funcionalidad ni endpoints. Respetá el token de sesión de S1 en los pedidos.
2. Capturas **antes y después** de las 5 vistas en Claro y Oscuro (`docs/reportes/D1-crudos/`), y la lista de cambios con el porqué en el reporte.
3. Regresión: verificación de UI de K6 (contraste, consola, foco, chat) y prueba de punta a punta verdes.

## Terminado
fmt, clippy `-D warnings`, `cargo test --workspace` verdes; `docs/reportes/D1.md` (5 líneas). Commits con `-s`. Sin push ni PR. Nada corriendo al terminar.
