# ADR-0011: Crates incrementales
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
La arquitectura tiene 11 módulos, pero casi todos son hoy solo un diseño.
## Decisión
Arrancar con 3 crates (`dei-ggml`, `dei-carga`, `dei-cli`) y sumar uno por módulo cuando una spec lo necesite.
## Alternativas descartadas
- 11 crates vacíos desde el inicio: mantenimiento y tiempo de compilación sin beneficio.
## Consecuencias
Las fronteras entre módulos se definen cuando hay código real que las justifique; puede haber que mover código entre crates al crecer.
