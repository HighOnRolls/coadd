# T1.31 (corre en MELINA, atado a una sesion SSH abierta). Solo ASCII (PowerShell 5.1).
# Uso: medir-t131.ps1 -Salida <dir> -Plan "B,S,R1,R0,B,S,R1,R0" [-Tokens 512] [-RepsB 2] [-RepsA 2]
#   B = dei-t131.exe con repack (por defecto)      S = dei-t131.exe --sin-repack
#   R1 / R0 = llama-bench (-p 0 -n Tokens -r RepsA -t 6) con --repack 1 / --repack 0 (la 1a muestra se descarta al resumir)
# Nada en paralelo. Cada fila del log se escribe en el momento. No lanza corridas nuevas pasado -Limite.
param([string]$Salida, [string]$Plan, [int]$Tokens = 512, [int]$RepsB = 2, [int]$RepsA = 2, [string]$Limite = '17:30:00')
$base = 'C:\Users\dei\dei-nodo'; $modelo = "$base\Qwen3-30B-A3B-Q6_K.gguf"
New-Item -ItemType Directory -Force $Salida | Out-Null
$log = "$Salida\corridas.csv"
if (-not (Test-Path $log)) { 'orden,etiqueta,inicio,fin,exit' | Set-Content $log -Encoding ascii }
$n = 0
foreach ($p in $Plan.Split(',')) {
  $n++
  if ((Get-Date).TimeOfDay -ge [TimeSpan]$Limite) { 'pasada la hora limite' | Add-Content "$Salida\ABORTADO.txt"; exit 2 }
  $o = "$Salida\{0:D2}-$p" -f $n; $ini = Get-Date -Format o
  if ($p -eq 'R1' -or $p -eq 'R0') {
    $r = $p.Substring(1)
    $c = "`"$base\bin\llama-bench.exe`" -m `"$modelo`" -p 0 -n $Tokens -r $RepsA -t 6 --repack $r -o json > `"$o.json`" 2> `"$o.err`""
  } else {
    $f = if ($p -eq 'S') { '--sin-repack' } else { '' }
    $c = "`"$base\dei-t131.exe`" bloque medir --entero `"$modelo`" --tokens $Tokens --repeticiones $RepsB --hilos 6 $f > `"$o.json`" 2> `"$o.err`""
  }
  cmd /c $c
  "$n,$p,$ini,$(Get-Date -Format o),$LASTEXITCODE" | Add-Content $log
}
'fin' | Set-Content "$Salida\FIN.txt"
