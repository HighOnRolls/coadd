# ADR-0004: Formato de expertos
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
Para repartir expertos entre nodos hay que poder cargarlos y verificarlos por separado.
## Decisión
GGUF partido por experto, con un manifiesto firmado que lista los hashes.
## Alternativas descartadas
- GGUF entero: obliga a cada nodo a manejar el archivo completo y no permite verificar por experto.
## Consecuencias
Hace falta una herramienta que separe expertos (módulo 06) y un manifiesto firmado (módulo 10).
