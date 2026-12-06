# E3e - ¿Leer los expertos en paralelo acelera el disco de MELINA? (microprueba, sin tocar DEI)

- **Modelo:** Sonnet 5.5. **Tope:** 75 min. **Solo MELINA** por SSH: `$k = Join-Path $env:USERPROFILE '.ssh\dei_melina'; ssh -q -i $k -o BatchMode=yes dei@192.168.1.166` (shell remoto PowerShell; un proceso lanzado por SSH muere al cerrarse la sesión: usá `Start-Process` desprendido o mantené la sesión). La PC solo para copiar archivos y escribir el reporte; no midas en la PC. Rama `t/e3e` desde `origin/main` en `D:\dev\dei-par`. Sin tocar código de `crates/`.
- **Por qué (E3d, `docs/reportes/E3d.md` en `origin/t/e3d` o en `D:\dev\dei-par`):** durante la generación, MELINA lee el disco de a **49 KiB por lectura y de a una** (cola 0,5–1), a 0,12–0,28 GB/s; el mismo NVMe da 2,83 GB/s con lecturas de 4,4 MB (E3a). Ninguna política de caché gana (A < +3,3 %). Lo que queda es el **tamaño o la cantidad en paralelo de las lecturas**. E3c probó leer en lote con `PrefetchVirtualMemory` y el disco leído fue igual con y sin: hipótesis, Windows lo ignoró con la memoria llena.
- **Pregunta:** con el mismo archivo y la memoria igual de llena, ¿cuánto rinde el disco si, cuando hacen falta los 4 expertos de una capa (~13 MB cada uno), se los toca **en paralelo** desde varios hilos, o se los lee con `ReadFile` grande, en lugar de esperar los fallos de página de a uno?

## Qué hacer
1. En MELINA, un programa chico (Python con `mmap` y `threading`, o PowerShell con .NET; lo que sea más simple) sobre un GGUF grande que **no** esté en la caché del sistema (usá `gpt-oss-120b` si está en MELINA; si no, el archivo más grande disponible; anotá cuál y su tamaño). Elegí al azar 200 regiones de 13 MB (como expertos) con una semilla fija.
2. Para que la caché del sistema no mienta: antes de cada brazo, ocupá RAM con un proceso de relleno hasta dejar ~0,3 GB libres (como estaba MELINA en E3c/E3d) y usá regiones distintas en cada brazo (no repitas regiones entre brazos).
3. Brazos (cada uno sobre sus 200 regiones, 3 repeticiones, orden rotado):
   - **a. mmap, 1 hilo** que toca una vez cada página de 4 KiB de la región (nulo: así lee hoy el runtime).
   - **b. mmap, 8 hilos** tocando a la vez páginas de 4 regiones (la región dividida en 2 tramos por hilo).
   - **c. mmap + `PrefetchVirtualMemory`** sobre las 4 regiones y después tocarlas (lo de E3c, para saber si con la RAM llena se ignora).
   - **d. `ReadFile` sin mmap** de 4 MB por llamada a un búfer propio (techo).
4. Medí por brazo: GB/s efectivos, tiempo por grupo de 4 regiones (= "una capa"), y con `Get-Counter` en paralelo `Avg. Disk Bytes/Read` y `Current Disk Queue Length`. El muestreador se prueba 10 s antes y escribe cada muestra al momento.
5. Traducí a tok/s con el mismo supuesto de E3d (el token es espera de disco + 44 ms fijos; 67–257 MB por token) y anotá que es un techo, no una medición de DEI.

## Regla de decisión (escribila con los números)
- b ≥ 2× a (y la cola sube) → spec para el runtime: tocar en paralelo los expertos elegidos de cada capa apenas se rutea (mismos datos que igual se leen; no adelanta nada).
- b < 1,3× a y d ≫ a → la palanca es el tamaño de lectura: hace falta leer los expertos fuera del mmap (caché propia de expertos, toca el vendor): solo con una ganancia predicha > +30 %.
- c ≈ a → confirmado que `PrefetchVirtualMemory` no sirve con la RAM llena; se anota en el ADR de E3c.
- Todo ≈ a → se cierra la línea del nodo que pagina.

## Terminado
`docs/reportes/E3e.md` (formato de siempre) con la tabla de los 4 brazos (media ± desvío) contra el nulo a; crudos en `docs/reportes/E3e-crudos/`; script en `scripts/`. Borrar en MELINA el programa, el relleno y lo que hayas copiado; 0 procesos tuyos. Commits con `Signed-off-by`, sin pushear.
