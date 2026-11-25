# T1.3c: P0, P1 y la referencia sin red, una tras otra (misma sesion, maquina sola).
$ErrorActionPreference = 'Stop'
$d = 'D:\dev\dei'; $c = "$d\docs\reportes\T1.3c-crudos"
New-Item -ItemType Directory -Force "$c\ref-4hilos" | Out-Null
& "$d\scripts\medir-t13c.ps1" -Etiqueta P0 -Hilos 4 -Mmap 1
& "$d\scripts\medir-t13c.ps1" -Etiqueta P1 -Hilos 4 -Mmap 0
$b = 'D:\dev\modelos\bloques'
$o = & 'D:\dev\cargo-target\release\dei.exe' bloque medir --entero 'D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf' --bloques-sin-cabeza "$b\olmoe-0-7-sc.gguf" "$b\olmoe-8-15.gguf" --hilos 4 --repeticiones 5 2> "$c\ref-4hilos\bloque-medir.err"
$o | Set-Content -Encoding utf8 "$c\ref-4hilos\bloque-medir.json"
'listo' | Set-Content "$c\FIN.txt"
