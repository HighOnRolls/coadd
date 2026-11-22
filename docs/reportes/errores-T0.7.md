# Errores en T0.7

Cada punto: qué pasó · causa · cómo se detectó · regla. «Ninguna» = no existe una regla que lo cubra; entonces va una propuesta. «Proyecto» = `CLAUDE.md` del repo (las reglas de «Verificación antes de commitear» están en `CLAUDE.md` desde el merge del PR #7; durante T0.7 ese PR seguía abierto).

1. **El `ram.csv` de MELINA para B y C en la condición (a) se perdió.**
   - Causa: `nodo-rpc.ps1` borra `ram.csv` al arrancar (`Remove-Item $ram`) y el nodo se reinició con `-Wifi maximo` para la condición (b).
   - Detección: al verificar el zip, las ventanas de B y C en (a) dieron 0 muestras.
   - Regla: Ninguna. Propuesta: los scripts de medición no borran ni sobrescriben las salidas de una corrida anterior (el nombre lleva la condición) y los archivos de una condición se traen a la principal antes de cambiar de condición.

2. **Los crudos de B en (a) se sobrescribieron con los de (b).**
   - Causa: `prueba-rpc.ps1` nombra `B.json`, `B.log` y `B-ram-principal.csv` solo por configuración, sin la condición.
   - Detección: al juntar los crudos, `B.json` traía los valores de (b); las cifras de (a) sobrevivieron en `resumen-actual.json`.
   - Regla: Proyecto, «Los nombres de archivo que salen del entorno se arman con `format!`» no cubre este caso. Propuesta: los archivos de salida llevan en el nombre todo lo que distingue una corrida de otra.

3. **`estado.json` de MELINA quedó con los valores ya modificados y el Wi-Fi original se perdió.**
   - Causa: una corrida de `-BenchLocal` con una copia vieja del script ejecutó el arranque completo y dejó `suspension_ac_s=0` y `wifi_ahorro_ac=0`. No verifiqué qué versión del script corría en MELINA y nunca guardé en la principal la salida «Originales guardados» del primer arranque; la pedí una vez y no se pegó. La causa exacta de la sobrescritura no se verificó: el código actual solo guarda cuando falta el valor.
   - Detección: el usuario, al correr `-BenchLocal`.
   - Regla: Ninguna. Propuesta: toda salida que contenga valores originales de un equipo remoto se guarda en la principal antes de seguir, y los scripts imprimen su SHA-256 (ya agregado) para saber qué versión corrió.

4. **`ggml-rpc-server` siguió vivo después de cerrar la ventana del nodo.**
   - Causa: el script lo lanzaba con `cmd /c` y no lo cerraba al salir.
   - Detección: el usuario encontró el PID 22568 y lo mató a mano; la copia de binarios había fallado por `ggml-base.dll` en uso.
   - Regla: Ninguna. Propuesta: todo proceso que un script lanza se cierra al salir, y `-Limpiar` verifica que murió.

5. **`-Limpiar -BorrarCarpeta` dejó `resultados-melina.zip` sin avisar.**
   - Causa: la línea de borrado usaba `-ErrorAction SilentlyContinue`. Qué proceso tenía el archivo abierto no se verificó; un archivo en uso (el zip recién mandado por mail) reproduce lo mismo con un archivo bloqueado a propósito.
   - Detección: el usuario revisó `C:\dei-nodo` después.
   - Regla: Ninguna. Propuesta: las operaciones destructivas no tragan errores y listan lo que no pudieron borrar.

6. **Dos definiciones de p95.**
   - Causa: usé nearest-rank (`ceil(0,95·n) − 1`); la spec no definía p95 y Opus fijó después `round(0,95·(n−1))`. Difieren con n=99.
   - Detección: Opus comparó mis cifras con las suyas.
   - Regla: Ninguna. Propuesta: la spec define los estadísticos que pide (percentil, mediana, media) antes de medir.

7. **El parser del ping no reconocía `tiempo<1m`.**
   - Causa: la expresión regular exigía «ms» completo; `ping.exe` en español escribe `tiempo<1m`.
   - Detección: prueba con una entrada sintética antes de usarlo.
   - Regla: Ninguna. Propuesta: todo parser se prueba con una entrada de resultado conocido antes de usar sus números.

8. **Reporté el ping en caliente de (a) MELINA→principal con una lista retipeada que no era el archivo.**
   - Causa: reconstruí la lista a mano desde un pegado. La reconstrucción difería del archivo en 33 de 200 posiciones y las cifras que di (p95 8, máximo 14) no eran las del archivo (p95 28, máximo 259).
   - Detección: Opus recalculó desde el archivo y me lo señaló; después lo comprobé comparando elemento a elemento.
   - Regla: Proyecto, «Toda cifra derivada se recalcula con código» no cubre datos reconstruidos. Propuesta: no se reconstruye un archivo de datos desde un pegado; se pide el archivo, y si no hay otra opción las cifras salen marcadas como reconstrucción.

9. **Dije que el modelo ocupa 4,2 GB al calcular el margen de memoria de D.**
   - Causa: usé el tamaño del archivo; en T0.4 el modelo cargado fueron 6035 MB y el pico 7125 MB.
   - Detección: Opus.
   - Regla: Proyecto, «Lo que se cita por commit se lee con `git show`» no aplica. Propuesta: una cifra de un informe anterior se cita desde el informe, no de memoria.

10. **El contador de páginas/s no sirve solo como indicador de paginación.**
    - Causa: lo tomé como indicador y sube con el mmap del modelo aunque sobre RAM.
    - Detección: lo probé en la principal, sin presión de memoria: 1052 páginas/s de media en una corrida y 13,9 en otra. Se agregó la columna de escrituras al pagefile.
    - Regla: Ninguna. Propuesta: un indicador nuevo se prueba en un caso donde se sabe que no hay problema antes de usarlo como evidencia.

11. **Una tabla y un texto usaban el mismo nombre para dos cosas distintas.**
    - Causa: «primer token generado distinto» (k = 20 a 87) y «primer par token×capa con ruteo distinto» (k = 0 a 5) aparecían con la misma etiqueta.
    - Detección: Opus.
    - Regla: Ninguna. Propuesta: cada columna lleva una definición de una línea y una etiqueta propia.

12. **Leí un `exit -1` como falla del RPC.**
    - Causa: `Select -First 40` cerró la tubería de `llama-bench` antes de tiempo; no era un error del RPC.
    - Detección: lo repetí con `-v` y salió con código 0, con las capas MoE en `RPC0`.
    - Regla: Global, «Depuración: una hipótesis y una comprobación por vez» (la comprobación se hizo antes de sacar una conclusión).
