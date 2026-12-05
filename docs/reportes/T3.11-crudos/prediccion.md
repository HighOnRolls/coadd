# Predicción de Opus (copiada de la spec, anotada antes de medir; 2026-12-05 ~05:20)

- Sin prefetch: comprometido máx. <= línea base + 1,5 GB y paginación sin crecer.
- Carga del bloque de 4-5 s a 1-3 s; primer token más lento (+2 a +10 s).
- Con tope 6 GB: working set <= 6,3 GB y tok/s cae 15-50 % respecto de sin tope.
- Nulo: "sin cambios" (el prefetch no cambia nada: mismo comprometido, misma carga, mismo tok/s).
