# T0.7 - Prueba de reparto por capas con el RPC de llama.cpp (DESKTOP-3HOB43F)

Solo hechos medidos. La interpretación la hace quien lee. Generado por `scripts/informe-rpc.ps1` desde `docs/benchmarks/crudos-rpc/`.

## 1. Equipos

|  | Principal | Segunda |
| --- | --- | --- |
| Nombre | DESKTOP-3HOB43F | MELINA |
| CPU | Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 4 hilos usados (medido: principal-A.json) | AMD Ryzen 5 5625U with Radeon Graphics, 6 hilos usados (medido: `melina-D.json`) |
| RAM | 16 GB (spec) | 15,4 GB (spec); el nodo informó 15724 MiB totales y 6321 MiB libres al arrancar (dato del usuario) |
| Red | Wi-Fi "NET-72A4" (adaptador "Wi-Fi 3"), 192.168.1.85, enlace de 433,3 Mbps (medido) | Wi-Fi, 192.168.1.166 (spec) |
| Energía | Plan "Alto rendimiento"; ahorro de energía del Wi-Fi en corriente = 0 (rendimiento máximo); ambos leídos con `powercfg` | Enchufada y plan "Mejor rendimiento" (dicho por el usuario, sin lectura propia) |

**Condición de Wi-Fi de MELINA.** (a) = configuración original; el valor de su ahorro de energía **se perdió** (sección 10). (b) = ahorro de energía en 0 (rendimiento máximo) con `nodo-rpc.ps1 -Wifi maximo`. Al terminar, `-Limpiar` lo dejó en 0, sin restaurar el original.

## 2. Build y comandos

- llama.cpp `d81235049384534c167caea52b85a694f6103d14` (ggml-org/llama.cpp, `llama.cpp : bump version to 0.6.0 (#29997)`), el mismo commit que trae `llama-cpp-sys-2` 0.1.161. Se bajó con `git fetch --depth 1 origin <commit>` porque la fuente publicada en el crate está recortada (faltan `CMakeLists.txt`).
- Compilador: MSVC 19.51.36260.0 x64. Versión informada por el binario: `0.6.0-dev (build 1, commit d812350)`.
- Opciones de CMake, exactas (`principal-cmake-opciones.txt`): `-S src -B build -G "Visual Studio 18 2026" -A x64 -DGGML_RPC=ON -DGGML_NATIVE=OFF -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON -DGGML_AVX512=OFF -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DBUILD_SHARED_LIBS=ON`
- Targets compilados: `llama-bench`, `ggml-rpc-server` y `llama-completion`. En este commit no existe `llama-cli` como target (el ejecutable `llama` exige el servidor, desactivado) y `rpc-server` se llama `ggml-rpc-server`. La generación greedy usa `llama-completion`.
- `ggml-rpc-server` tiene caché local de tensores (`-c`) y se usó. Arranque: `ggml-rpc-server.exe -H 192.168.1.166 -p 50052 -t 6 -c`.
- Comandos de `llama-bench` (campo `comando` de cada resumen):
  - A: `llama-bench -m D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf -t 4 -p 512 -n 128 -r 5 -o json -ngl 0`
  - B_a: `llama-bench -m D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf -t 4 -p 512 -n 128 -r 5 -o json --rpc 192.168.1.166:50052 -ngl 9`
  - B_b: `llama-bench -m D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf -t 4 -p 512 -n 128 -r 5 -o json --rpc 192.168.1.166:50052 -ngl 9`
  - C: `llama-bench -m D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf -t 4 -p 512 -n 128 -r 5 -o json --rpc 192.168.1.166:50052 -ngl 99`
  - D: `llama-bench.exe -v -m C:\dei-nodo\OLMoE-1B-7B-0924-Q4_K_M.gguf -t 6 -p 512 -n 128 -r 5 -o json -ngl 0 (en MELINA, rpc-server apagado)`
