# T1.27 (corre en MELINA, atado a una sesion SSH abierta). Solo ASCII (PowerShell 5.1).
# Uso: medir-t127.ps1 -Salida <dir> -Plan "A,B,A,B,A,B" [-Tokens 512] [-RepsB 3] [-RepsA 4]
#   A = llama-bench d812350 (-p 0 -n Tokens -r RepsA -t 6): la primera muestra se descarta al resumir.
#   B = dei.exe de main:  bloque medir --entero ... (hace 1 pasada de calentamiento propia, no registrada).
#   X:<exe>[:ENV=VAL] = dei de prueba (experimentos del punto 2), mismas opciones que B.
# Nada en paralelo. Antes de cada corrida registra la RAM libre; cada fila se escribe en el momento.
param([string]$Salida, [string]$Plan, [int]$Tokens = 512, [int]$RepsB = 3, [int]$RepsA = 4, [string]$Limite = '17:30:00')
Add-Type -AssemblyName Microsoft.VisualBasic
$base = 'C:\Users\dei\dei-nodo'; $modelo = "$base\Qwen3-30B-A3B-Q6_K.gguf"
New-Item -ItemType Directory -Force $Salida | Out-Null
$log = "$Salida\corridas.csv"; $ram = "$Salida\ram.csv"
if (-not (Test-Path $log)) { 'orden,etiqueta,inicio,fin,exit' | Set-Content $log -Encoding ascii }
if (-not (Test-Path $ram)) { 'instante,etiqueta,ram_libre_mb,ram_total_mb' | Set-Content $ram -Encoding ascii }
function Registrar-Ram($e) {
  $ci = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
  Add-Content $ram ("{0},{1},{2},{3}" -f (Get-Date -Format o), $e, [math]::Round($ci.AvailablePhysicalMemory / 1MB), [math]::Round($ci.TotalPhysicalMemory / 1MB))
}
$n = 0
foreach ($p in $Plan.Split(',')) {
  $n++
  if ((Get-Date).TimeOfDay -ge [TimeSpan]$Limite) { 'pasada la hora limite' | Add-Content "$Salida\ABORTADO.txt"; exit 2 }
  $partes = $p.Split(':'); $t = $partes[0]
  $nom = "{0:D2}-{1}" -f $n, ($p -replace '[:=\\/]', '_')
  Registrar-Ram $nom
  $o = "$Salida\$nom"; $ini = Get-Date -Format o
  Get-ChildItem Env:DEI_T127_* -EA 0 | Remove-Item -EA 0
  if ($t -eq 'A') {
    $c = "`"$base\bin\llama-bench.exe`" -m `"$modelo`" -p 0 -n $Tokens -r $RepsA -t 6 -o json > `"$o.json`" 2> `"$o.err`""
  } else {
    $exe = if ($t -eq 'B') { "$base\dei-t127.exe" } else { "$base\" + $partes[1] }
    if ($partes.Length -gt 2) { $kv = $partes[2].Split('='); Set-Item "Env:$($kv[0])" $kv[1] }
    $c = "`"$exe`" bloque medir --entero `"$modelo`" --tokens $Tokens --repeticiones $RepsB --hilos 6 > `"$o.json`" 2> `"$o.err`""
  }
  cmd /c $c
  $ex = $LASTEXITCODE
  "$n,$nom,$ini,$(Get-Date -Format o),$ex" | Add-Content $log
}
'fin' | Set-Content "$Salida\FIN.txt"
