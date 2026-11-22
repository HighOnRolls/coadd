# Errores en T0.8

Cada punto: qué pasó · causa · cómo se detectó · regla. «Ninguna» = no existe una regla que lo cubra; entonces va una propuesta. «Proyecto» = `CLAUDE.md` del repo.

1. **El paso 0 de la spec (cierre de T0.7) ya estaba hecho en `main`; no había nada que commitear.**
   - Causa: el PR #9 (`t/0.7-cierre`) ya traía las correcciones de «sin mergear», `resultados/` en `.gitignore` y `errores-fase0.md`. La spec se escribió antes de ese merge.
   - Detección: al verificar los cuatro puntos (`git ls-files`, `Select-String`, numeración de `errores-T0.7.md` del 1 al 12) antes de editar.
   - Regla: Proyecto, «Cada afirmación del reporte sobre el código se verifica con `grep`» sirvió. Propuesta: las specs que piden un «commit de cierre» de la tarea anterior nombran el PR que lo cubre, o se verifica el estado de `main` antes de escribirlas.

2. **La primera medición de `t_lote` salió con ruido enorme y se descartó.**
   - Causa: 273 ms para una pasada de 1 token (contra ~55 ms en la repetición) y desvíos de casi el 50 %. La carga externa no lo explica: medida 5 s antes, el mayor proceso usaba 1,5 % de CPU. Hipótesis, no verificada: el modelo (4,2 GB, `mmap`) no estaba en la caché de páginas.
   - Detección: valores sin sentido contra tg128 de la base (41 ms por token) y desvíos grandes en la salida.
   - Regla: Ninguna. Propuesta: toda medición con `llama-bench` empieza con una corrida de calentamiento descartada, o se repite y se compara si el desvío supera un umbral.

3. **`Out-File -Encoding utf8` de PowerShell 5.1 agrega BOM y la salida cruda de `llama-bench` queda alterada.**
   - Causa: usé `Out-File` para guardar el JSON crudo en la primera medición (la descartada del punto 2).
   - Detección: lo vi antes de commitear; la medición válida se guardó con una redirección de bash, sin BOM.
   - Regla: Ninguna. Propuesta: la salida cruda de una herramienta externa se guarda con redirección de shell o `[IO.File]::WriteAllBytes`, nunca con cmdlets que re-codifican.

4. **El sha256 de un crudo recién medido depende de los finales de línea (`llama-bench` escribe CRLF y git los normaliza a LF).**
   - Causa: `.gitattributes` tiene `* text=auto eol=lf`; el archivo del árbol de trabajo tenía CRLF y el commiteado tiene LF. Un `calibracion.json` generado antes del commit habría guardado un sha256 que nadie puede reproducir desde un checkout limpio.
   - Detección: el aviso «CRLF will be replaced by LF» de `git commit`. Recreé el archivo desde el índice (`rm` + `git checkout --`) y recién después generé la calibración que se commiteó.
   - Regla: Ninguna. Propuesta: `dei simular calibrar` debería avisar si un archivo de origen no es el que git tiene (`git ls-files --eol`), o hashear siempre con LF.

5. **Mi propio redireccionamiento de stderr hizo que `if ($?)` de PowerShell 5.1 no corriera el segundo comando.**
   - Causa: `cargo run ... 2>$null` en PowerShell 5.1 marca `$?` en falso aunque el código de salida sea 0 (el comando de prueba de la spec no redirige stderr y no tiene este problema).
   - Detección: el informe quedó sin regenerar y su campo `commit` seguía en el anterior.
   - Regla: la nota de la herramienta ya lo advierte (evitar `2>&1`/`2>$null` en ejecutables nativos con PowerShell 5.1). Ninguna en el proyecto: propuesta, correr los comandos encadenados con Bash o sin redirecciones.

6. **Errores de compilación y de clippy en el primer intento.**
   - Causa: `t.max(...)` sobre un flotante sin tipo, falta `tempfile` como dependencia de desarrollo de `dei-cli`, `chunks_exact(2)` (clippy pide `as_chunks`) y una clausura redundante en un test. Además `cargo add` sumó `sha2` sin necesidad (ya está `dei_carga::sha256_archivo`); lo saqué antes del primer commit.
   - Detección: `cargo build`, `cargo test` y `cargo clippy -- -D warnings` antes de cada commit.
   - Regla: Proyecto, «Antes de cada commit, los tres tienen que pasar», y «Usar lo que ya está instalado en el proyecto antes de proponer dependencias nuevas».

7. **Las ráfagas de Poisson, con la tasa que sale de los datos, no se pueden usar en el ajuste de B con Wi-Fi original.**
   - Causa: en los pings crudos hay una sola ráfaga (14 paquetes, pico 259 ms, en MELINA → principal, caliente, Wi-Fi original), o sea 1 en 200 pings y una tasa de 0,51 por segundo. Con esa tasa el simulador da al menos 87,9 ms/token con `p_despertar = 0`, y B se midió en 66,9: el ajuste no tiene solución.
   - Detección: el ajuste devolvió «el objetivo 66.902 queda fuera del rango alcanzable [87.876, 223.806]» al probar con `rafagas = true`.
   - Regla: Ninguna. Decisión: los escenarios de ajuste y validación llevan `rafagas = false`; el efecto de las ráfagas se muestra aparte en `rpc-wifi-original-con-rafagas` y se anota como duda. Propuesta: medir la frecuencia de ráfagas con muchas más muestras antes de usarlas en el simulador (ver «Mediciones a juntar»).