- Greedy (64 tokens, como la referencia): `llama-completion.exe -m <modelo> -t 4 -n 64 --temp 0 --top-k 1 -no-cnv -f prompt-ref.txt --rpc 192.168.1.166:50052 -ngl 9 --no-display-prompt` (B). A usa `-ngl 0` sin `--rpc`; C usa `-ngl 99`.
- `dei trazar` en MELINA: `dei.exe trazar C:\dei-nodo\OLMoE-1B-7B-0924-Q4_K_M.gguf --prompts C:\dei-nodo\prompts-ruteo.json --salida C:\dei-nodo\trazas --docs C:\dei-nodo\docs --hilos 6`.

## 3. Red: ping

p95 = valor ordenado en la posición round(0,95·(n−1)). "Caliente" = 200 pings seguidos sin pausa (`System.Net.NetworkInformation.Ping`); "frío" = `ping -n 100`. Las respuestas `<1ms` de los ping en frío cuentan 1 ms. Los archivos originales están en `crudos-rpc/`.

### Principal → MELINA

| Condición | Resp. | Perd. | Mín | Mediana | p95 | Máx | Media | > 50 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| (a) frío | 100 | 0 | 7 | 75,0 | 141 | 220 | 75,79 | 71,0 % |
| (a) caliente | 200 | 0 | 5 | 6,0 | 12 | 19 | 6,78 | 0,0 % |
| (b) frío | 100 | 0 | 5 | 6,0 | 9 | 12 | 6,12 | 0,0 % |
| (b) caliente | 200 | 0 | 4 | 5,0 | 10 | 15 | 6,06 | 0,0 % |

### MELINA → principal

| Condición | Resp. | Perd. | Mín | Mediana | p95 | Máx | Media | > 50 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| (a) frío | 99 | 1 | 6 | 10,0 | 26 | 29 | 11,94 | 0,0 % |
| (a) caliente | 200 | 0 | 4 | 5,0 | 28 | 259 | 9,75 | 3,0 % |
| (b) frío | 100 | 0 | 7 | 8,0 | 15 | 20 | 9,17 | 0,0 % |
| (b) caliente | 200 | 0 | 4 | 5,0 | 9 | 15 | 5,69 | 0,0 % |

Notas: el archivo de (a) frío MELINA→principal tiene 100 enviados y 1 perdido. El de (a) caliente MELINA→principal tiene una ráfaga de 15 muestras seguidas con 259, 36, 5, 44, 45, 51, 127, 67, 27, 110, 42, 28, 19, 81 y 22 ms. Los ping calientes de MELINA solo traen líneas `Success N`: el total de enviados se toma igual a las respuestas.

## 4. Rendimiento (llama-bench, 5 repeticiones, media ± desvío)

4 hilos en la principal, 6 en MELINA. B reparte con `-ngl 9`. B se midió en las dos condiciones de Wi-Fi; C solo en (a).

| Config | Wi-Fi | pp512 (t/s) | tg128 (t/s) | ms/token (tg) | Fuente |
| --- | --- | ---: | ---: | ---: | --- |
| A | n/a | 85,3 ± 1,1 | 24,33 ± 0,21 | 41,11 | crudo `principal-A.json` (coincide con el resumen del script) |
| B | a | 76,2 ± 1,2 | 14,95 ± 0,40 | 66,90 | resumen del script (`principal-resumen-a.json`); crudo perdido (ver errores-T0.7.md, punto 2) |
| B | b | 76,2 ± 2,6 | 16,80 ± 0,16 | 59,51 | crudo `principal-B-b.json` (coincide con el resumen del script) |
| C | a | 134,0 ± 6,1 | 18,72 ± 0,36 | 53,42 | crudo `principal-C.json` (coincide con el resumen del script) |
| D | n/a | 136,2 ± 1,4 | 23,61 ± 0,28 | 42,36 | crudo `melina-D.json` |

