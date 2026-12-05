# Predicción anotada antes de medir (E3c)

Hora de anotación: ver `git log` de este archivo (commit anterior a toda corrida de las 6 rondas).

- Predicción de Opus (spec): con `--lote-expertos`, +20 a +60 % de tok/s sobre la línea base de la misma sesión (1,9 → 2,3–3,0).
- Puerta: >= +15 % (mediana de los 3 "con" contra la de los 3 "sin"), medianas sobre los pedidos 2–5 de cada ronda.
- Nulo: "con = sin" (cociente 1,00).
- Línea base histórica: 1,93 tok/s (T1.39, R6, mismo reparto 0–6 + 7–35).
- Mi lectura (hipótesis, sin medir): llama.cpp con mmap lee los expertos por fallos de página de trozos chicos y profundidad de cola baja; si el 64 KiB QD1 de E3a (215 MB/s) describe el mmap, el lote debería acercarse a los 2,8–3,6 GB/s, pero el cálculo de los 128 tokens y los 12 GB de RAM de MELINA pueden limitar la ganancia.
