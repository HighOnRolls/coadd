# S1 (Opus): corre EN MELINA. Qwen3.6-35B-A3B Q4_K_M (19,1 GB = 1,25x la RAM) sola, 6 hilos, 128 tokens, temperatura 0.
# Variantes: A llama-bench (build de medicion), B inferssd sin ruta SSD (llama.cpp comun), C inferssd con ruta SSD tope 10 GB,
# D inferssd con ruta SSD tope 6 GB (fuerza traer mas expertos del disco), E DEI bloque medir --entero (si su llama.cpp lo soporta).
$ErrorActionPreference = 'Continue'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\s1"; $I = "$R\inferssd\inferssd-server.exe"
$M = "$R\Qwen3.6-35B-A3B-Q4_K_M.gguf"; $Mf = $M -replace '\\', '/'
New-Item -ItemType Directory -Force $Dir | Out-Null
Add-Type -AssemblyName Microsoft.VisualBasic
function Ram { [math]::Round((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB, 2) }
function Marca($t) { "$((Get-Date).ToString('s')),$t,$(Ram)" | Add-Content "$Dir\marcas.csv" }
'hora,evento,ram_libre_gb' | Set-Content "$Dir\marcas.csv"
Marca 'inicio'
$prompt = 'Explica en espanol, en unos cinco parrafos, como funciona una red electrica domestica: tablero, disyuntor, diferencial y puesta a tierra.'
function Servidor($id, $extra) {
  $p = Start-Process $I -ArgumentList "-m $M -t 6 -c 2048 --host 127.0.0.1 --port 8091 -np 1 $extra" -PassThru -NoNewWindow -RedirectStandardError "$Dir\$id-server.err" -RedirectStandardOutput "$Dir\$id-server.out"
  $ok = $false
  for ($i = 0; $i -lt 200; $i++) { Start-Sleep 3; if ($p.HasExited) { break }; try { if ((Invoke-WebRequest http://127.0.0.1:8091/health -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200) { $ok = $true; break } } catch {} }
  if (-not $ok) { Marca "$id no arranco"; Stop-Process -Id $p.Id -Force -EA 0; return }
  Marca "$id listo"
  $b0 = @{ prompt = 'Hola'; n_predict = 16; temperature = 0 } | ConvertTo-Json
  try { $null = Invoke-RestMethod http://127.0.0.1:8091/completion -Method Post -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($b0)) -TimeoutSec 900 } catch {}
  foreach ($k in 1, 2) {
    $b = @{ prompt = $prompt; n_predict = 128; temperature = 0; seed = 42 } | ConvertTo-Json
    try {
      $r = Invoke-WebRequest http://127.0.0.1:8091/completion -Method Post -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($b)) -UseBasicParsing -TimeoutSec 1200
      [IO.File]::WriteAllText("$Dir\$id-r$k.json", $r.Content); Marca "$id r$k"
    } catch { Marca "$id r$k error $($_.Exception.Message)" }
  }
  Stop-Process -Id $p.Id -Force -EA 0; Start-Sleep 8
}
# A: llama-bench
$pa = Start-Process "$R\bin\llama-bench.exe" -ArgumentList "-m $M -p 64 -n 128 -r 2 -t 6 -o json" -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\A.json" -RedirectStandardError "$Dir\A.err"
$null = $pa.Handle; if (-not $pa.WaitForExit(1500000)) { $pa.Kill(); Marca 'A cortada' } else { Marca "A fin codigo $($pa.ExitCode)" }
# B, C, D (dos rondas intercaladas)
foreach ($ronda in 1, 2) {
  Servidor "B$ronda" ''
  Servidor "C$ronda" "--ssd-expert-source `"[\`"$Mf\`"]`" --ssd-host-budget-mib 10240"
  Servidor "D$ronda" "--ssd-expert-source `"[\`"$Mf\`"]`" --ssd-host-budget-mib 6144"
}
# E: DEI
$pe = Start-Process "$R\dei.exe" -ArgumentList "bloque medir --entero $M --tokens 128 --repeticiones 1 --hilos 6" -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\E.json" -RedirectStandardError "$Dir\E.err"
$null = $pe.Handle; if (-not $pe.WaitForExit(1500000)) { $pe.Kill(); Marca 'E cortada' } else { Marca "E fin codigo $($pe.ExitCode)" }
'FIN' | Set-Content "$Dir\FIN.txt"
