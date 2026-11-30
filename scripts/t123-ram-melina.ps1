# T1.23: muestreador de MELINA (corre en MELINA). RAM libre y working set/memoria privada de dei.exe cada 1 s;
# cada muestra se escribe al archivo en el momento. Termina cuando aparece el archivo "parar" en la carpeta.
param([string]$Dir)
New-Item -ItemType Directory -Force $Dir | Out-Null
Remove-Item "$Dir\parar" -EA 0
Add-Type -AssemblyName Microsoft.VisualBasic
$ci = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
'hora,ram_libre_gb,dei_ws_gb,dei_privada_gb' | Set-Content "$Dir\ram.csv"
while (-not (Test-Path "$Dir\parar")) {
  $p = Get-Process dei -EA 0 | Select-Object -First 1
  $ws = if ($p) { [math]::Round($p.WorkingSet64 / 1GB, 3) } else { '' }
  $pv = if ($p) { [math]::Round($p.PrivateMemorySize64 / 1GB, 3) } else { '' }
  "$((Get-Date).ToString('HH:mm:ss.fff')),$([math]::Round($ci.AvailablePhysicalMemory / 1GB, 3)),$ws,$pv" | Add-Content "$Dir\ram.csv"
  Start-Sleep -Milliseconds 1000
}
'FIN' | Set-Content "$Dir\FIN.txt"
