# E3d — Caché de expertos (simulación A + lecturas B) y mesh-llm rc.2 (C)

**Propuesta de acceso (al principio, como pide CLAUDE.md):** para repetir mesh-llm entre PC y MELINA hace falta una regla de firewall de entrada (UDP/TCP 4190–4199, red privada) en la PC y, quizá, en MELINA; no soy administrador y no la pude crear. Igual no cambia el resultado de C (ver abajo: el planificador descarta nodos solo-CPU aun con conexión directa), así que solo vale la pena si mesh-llm cambia el cálculo de capacidad.

1. Hecho: **A** (`scripts/e3d-simular.py`): ninguna política le gana a la LRU en más de +1,7 % de tok/s (hasta +3,3 % en el mejor punto de un barrido de capacidad); **B** (`scripts/e3d-lecturas.ps1`): MELINA lee a **49,0 KiB por lectura** (≤ 128 KiB), 2 400–5 600 lecturas/s, cola ≈ 0,5–1,0, 0,12–0,28 GB/s, 67–124 MB de disco por token; **C**: mesh-llm 0.81.0-rc.2 (publicada 2026-12-05; la estable "Latest" sigue siendo 0.80.0 del 2026-11-16) **sigue sin repartir solo-CPU**: con dos nodos CPU conectados directos (RTT 5–7 ms) el planificador excluye a ambos con `missing_vram`; por LAN PC↔MELINA ni llegaron a conectarse (timeout, firewall de entrada). No hay tok/s de mesh-llm repartido, así que no se midió contra DEI.
2. Pruebas: A: `python -I scripts/e3d-simular.py docs/reportes/E3a-crudos docs/reportes/E3d-crudos/simulacion-A.md docs/reportes/E3d-crudos/simulacion-A.json` (reusa la traza de E3a, se reprocesó el crudo, no se volvió a medir; 104 s). B: `scripts/e3d-lecturas.ps1` lanzado con `Start-Process` (gpt-oss-120b PC 0–6 + MELINA 7–35, binario `dei.exe` de E3c, mismo sha256 `9695C426…BDB5` en PC y MELINA, bloque 7–35 recortado de nuevo con sha256 `828943E5…727C`, igual al de E3c), 1 calentamiento + 4 pedidos de 128 tokens, muestreador en MELINA de 1 s (`scripts/e3d-muestreador.ps1`, probado 10 s antes, una fila escrita por segundo), resumen con `python -I scripts/e3d-resumen-lecturas.py docs/reportes/E3d-crudos/B docs/reportes/E3d-crudos/resumen-B.md`. C: `scripts/e3d-mesh.ps1` (variante A, ambos `--llama-flavor cpu`, PC+MELINA por LAN) y `scripts/e3d-mesh-local.ps1` (dos instancias por loopback en la PC). No se corrió `cargo` (no se tocó código Rust), así que fmt/clippy/test no aplican. Crudos en `docs/reportes/E3d-crudos/` (`A`: simulacion-A.*, `B/`, `B-intento1-sin-contadores/`, `C/`).
3. Desvíos: (a) **capacidad de A**: la spec pedía ~6 GB y no hay working set de T3.x para el bloque 7–35; usé 6 GB y agregué un barrido (6–30 GB) porque con 6 GB la simulación predice 661 MB/token y E3c midió 257. (b) **B, intento 1** (`B-intento1-sin-contadores/`): el muestreador lanzado con `Start-Process` remoto murió al cerrarse el SSH (regla ya conocida) y no escribió nada; en ese intento además los pedidos 1 y 2 fallaron (`sesion_desconocida` / nodo caído tras "sesión liberada por inactividad" en el arranque frío: hipótesis, sin verificar). Se rehízo entero con el muestreador atado a su propio `ssh` (en `B/`); los 5 pedidos del 2.º intento fueron válidos. El muestreador quedó vivo en MELINA al matar su `ssh` y lo maté por PID (6856 y 13948; verifiqué que el CSV dejó de crecer). (c) **B, tok/s no comparables** como pide la spec: T3.15 compiló en la PC durante parte de la corrida (columna `cargo/rustc`, 4 de 5 pedidos con `cargo`/`rustc` vivo en el momento de cerrar el pedido; CPU media de la PC 11,8–15,9 %, máx 38–57 %). (d) B usó la ventana de generación "últimos 128/tps s" de cada pedido (el resto es proceso del prompt) y 4 pedidos válidos en vez de 3. (e) Faltó el criterio: la regla de decisión no cubre "lecturas chicas y A < +30 %" (ver más abajo). (f) **C**: la spec pide mesh-llm por LAN PC↔MELINA; no conectó, y agregué la variante por loopback para saber qué dice el planificador (no es un reparto PC+MELINA ni se midió tok/s). (g) Limpieza: borré en MELINA `dei-E3d.exe`, `gptoss-7-35.gguf`, el muestreador, el CSV y `C:\Users\dei\meshllm-e3d`; en la PC `D:\dev\tmp\meshllm-e3d`, `mesh2` y mis temporales; libres en MELINA 85,1 GB. 0 procesos míos vivos (verificado `Get-Process` en las dos máquinas; el `dei-relay` y su vigía no se tocaron). La tarea programada de prueba `E3dMuestreo` (solo interactiva, no corrió) se borró.
4. Dudas: **Hechos medidos**: tabla A y B abajo; la LRU de páginas predice 661 MB/token contra 257 MB medidos en E3c (error +157 %; el nulo "sin caché" +497 %); con 14 GB la LRU predice 241 MB (error −6 %), o sea el nodo real retiene del orden de 14 GB y no 6. **Hipótesis (sin medir)**: (i) en B, 112–124 MB/token (pedidos 2–4) contra 257 de E3c puede deberse a otro estado de caché (E3c fue por Wi-Fi y arrancó con otro historial); no se midió la causa. (ii) El firewall como causa del timeout de mesh-llm: lo respaldan dos pruebas TCP (MELINA→PC:4191 y PC→MELINA:4192, ambas sin conexión, con un listener de PowerShell) y que no hay reglas visibles ni soy administrador, pero no probé una regla abierta. **Decisión de Opus:** la regla de decisión de la spec deja un hueco: dice "lecturas ≤ 128 KiB y A > +30 % → D", "lecturas grandes y ganancia → C", "A < +15 % y lecturas grandes → cerrar"; mi caso es lecturas chicas (49 KiB) y A < +3,3 %, o sea ninguna de las tres. Lectura literal: **D no es candidata** (A no llega a +30 %). El cierre de "la línea del nodo que pagina" exigía lecturas grandes, que no se cumple; yo lo cerraría **por política** (elegir qué expertos retener no da nada) y dejaría abierto solo el tamaño de lectura (a 2,83 GB/s en vez de 0,55 el mismo LRU pasaría de 0,80 a 3,60 tok/s en la simulación con 6 GB, ×4,5, supuesto no medido), que es una idea distinta a una caché y que E3c (lote con `PrefetchVirtualMemory`) no logró. Modelo nulo de A: el conjunto fijo al azar (9,7 % de aciertos) y "sin caché" quedan muy por debajo; ninguna política nueva (LFU, fijar+LRU) le gana a la LRU, y la LFU con vida media larga rinde peor que la LRU (aciertos 37,0 % contra 57,7 %). Sesgos de A: 6 prompts de un turno, 128 tokens, caché fría por prompt (igual que E3a); el tronco por capa (33 MB) sale de E3a, no de la cabecera.
5. Siguiente: (1) cerrar las políticas de caché de expertos (LFU, fijar el más usado) y, si se sigue, medir solo "lecturas grandes sin caché" con otro mecanismo que no sea el prefetch de E3c (por ejemplo `FILE_FLAG_NO_BUFFERING` por franja de 4,4 MB en un hilo aparte con adelanto real); (2) tomar la capacidad real de caché del nodo (≈14 GB según el barrido) antes de más simulaciones; (3) mesh-llm: dar por cerrado el CPU-CPU también en 0.81.0-rc.2 (`missing_vram` idéntico a 0.80.0); reabrir solo si una versión cambia el cómputo de capacidad.