- A: solo local con este build. T0.4 (llama-cpp-2) dio pp512 85,5 y tg128 24,2.
- C: todo en MELINA vía RPC (todas las capas y la salida). D: `llama-bench` local en MELINA con `rpc-server` apagado y el modelo copiado en `C:\dei-nodo`.
- Una primera corrida de A dio 74,7 y 20,8 con unos 8 GB de RAM ocupados por otras aplicaciones; se descartó y se repitió con el equipo quieto (la de la tabla).

### RAM

| Config | Sistema de la principal: base → pico (MB) |
| --- | --- |
| A (n/a) | 7702,6 → 14403,1 |
| B (a) | 7378,9 → 12729,7 |
| B (b) | 8124,2 → 13312,2 |
| C (a) | 6986,8 → 11114,7 |

- MELINA, B en (b), con código sobre `melina-ram-nodo-b.csv` (89 muestras entre el inicio y el fin de B): RAM de sistema usada entre 9328,1 y 11443,0 MB; memoria del `rpc-server` hasta 2200,6 MB.
- MELINA, B y C en (a): el `ram.csv` de esa sesión **se sobrescribió** al reiniciar el nodo para (b). Solo hay una lectura a ojo del CSV pegado en el chat, sin recálculo: `rpc-server` con pico de unos 2201 MB en B y de unos 4105 MB en C. No está respaldado por un archivo.
- MELINA, D, con código sobre `melina-ram-D.csv`: RAM usada entre 7589,3 y 14480,0 MB.

### Paginación en D (MELINA)

Tiempo de carga según `D.log`: 9881 ms. Las fases se estiman: inicio de D = primera fila + 2 s (el script espera 2 s antes de lanzar llama-bench); fin de carga = inicio + "load time" de D.log.

