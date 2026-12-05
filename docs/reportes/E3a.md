1. Hecho: microbenchmark del NVMe de MELINA sin caché del sistema y traza de ruteo de gpt-oss-120b completo (6 prompts de `prompts-ruteo.json`, 128 tokens generados c/u, `dei trazar --sin-repack --sin-sobrecarga`, 36 capas, k=4) con resumen y simulación de caché por código (`scripts/e3a-analisis.py`). **Decisión del corte: la idea A sigue** (c = 17× a, umbral 2×). Dato extra: lo que más rinde no es el paralelismo sino leer en bloques grandes (a→b = 13×; b→c solo 1,3×).
2. Pruebas: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace` en verde (código nuevo: dos flags de `trazar`, commit f0e53f3). NVMe: `scripts/e3a-nvme.ps1` en MELINA, 3 vueltas alternadas de 30 s. Traza: 2 corridas de 3 prompts en MELINA (08:53–09:05 y 09:07–09:18 hora del equipo), exit 0.
3. Desvíos: (a) se trazó el modelo entero, no el bloque 21–35 (tardó ~12 min por 3 prompts, bajo el límite de 40 min); (b) 2 corridas de 3 prompts en vez de una de 6, porque el SSH mata los procesos hijos al cerrarse y la primera corrida se lanzó con un `ssh` abierto; (c) `tiempos-capa-MELINA.*` en los crudos es solo de la 2.ª corrida (prosa-es, dialogo, datos): la 1.ª se pisó (~1,03 s por token generado, expertos 88 % del tiempo); (d) el binario de la rama se copió como `dei-E3a.exe` y se borró; la tarea programada `E3aTraza` (que nunca corrió) también. C: de MELINA al terminar: 87,106 GB libres (al empezar 87,114 GB).
4. Dudas: (i) El NVMe superó la predicción en (b) y (c); (a) cayó dentro. No se midió cómo lee realmente el mmap de llama.cpp (tamaño y profundidad de cola de los fallos de página): que sea "64 KiB QD1" es hipótesis, hace falta medirlo antes de prometer ganancia. (ii) La simulación usa caché fría por prompt, solo 128 tokens generados por prompt y 6 prompts de un solo turno; el 90,7 % del LRU sale de conversaciones cortas y puede cambiar en sesiones largas o con varios usuarios. (iii) Un conjunto fijo elegido con otros prompts rinde solo 58,5 % (el nulo al azar, 37,7 %): los expertos populares dependen del tema, no hay un conjunto universal. (iv) El bloque simulado es 21–35 con 10 GB y tronco ~0,5 GB (718 de 1920 unidades); el tronco se estimó del tamaño del archivo, no de la cabecera.
5. Siguiente: medir cómo pagina llama.cpp el bloque en MELINA (ETW/contadores de lecturas de página: tamaño y QD) y prototipar la lectura por lote de las 3 franjas de los 4 expertos apenas se conoce el top-k; la caché LRU de expertos (≈74 MB/token de disco en el bloque frente a 793 MB sin caché) parece más prometedora que el prefetch solo. Decisión de seguir con A es de Opus.

## Tabla 1: NVMe de MELINA (`FILE_FLAG_NO_BUFFERING`, 30 s por caso, 3 vueltas alternadas; crudo `E3a-crudos/nvme.csv`)

| caso | predicción de Opus | medido (media de 3 vueltas) | por vuelta | latencia mediana / p99 por lectura | ¿cae en el rango? |
|---|---|---|---|---|---|
| (a) 64 KiB QD1, azar | 150–400 MB/s | **215 MB/s** | 215,5 / 215,0 / 215,0 | 324 µs / 399 µs | sí |
| (b) 4,4 MB de a una | 1,0–1,8 GB/s | **2,83 GB/s** | 2,84 / 2,82 / 2,82 | 1,54 ms / 1,70 ms | no (arriba) |
| (c) 12 × 4,4 MB en paralelo (12 hilos) | 2,0–3,2 GB/s | **3,65 GB/s** | 3,66 / 3,64 / 3,65 | 12,9 ms / 30,3 ms | no (arriba) |

c/a = 17,0× (predicción ≥ 5×; corte ≥ 2×). Nulo trivial: "todo igual que (a)" = 1×; el cociente medido supera a ese nulo y a la predicción. Franja de experto leída: 4 407 296 B (4 406 400 B de la cabecera, MXFP4 2880×2880, alineado a 4096). Con los 3 tipos de franja, un experto de una capa = 13,22 MB.

## Tabla 2: traza (6 prompts × 128 tokens generados, bloque 21–35, 10 GB de RAM; resumen completo en `E3a-crudos/resumen-traza.md`/`.json`)

Por capa, media de las 36 capas y los 6 prompts: expertos distintos 66,8 de 128; cubren 50 % de las elecciones 9,9; 80 %: 26,2; 95 %: 47,1; el 30,9 % de los expertos de un token estaba en el token anterior. Sin nada en RAM: 1,904 GB por token (modelo entero), 0,793 GB (bloque 21–35).

| política (sobre tokens generados; caché fría por prompt) | aciertos | MB a leer por token (bloque 21–35) |
|---|---|---|
| nulo: conjunto fijo al azar de igual tamaño | 37,7 % | 494 |
| (i) LRU de unidades (capa, experto) | 90,7 % | 74 |
| (ii) fijar los más frecuentes, elegidos con los otros 5 prompts | 58,5 % | 329 |
| (ii) ídem, elegidos con el mismo prompt (cota superior, no realizable) | 96,4 % | 29 |
| (iii) expertos del token anterior | 34,2 % | 522 |
| sin caché | 0 % | 793 |

Todas le ganan al nulo salvo (iii), que queda debajo (34,2 % < 37,7 %): solo con el token anterior no alcanza. Cada fila aplica la misma capacidad (718 unidades de 13,22 MB), salvo (iii) que usa lo que cabe de un token (60 unidades).