## Tabla A — simulación (bloque 7–35, 6 GB, traza de E3a: 6 prompts, 768 tokens generados; `E3d-crudos/simulacion-A.md/.json`)

Supuesto: el token es espera de disco más un resto fijo. Calibrado con E3c: 1,955 tok/s = 512 ms; 257 MB a 0,55 GB/s = 467 ms; resto fijo 44 ms. Columna "2,83 GB/s" = hipótesis de lecturas grandes (solo vale si la política lee en bloques de 4,4 MB).

| política | aciertos | MB/token | tok/s a 0,55 GB/s | ganancia vs (1) | tok/s a 2,83 GB/s | ganancia vs (1) |
|---|---|---|---|---|---|---|
| (1) LRU de páginas (64 KiB) | 57,4 % | 661 | 0,80 | 0,0 % | 3,60 | 0,0 % |
| (2) LRU de expertos enteros | 57,7 % | 649 | 0,82 | +1,7 % | 3,65 | +1,5 % |
| (3a) LFU envejecido, vida media 16 | 53,1 % | 719 | 0,74 | −7,9 % | 3,35 | −7,0 % |
| (3b) LFU, vida media 64 | 39,4 % | 929 | 0,58 | −28,1 % | 2,68 | −25,5 % |
| (3c) LFU, vida media 256 | 37,0 % | 966 | 0,56 | −30,9 % | 2,59 | −28,0 % |
| (4) tronco fijo + 50 % más usados del pedido + 50 % LRU | 57,0 % | 660 | 0,80 | +0,1 % | 3,61 | +0,1 % |
| nulo: conjunto fijo al azar | 9,7 % | 1385 | 0,39 | −51,4 % | 1,87 | −48,0 % |
| sin caché | 0,0 % | 1533 | 0,35 | −56,0 % | 1,71 | −52,6 % |

