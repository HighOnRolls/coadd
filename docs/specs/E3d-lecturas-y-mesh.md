# E3d - Caché de expertos (simulación A + medición B) y prueba corta de mesh-llm

- **Modelo:** Sonnet 5.5. **Tope total:** 3 h. Rama `t/e3d` desde `origin/main` en `D:\dev\dei-par`, `CARGO_TARGET_DIR=D:\dev\cargo-target-par`. `--release` permitido solo para los binarios que se miden.
- **Máquinas:** la PC y MELINA (`ssh dei@192.168.1.166`). **En la PC corre T3.15 (Sonnet, compila y prueba) y en MELINA corre C0.2 B2 (Haiku, mide).** No los toques y no mates procesos que no lanzaste vos (solo por PID propio). Puertos solo 4190–4199 y 8170–8179. No toques la cuenta `prueba-dei` de MELINA ni el kit de `D:\dev\dei-resultados\kit-puerta3\`.
- **Esperas obligatorias (la regla de siempre: nada en paralelo que mida):**
  - **Parte B** arranca solo cuando `D:\dev\dei-resultados\code\C0.2-B2-estado.log` tenga una línea `fin` (B2 terminó). Consultalo cada 2 min.
  - **Parte C** arranca solo cuando `D:\dev\dei-resultados\code\T3.15-estado.log` tenga `fin` **y** no haya `cargo.exe`/`rustc.exe` vivos en la PC.
  - Mientras esperás, hacé la parte A (no usa máquinas que midan).
- **Contexto (leelo antes):** `docs/reportes/E3a.md` (traza de expertos y NVMe de MELINA), `docs/reportes/E3c.md` (gpt-oss PC+MELINA, MELINA con capas 7–35: 1,955 tok/s, 257 MB de disco por token a ~0,55 GB/s), `docs/reportes/T1.29.md` y `T1.39.md` (mesh-llm 0.80 y la medición de 2 PCs), ADR-0020 (cómo se mide), `scripts/medir-puerta.ps1`.

## Parte A - Simular políticas de caché (sin máquinas, tope 50 min)
Con la traza de E3a (expertos tocados por capa y por token), simular a la **capacidad real** del nodo de MELINA con tope (~6 GB útiles para el bloque; tomá el número del working set de T3.x si está, si no 6 GB y decilo): (1) LRU de páginas (aprox. a Windows), (2) LRU de expertos enteros, (3) frecuencia (LFU con envejecimiento), (4) fijar tronco (atención, normas, embeddings del bloque) + los expertos más usados del pedido en curso. Métrica: bytes leídos de disco por token y tasa de aciertos. Salida: tabla y la ganancia predicha de la mejor política contra (1), en % de tok/s, suponiendo que el token es espera de disco (anotá el supuesto). Script en `scripts/e3d-simular.py`, corrido con `python -I`.

## Parte B - Cómo lee el disco MELINA durante la generación (~20 min, después de B2)
Mismo armado que E3c (gpt-oss-120b, PC + MELINA, MELINA con capas 7–35, mismos binarios o el mismo commit en release). Durante 3 generaciones de 128 tokens con texto real, muestrear en MELINA cada 1 s con `Get-Counter` (o `typeperf`): `\PhysicalDisk(_Total)\Avg. Disk Bytes/Read`, `\PhysicalDisk(_Total)\Disk Reads/sec`, `\PhysicalDisk(_Total)\Disk Read Bytes/sec`, `\PhysicalDisk(_Total)\Avg. Disk Read Queue Length`, `\PhysicalDisk(_Total)\Current Disk Queue Length`, y `\Memory\Available MBytes`. Anotá la carga de CPU de la PC durante la corrida (puede estar T3.15 compilando: si es así, los tok/s de esta parte **no** son comparables y se dice; lo que importa acá es el tamaño y la cola de las lecturas). Un solo script que haga todo (`scripts/e3d-lecturas.ps1`).
- Salida: tamaño medio de lectura (KiB), lecturas por segundo, cola media, GB/s, y comparación con E3a (2,83 GB/s con 4,4 MB; 215 MB/s con 64 KiB).
- **Regla de decisión (escribila en el reporte con los números):** lecturas ≤ 128 KiB y A predice > +30 % → candidata D (caché propia con lecturas grandes). Lecturas grandes y A predice ganancia por política → C (fijar en RAM). A < +15 % con cualquier política y lecturas grandes → se cierra la línea del nodo que pagina.

## Parte C - mesh-llm, última versión (~60 min, después de T3.15)
1. Bajá la última versión publicada de mesh-llm (releases de su repo en GitHub; anotá versión y fecha) en la PC y en MELINA. Si no hay binario para Windows, compilalo solo si tarda < 20 min; si no, reportalo y terminá esta parte.
2. Repetí el intento de T1.29 con lo que haya cambiado: Qwen3-30B-A3B Q6_K repartido entre la PC y MELINA, solo CPU, conexión directa por LAN. Anotá el error exacto si no reparte (por ejemplo `missing_vram`, `split_capacity_shortfall`).
3. Si reparte: medí con las reglas de ADR-0020 (texto real, misma entrada, orden rotado, 3 vueltas) mesh-llm repartido contra DEI repartido (mismo modelo, mismas máquinas, misma sesión) con `scripts/medir-puerta.ps1` o su equivalente.
4. Al terminar, borrá mesh-llm de las dos máquinas (dejá los modelos).

## Terminado
- `docs/reportes/E3d.md` (1. Hecho · 2. Pruebas · 3. Desvíos · 4. Dudas · 5. Siguiente) con las tablas de A, B y C y la regla de decisión aplicada.
- Crudos en `docs/reportes/E3d-crudos/`. Scripts en `scripts/`.
- Commits con `Signed-off-by`, sin pushear. 0 procesos tuyos vivos en las dos máquinas.
- Si te cortan por tope, el orden de importancia es B > A > C.