| Fase | Muestras | Páginas/s máx | Páginas/s media | Escritas al pagefile/s máx | RAM usada máx (MB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| carga | 9 | 3487387 | 387673,9 | 0 | 14412,6 |
| medición | 32 | 53 | 2,7 | 0 | 14480,0 |
| medición (mitad final) | 16 | 31 | 2,1 | 0 | 14463,6 |

Páginas/s incluye las del mmap del modelo; por eso se registran también las escritas al pagefile, que solo suben con presión de memoria. En la principal, sin presión de memoria, una corrida de prueba dio unas 1052 páginas/s de media en la mitad final y otra 13,9: el valor depende de la caché del archivo.

## 5. Reparto de capas observado (logs de `llama-bench -v`)

**Config B** - load_tensors: offloaded 9/17 layers to GPU
- CPU: capas 0, 1, 2, 3, 4, 5, 6, 7
- RPC0: capas 8, 9, 10, 11, 12, 13, 14, 15, 16
- Buffers: CPU_Mapped 2259,19 MiB; CPU_REPACK 1505,25 MiB; RPC0[192.168.1.166:50052] 2022,01 MiB

**Config C** - load_tensors: offloaded 17/17 layers to GPU
- RPC0: capas 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16
- Buffers: CPU_Mapped 55,27 MiB; RPC0[192.168.1.166:50052] 3961,35 MiB

La capa 16 es la de salida. En B, `-ngl 8` deja 7 capas repetitivas más la salida en MELINA y 9 en la principal; con `-ngl 9` quedan las capas 8 a 15 y la salida en MELINA, y las 0 a 7 en la principal. `MUL_MAT_ID` (operaciones MoE) funciona por RPC en este commit: B y C corren sin errores con los expertos en `RPC0`.

## 6. Greedy contra la referencia

Referencia: 64 tokens (no 128), 241 caracteres, hecha con llama-cpp-2 0.1.161 en la principal. Las corridas usan `llama-completion` de este build; la comparación es por texto.

| Corrida | Caracteres | Primer carácter distinto de la referencia |
| --- | ---: | ---: |
| A | 243 | ninguno (prefijo igual a la referencia) |
| B_0 | 225 | 5 |
| B_1 | 225 | 5 |
| B_2 | 225 | 5 |
| C | 243 | ninguno (prefijo igual a la referencia) |

- Las tres corridas de B son idénticas entre sí: sí.
- Alrededor de la diferencia, B: `\n  1. The ne` y referencia: `\n  • The net`.
- Los primeros tokens de la referencia son 27, 535, 50276, 5817, 380. Que la diferencia esté en el token de índice 3 es una **inferencia** (":", "\n\n" y dos espacios ocupan los caracteres 0 a 4); no se tokenizó el texto de B.
- La referencia no trae logits: no se puede anotar el margen entre el primero y el segundo en ese token.
- A (solo local) y C (todo en MELINA) reproducen la referencia; solo B, que mezcla las dos CPU capa por capa, difiere.

## 7. Trazas de ruteo: MELINA contra la principal

Los seis prompts de `prompts-ruteo.json` (mismo archivo en las dos PC, hash igual) y 128 tokens generados. Las trazas de MELINA llegaron en `resultados-melina.zip` (SHA-256 `b722f022484d4e34fe83a134ad9f9597bf55c939b4b839e70b277d7e40130283`, verificado en la principal). Se compararon con `scripts/comparar-trazas.ps1`. El ruteo de la fase generada solo se compara hasta el primer token generado distinto (después los contextos divergen).

Dos cosas distintas, en columnas distintas: el **primer token generado distinto** (k = índice entre los generados, desde 0) y el **primer par token×capa con conjunto de expertos distinto** (k y capa).

| Prompt | Tokens del prompt distintos | Primer token generado distinto (k) | Primer par con ruteo distinto |
| --- | ---: | ---: | --- |
| codigo-rust | 0 | 87 | k=0, capa 13 (generado) |
| datos | 0 | 30 | k=0, capa 9 (generado) |
| dialogo | 0 | 20 | k=1, capa 3 (generado) |
| matematica | 0 | ninguno (128 iguales) | k=2, capa 6 (generado) |
| prosa-en | 0 | 24 | k=4, capa 3 (generado) |
| prosa-es | 0 | 30 | k=5, capa 9 (generado) |

| Prompt | Pares del prompt | Conjunto distinto | Solo orden distinto | Pares generados comparados | Conjunto distinto | Solo orden distinto |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| codigo-rust | 5088 | 0 | 0 | 1408 | 133 | 255 |
| datos | 5872 | 0 | 0 | 496 | 53 | 101 |
| dialogo | 4784 | 0 | 0 | 336 | 32 | 63 |
| matematica | 5744 | 0 | 0 | 2048 | 187 | 376 |
| prosa-en | 4848 | 0 | 0 | 400 | 36 | 67 |
| prosa-es | 4896 | 0 | 0 | 496 | 38 | 106 |

- Fase prompt: 31232 pares token×capa, 0 con conjunto distinto y 0 con solo el orden distinto. Pesos: 249856 de 249856 idénticos en los archivos.
- Fase generada (hasta el primer token distinto): 5184 pares (324 tokens), 479 con conjunto distinto (9,24 %) y 968 con solo el orden distinto. Pesos idénticos: 0 de 40760.
- Diferencia absoluta máxima de pesos en la fase generada, por prompt (incluye capas posteriores a un cambio de ruteo): `codigo-rust` 0,0700; `datos` 0,1028; `dialogo` 0,0903; `matematica` 0,0095; `prosa-en` 0,0996; `prosa-es` 0,0549.

### Detalle de los pares con conjunto distinto

Los expertos de las trazas vienen ordenados de mayor a menor peso (verificado en 14 816 filas), así que la posición es el ranking en el top-8. "Sale" = está en la principal y no en MELINA; "entra" = al revés. Con más de un experto distinto se emparejan por orden de peso.

**Tres cifras, como hechos (sin interpretar):**
- 405 de 479 pares con conjunto distinto (84,6 %) difieren en un solo experto.
- En la primera capa con diferencia de cada token, el experto que sale era el 8.º del top-8 de la principal (posición 7) en 182 de 204 expertos que salen (89,2 %).
- Mediana de la diferencia absoluta de peso entre el experto que sale y el que entra: 0,00013 en la primera capa de cada token, y 0,00056 en los 479 pares.
**Los 479 pares** (no son independientes: las capas siguientes de un token con una diferencia reciben un estado ya distinto).

- (a) Expertos distintos por par: 1 → 405; 2 → 15; 3 o más → 59.
- (b) Posición en el top-8 de la principal del experto que sale (0 = el de mayor peso): 0=18, 1=29, 2=33, 3=38, 4=41, 5=54, 6=83, 7=416.
- (c) Peso del que sale (principal): mediana 0,02671, media 0,03397, máximo 0,17954. Peso del que entra (MELINA): mediana 0,02640, máximo 0,55974. Diferencia absoluta entre ambos: mediana 0,00056, media 0,00652, máximo 0,48044. Peso del que sale sobre el top-1 de la principal: mediana 0,343.

**Solo la primera capa con diferencia de cada token** (sin arrastre): 193 tokens de 324 generados comparados (59,6 %).
- Expertos distintos: 1 → 188; 2 → 1; 3 o más → 4.
- Posición en el top-8 de la principal del que sale: 0=0, 1=2, 2=1, 3=1, 4=3, 5=5, 6=10, 7=182.
- Peso del que sale: mediana 0,02245, máximo 0,06389. Diferencia absoluta de peso entre el que sale y el que entra: mediana 0,00013, media 0,00083, máximo 0,04277.
- Capa de la primera diferencia: capa 0=11, capa 1=28, capa 2=11, capa 3=21, capa 4=14, capa 5=11, capa 6=18, capa 7=13, capa 8=9, capa 9=14, capa 10=10, capa 11=8, capa 12=9, capa 13=7, capa 14=9.

## 8. Sobrecarga de la traza (3 rondas, tokens/s de generación)

Columna "Diferencia contra sin traza (+ = más rápido)". En MELINA, "sin traza" fue el más lento en las 3 rondas (22,5; 21,1 y 23,4, contra al menos 23,1 en los otros modos, según la salida de consola de `dei trazar` que pasó el usuario) y siempre corre primero: probable efecto de calentamiento por el orden, sin conclusión.

**MELINA**

| Modo | tg (t/s) media | desvío | Diferencia contra sin traza (+ = más rápido) |
| --- | ---: | ---: | ---: |
| sin traza | 22,35 | 1,20 | 0,0 % |
| solo tiempos | 23,69 | 0,51 | 6,0 % |
| solo ruteo | 23,86 | 0,10 | 6,7 % |
| tiempos y ruteo | 23,91 | 0,06 | 6,9 % |

**principal**

| Modo | tg (t/s) media | desvío | Diferencia contra sin traza (+ = más rápido) |
| --- | ---: | ---: | ---: |
| sin traza | 23,35 | 0,98 | 0,0 % |
| solo tiempos | 23,86 | 0,42 | 2,2 % |
| solo ruteo | 22,77 | 2,20 | -2,5 % |
| tiempos y ruteo | 23,77 | 0,33 | 1,8 % |

## 9. Estimación (paso 6) - ES ESTIMACIÓN, NO MEDIDA

Fórmulas: costo de red de C = t_C − t_D. Costo de red de B = t_B − (t_A·f_A + t_D·f_D), con f_A = 8/17 y f_D = 9/17 (capas por dispositivo según el log). En B la capa de salida (la 16) está en MELINA, por eso cuenta como remota. Se da también la forma simple 1/tg_B − 1/tg_A. D está medida en MELINA.

| Magnitud | ms por token |
| --- | ---: |
| t_A | 41,11 |
| t_D | 42,36 |
| t_C | 53,42 |
| t_B (a) | 66,90 |
| t_B (b) | 59,51 |
| Referencia de B: t_A·f_A + t_D·f_D | 41,77 |
| **Costo de red C** | 11,05 |
| **Costo de red B (a)** / forma simple | 25,13 / 25,80 |
| **Costo de red B (b)** / forma simple | 17,74 / 18,40 |

Equivalencia en RTT (principal → MELINA; B(a) y C con los RTT de (a), B(b) con los de (b)):

| Caso | Costo / RTT caliente mediana | Costo / RTT caliente p95 | Costo / RTT frío mediana | Costo / RTT frío p95 |
| --- | ---: | ---: | ---: | ---: |
| B en (a), RTT de (a) | 4,19 | 2,09 | 0,34 | 0,18 |
| B en (b), RTT de (b) | 3,55 | 1,77 | 2,96 | 1,97 |
| C en (a), RTT de (a) | 1,84 | 0,92 | 0,15 | 0,08 |

Proyección ingenua del reparto por expertos: tiempo de A + 16 × RTT por token.

| Condición | RTT usado | RTT (ms) | ms/token | tok/s |
| --- | --- | ---: | ---: | ---: |
| (a) | caliente mediana | 6,0 | 137,1 | 7,29 |
| (a) | caliente p95 | 12,0 | 233,1 | 4,29 |
| (a) | frío mediana | 75,0 | 1241,1 | 0,81 |
| (b) | caliente mediana | 5,0 | 121,1 | 8,26 |
| (b) | caliente p95 | 10,0 | 201,1 | 4,97 |
| (b) | frío mediana | 6,0 | 137,1 | 7,29 |

## 10. Limitaciones y datos perdidos

- `ram.csv` de MELINA para B y C en (a): se sobrescribió al reiniciar el nodo para (b) (el script borra `ram.csv` al arrancar). Solo existe la lectura a ojo del chat.
- `estado.json` de MELINA: una corrida de `-BenchLocal` con una copia vieja del script ejecutó el arranque completo y dejó `suspension_ac_s=0` y `wifi_ahorro_ac=0`, que ya eran los valores modificados. La suspensión original se repuso a mano (3600 s, dato del usuario). **El valor original del ahorro de energía del Wi-Fi no se conserva en ningún registro**; `-Limpiar` lo dejó en 0 sin restaurar. Se infiere, sin certeza, que no era 0, por la diferencia entre (a) y (b).
- `B.json`, `B.log` y `B-ram-principal.csv` de la corrida B en (a) se sobrescribieron con los de (b) (mismo nombre de archivo para las dos condiciones). Las cifras de B en (a) están en `principal-resumen-a.json`.
- `-Limpiar -BorrarCarpeta` en MELINA borró todo salvo `resultados-melina.zip` (2 128 061 bytes) y no avisó: borraba con `-ErrorAction SilentlyContinue`. La causa concreta no se verificó. Un archivo en uso (el zip recién mandado por mail) es una hipótesis que el script reproduce con un archivo bloqueado a propósito. Ahora avisa y lista lo que no pudo borrar.
- La salida del propio `-Limpiar` en MELINA no se guardó; solo la verificación posterior (sin reglas `DEI-*`, suspensión en corriente 0x00000e10, caché `llama.cpp\rpc` borrada, sin `ggml-rpc-server`).
- La spec v3 no estaba en el disco de la principal; se trabajó con el resumen de sus ajustes (ver `docs/specs/T0.7-prueba-rpc.md`).
- Los `.jsonl` de trazas de MELINA no se commitean (`trazas/` está en `.gitignore`); el SHA-256 del zip que los trajo está en la sección 7.

## 11. Archivos

- `docs/benchmarks/rpc-DESKTOP-3HOB43F.json`: todas las cifras de este documento.
- `docs/benchmarks/crudos-rpc/`: archivos originales de las dos PC (los de MELINA salen del zip; `melina-ping-frio-b.txt` está en UTF-16, tal como salió de PowerShell 5.1).
- `docs/benchmarks/tiempos-capa-MELINA.json` y `.md`: tiempos por capa de `dei trazar` en MELINA.
- `scripts/prueba-rpc.ps1`, `scripts/nodo-rpc.ps1`, `scripts/ping-caliente.ps1`, `scripts/comparar-trazas.ps1`, `scripts/detalle-diferencias-ruteo.ps1` e `scripts/informe-rpc.ps1`.