Mejor política contra (1): (2), **+1,7 %** de tok/s. Barrido de capacidad (MB/token; E3c midió 257):

| capacidad | (2) LRU expertos | (3a) LFU 16 | (4) fijar+LRU | ganancia (4) vs (2) a 0,55 GB/s | ganancia de la mejor vs (2) a 2,83 GB/s |
|---|---|---|---|---|---|
| 6 GB | 649 | 719 | 660 | −1,5 % | +0,0 % |
| 10 GB | 406 | 389 | 416 | −2,2 % | +3,3 % |
| 14 GB | 241 | 247 | 260 | −6,9 % | +0,0 % |
| 18 GB | 163 | 161 | 163 | 0,0 % | +0,7 % |
| 22 GB | 118 | 115 | 119 | −0,7 % | +1,3 % |
| 30 GB | 59 | 58 | 81 | −21,4 % | +0,3 % |

## Tabla B — lecturas de MELINA durante la generación (`E3d-crudos/resumen-B.md`; 1 muestra/s, ventana = últimos 128/tps s)

| pedido | tok/s (no comparable: T3.15 compilaba) | muestras | KiB por lectura (ponderado) | lecturas/s | GB/s | MB de disco por token | cola de lectura media | cola actual media | RAM libre mín (MB) |
|---|---|---|---|---|---|---|---|---|---|
| 1 (calentamiento) | 1,057 | 120 | 48,9 | 2 397 | 0,12 | 113 | 0,49 | 0,58 | 204 |
| 2 | 2,268 | 56 | 49,1 | 5 635 | 0,28 | 124 | 0,98 | 1,16 | 174 |
| 3 | 2,217 | 57 | 49,0 | 5 219 | 0,26 | 117 | 0,92 | 0,89 | 219 |
| 4 | 2,144 | 59 | 49,0 | 4 834 | 0,24 | 112 | 0,89 | 0,66 | 192 |
| 5 | 2,046 | 62 | 48,9 | 2 771 | 0,14 | 67 | 0,55 | 0,76 | 210 |

Comparación con E3a (NVMe sin caché del sistema): 64 KiB QD1 al azar = 215 MB/s (324 µs por lectura); 4,4 MB de a una = 2,83 GB/s. MELINA lee en generación a ~49 KiB con cola ≈ 1: es el régimen de E3a (a), no el (b); el disco rinde 0,12–0,28 GB/s, o sea ≤ 10 % de lo que daría con lecturas de 4,4 MB. Los tok/s de esta tabla no valen contra E3c (T3.15 compilaba); sí vale el tamaño y la cola.

## Regla de decisión aplicada

| condición de la spec | medido | ¿se cumple? |
|---|---|---|
| lecturas ≤ 128 KiB y A > +30 % → candidata D | 49,0 KiB y A ≤ +1,7 % (≤ +3,3 % en el barrido) | **no** (lecturas sí, A no) |
| lecturas grandes y A con ganancia por política → C | lecturas 49 KiB | no (no son grandes) |
| A < +15 % con toda política y lecturas grandes → cerrar la línea del nodo que pagina | A < +15 % sí; lecturas grandes no | **no literal**; cerrada por política, abierta por tamaño de lectura (ver Dudas) |

## Tabla C — mesh-llm 0.81.0-rc.2 (zip `mesh-llm-v0.81.0-rc.2-x86_64-pc-windows-msvc.zip`, sha256 `27DDAC90…EB7` = el publicado; binario sha256 `8A2758FC…98FF` en PC y MELINA)

| caso | resultado | evidencia |
|---|---|---|
| Qwen3-30B-A3B Q6_K, PC + MELINA por LAN, ambos `--llama-flavor cpu`, `--split`, 4 min | **no se conectan**: MELINA `Failed to connect to f09e2efce7: timed out`; la PC `found 1 eligible [f09e2efce7:0.0GB …]; excluded []` | `C/A-melina.out`, `C/A-pc.out` (tests TCP en ambos sentidos sin conexión: hipótesis firewall) |
| mismo modelo, dos instancias CPU en la misma PC por loopback (RTT 5–7 ms, directa), 4 min | **no reparte**: `found 1 eligible [8e5113dd25:0.0GB …]; excluded [f09e2efce7:missing_vram]; blockers [missing_vram=1 …]; next_step: Check GPU visibility or lower --max-vram only after confirming backend/device detection.` (y simétrico en la otra instancia) | `C/L1-pc.out`, `C/L2-pc.out` (el intento 1 falló por `join rejected … same node key`; se corrigió con `MESH_LLM_EPHEMERAL_KEY`) |
| mesh-llm repartido contra DEI repartido (ADR-0020) | **no se midió** (no reparte) | — |

Cambio frente a 0.80.0: ninguno en lo esencial (0.80.0 también excluía nodos solo-CPU con `missing_vram`, T1.29). mesh-llm quedó borrado de las dos máquinas; los modelos Qwen se dejaron.
