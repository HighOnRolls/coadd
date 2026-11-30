param([switch]$Prueba)
Add-Type -AssemblyName Microsoft.VisualBasic
$base='C:\Users\dei\dei-nodo'; $out="$base\t122"; New-Item -ItemType Directory -Force $out | Out-Null
$ramcsv="$out\ram.csv"; $log="$out\corridas.csv"
function Registrar-Ram($etiqueta) {
  $ci = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
  $l = "{0},{1},{2},{3}" -f (Get-Date -Format o), $etiqueta, [math]::Round($ci.AvailablePhysicalMemory/1MB), [math]::Round($ci.TotalPhysicalMemory/1MB)
  Add-Content -Path $ramcsv -Value $l
}
if ($Prueba) {
  $ramcsv="$out\ram-prueba.csv"; Remove-Item $ramcsv -ErrorAction SilentlyContinue
  1..10 | % { Registrar-Ram "prueba$_"; Start-Sleep -Seconds 1 }
  Get-Content $ramcsv; return
}
"inicio,etiqueta,ram_libre_mb,ram_total_mb" | Set-Content $ramcsv -Encoding ascii
"modelo,vuelta,herramienta,inicio,fin,exit" | Set-Content $log -Encoding ascii
$modelos = @{ q6='Qwen3-30B-A3B-Q6_K.gguf'; q4='Qwen3.6-35B-A3B-Q4_K_M.gguf' }
$cmd = @{
 A = { param($m,$o) "`"$base\bin\llama-bench.exe`" -m `"$base\$m`" -p 0 -n 128 -r 3 -t 6 -o json > `"$o.json`" 2> `"$o.err`"" }
 B = { param($m,$o) "`"$base\t122master\llama-bench.exe`" -m `"$base\$m`" -p 0 -n 128 -r 3 -t 6 -o json > `"$o.json`" 2> `"$o.err`"" }
 C = { param($m,$o) "`"$base\dei.exe`" bloque medir --entero `"$base\$m`" --tokens 128 --repeticiones 3 --hilos 6 > `"$o.json`" 2> `"$o.err`"" }
}
function Correr($mk,$vuelta,$t,$warm) {
  if ((Get-Date).TimeOfDay -ge [TimeSpan]'17:30:00') { "pasada la hora limite" | Add-Content "$out\ABORTADO.txt"; exit 2 }
  $m=$modelos[$mk]; $nom = if($warm){"calent-$mk"}else{"$mk-v$vuelta-$t"}
  Registrar-Ram $nom
  $o="$out\$nom"; $ini=Get-Date -Format o
  if ($warm) { $c = "`"$base\bin\llama-bench.exe`" -m `"$base\$m`" -p 0 -n 16 -r 1 -t 6 -o json > `"$o.json`" 2> `"$o.err`"" }
  else { $c = & $cmd[$t] $m $o }
  cmd /c $c
  $ex=$LASTEXITCODE
  "$mk,$vuelta,$t,$ini,$(Get-Date -Format o),$ex" | Add-Content $log
}
foreach ($mk in 'q6','q4') {
  Correr $mk 0 'A' $true
  foreach ($v in 1,2) { foreach ($t in 'A','B','C') { Correr $mk $v $t $false } }
}
"fin" | Set-Content "$out\FIN.txt"
