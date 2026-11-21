# ADR-0008: Reutilización de código ajeno
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
Se toman ideas de varios proyectos con licencias distintas; hay riesgo de mezclar licencias o copiar código que no se entiende.
## Decisión
Copia directa solo de dependencias (ggml, libp2p, Tauri). El resto es reimplementación o referencia, y se anota en `THIRD_PARTY.md`.
## Alternativas descartadas
- Adaptar código de las fuentes: mezcla de licencias y código que no entendemos entero.
## Consecuencias
Más trabajo de implementación propia. Trazabilidad completa de ideas e influencias en `THIRD_PARTY.md`.
