# Diseño: prefetch y caché de expertos (T1.32, prototipo)

Estado: prototipo implementado detrás de `dei nodo --prefetch-expertos <M>` (apagado por defecto). Sin medir en MELINA: lo medido acá es solo OLMoE en la PC, donde el modelo entra en RAM y no se espera mejora.

## Problema
Con modelos más grandes que la RAM (gpt-oss-120b en MELINA, `--sin-repack`, expertos en mmap) el paginado de expertos domina, y con texto real es mucho peor que con tokens aleatorios (T1.33: 14 M contra 5,5 M de fallos de página). El nodo está quieto el 40–68 % de cada token esperando al resto de la cadena: ese tiempo se puede usar para traer páginas antes de que hagan falta. E2 (OLMoE): con ventana de 16 tokens, el 25 % de los expertos acierta ~62 %.

## Qué se hizo
1. **Mapa de expertos** (`dei_ggml::expertos::MapaExpertos::leer`): del GGUF del bloque, para cada `blk.N.ffn_{gate,up,down}_exps.weight` (y `ffn_gate_up_exps`) el offset absoluto del tensor y los bytes por experto = `row_size(tipo, ne0) * ne1`. Se verifica que `bytes_por_experto * n_expertos` es el tamaño del tensor; si no, error. Con eso el experto `e` es la franja contigua `inicio + e*bytes`. Verificado con OLMoE (16 capas x 3 tensores x 64 expertos: contiguos, sin solapes, dentro del archivo).
2. **Registro de ruteo**: el `cb_eval` de la sesión (el mismo mecanismo de T0.5) lee `ffn_moe_topk-N` (I32 `[k, n]`) y anota los expertos de cada token en `VentanaPopularidad` (16 tokens por capa). Sin tensor de pesos ni copias grandes; si la forma no es la esperada, cuenta un descartado y el cálculo sigue.
3. **Prefetch**: tras responder un paso, `Prefetch::disparar` ordena por offset los rangos de los M expertos más usados por capa y se los pasa al hilo `dei-prefetch`, que los lee con lecturas posicionales de 1 MiB (`seek_read` en Windows, `read_at` en Linux) sobre su propio handle: el sistema operativo los deja en la caché de archivos y el mmap de llama.cpp los toma como fallos blandos. `Prefetch::detener` corta el trabajo al empezar el paso siguiente (el disco es del cálculo). Si el hilo sigue ocupado, el pedido nuevo se descarta.

## Desvíos respecto de la spec (y por qué)
- **No se usa `PrefetchVirtualMemory` ni `madvise`.** Exigen la dirección base del mmap de llama.cpp, que `llama-cpp-2` no expone; obtenerla obliga a tocar el vendor. Se usó la variante prevista como alternativa (lectura para llenar la caché del sistema). Además queda sin `unsafe` nuevo para el prefetch.
- **No se filtra por "no residentes".** Sin la dirección del mmap no se puede preguntar a `QueryWorkingSetEx`/`mincore`. Se lee todo lo pedido: lo que ya está en caché cuesta una copia a RAM (se desperdicia ancho de banda de memoria, no de disco). Con la dirección del mmap esto se resuelve y además se pasa a `PrefetchVirtualMemory`/`MADV_WILLNEED`, que no copian.
- Tradeoff de la lectura: llena la caché del sistema, no la tabla de páginas del proceso; el costo de un fallo blando por página sigue ahí. En MELINA hay que ver si alcanza.

## Qué falta
- **Pinning de expertos calientes**: mantener residentes (`VirtualLock`/`mlock` o ventana propia de cuota) los expertos más frecuentes de largo plazo, no solo los de 16 tokens.
- **Predicción con el router de la capa siguiente**: el router de la capa N+1 se puede evaluar con el estado oculto de la capa N antes de que termine su atención; traer los expertos de la N+1 durante la N. Hoy solo se usa popularidad reciente.
- **Cuota de RAM**: decidir cuántos expertos (M) caben sin desalojar lo que se usa; hoy M lo fija el usuario y el sistema operativo desaloja a su criterio. Principio "se organiza solo": M debería salir de RAM libre y del tiempo quieto medido.
- **Dirección del mmap** (ver arriba) y filtro por residencia.
- **Prefill**: durante el prompt todos los tokens entran juntos; el registro anota todas las filas y la ventana queda con los últimos 16 tokens del prompt.

## Cómo se mide en MELINA (tarea siguiente)
gpt-oss-120b repartido, `--sin-repack`, **texto real** (no tokens aleatorios), mismo plan y mismos prompts:
- Variantes: sin flag, `--prefetch-expertos 0` (control: debe dar igual que sin flag), y M en {4, 8, 16, 32} (la spec de esa tarea fija la grilla según los expertos por capa del GGUF).
- Métricas: tok/s (mediana y p95 por token) y **fallos de página** del proceso nodo (contadores del sistema, muestreados cada segundo a archivo, probado 10 s antes) con y sin el flag; bytes leídos por el hilo y trabajos cortados (`EstadisticasPrefetch`).
- Cada medición corre sola (nada en paralelo); el costo de acompañar (contadores) se mide aparte.
- Modelo nulo: "igual que sin flag"; solo cuenta como mejora si la diferencia supera el desvío entre repeticiones.
- Criterio de honestidad: si M grande empeora (la lectura compite con el paginado del cálculo), se reporta el M a partir del cual empeora.

## Medido en OLMoE (PC, i5-6500, 4 hilos, entra en RAM)
Registro + prefetch con M=16 contra apagado, 64 tokens, 5 repeticiones alternadas (crudo: `docs/reportes/T1.32-crudos/sobrecosto-olmoe.csv`):
- Sin la primera repetición de "apagado" (calentamiento, 22,2 tok/s): apagado 25,49 ± 0,02, encendido 25,22 ± 0,08 tok/s → **−1,05 %** (< 3 %).
- Con las 10 corridas: apagado 24,84 ± 1,47, encendido 25,23 ± 0,07 → +1,6 % (ruido: el desvío de "apagado" lo domina el calentamiento).
- Modelo nulo: "igual que apagado" = 0 % de diferencia; la diferencia medida está dentro de lo que el nulo no distingue con 4 repeticiones; el criterio es solo "no empeora > 3 %".
- Se mide registro + hilo juntos, no el registro solo. En esta corrida el hilo casi no trabaja: en un solo proceso no hay tiempo quieto (31 de 32 trabajos se cortaron al empezar el paso siguiente).
