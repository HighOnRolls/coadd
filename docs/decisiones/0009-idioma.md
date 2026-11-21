# ADR-0009: Idioma del proyecto
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
CLAUDE.md y T0.1 decían código en inglés y docs en español; T0.2 ya pasó el código a español. Hay que dejar una sola regla.
## Decisión
Todo en español (identificadores, comentarios, mensajes de error, commits, PR y docs/), con identificadores solo ASCII. Excepciones: términos de dependencias o estándares (GGUF, tensor, token, backend, hash), el aviso MPL de cada archivo, el texto de LICENSE y el marcador `// SAFETY:` (clippy lo exige con ese texto exacto).
## Alternativas descartadas
- Código en inglés y docs en español.
- Todo en inglés.
## Consecuencias
Si al hacer público el repo (puerta 3) se busca aporte internacional, traducir identificadores es un cambio grande; se reevalúa en esa puerta.
