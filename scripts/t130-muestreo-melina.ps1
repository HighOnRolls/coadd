# T1.30: muestreador de MELINA (corre en MELINA). Cada 1 s escribe en el momento: RAM libre, working set de dei,
# y lectura de disco (contador del sistema, bytes/s). Termina cuando aparece el archivo "parar" en la carpeta.
param([string]$Dir)
New-Item -ItemType Directory -Force $Dir | Out-Null
Remove-Item "$Dir\parar" -EA 0
Add-Type -AssemblyName Microsoft.VisualBasic
$ci = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
$cont = '\Disco f' + [char]0xED + 'sico(_Total)\Bytes de lectura de disco/s'
'hora,ram_libre_gb,dei_ws_gb,disco_lectura_mb_s' | Set-Content "$Dir\ram.csv"
while (-not (Test-Path "$Dir\parar")) {
  $p = Get-Process dei -EA 0 | Select-Object -First 1
  $ws = if ($p) { [math]::Round($p.WorkingSet64 / 1GB, 3) } else { '' }
  $rd = ''
  try { $rd = [math]::Round((Get-Counter $cont -SampleInterval 1 -MaxSamples 1 -EA Stop).CounterSamples[0].CookedValue / 1MB, 2) } catch { Start-Sleep -Milliseconds 1000 }
  $inv = [Globalization.CultureInfo]::InvariantCulture
  [string]::Format($inv, "{0},{1:F3},{2},{3}", (Get-Date).ToString('HH:mm:ss.fff'), ($ci.AvailablePhysicalMemory / 1GB), $ws, $rd) | Add-Content "$Dir\ram.csv"
}
'FIN' | Set-Content "$Dir\FIN.txt"
