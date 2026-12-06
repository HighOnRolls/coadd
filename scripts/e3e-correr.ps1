# E3e (corre en MELINA, sesion SSH abierta): lanza el muestreador, corre la medicion y mata el muestreador por su PID.
param([Parameter(Mandatory)][string]$Gguf, [Parameter(Mandatory)][string]$Dir)
$null = New-Item -ItemType Directory -Force $Dir
$m = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','C:\DEI\e3e-muestreador.ps1','-Salida',(Join-Path $Dir 'muestreo.csv'),'-Segundos','1800'
try { Start-Sleep 3; & powershell -NoProfile -ExecutionPolicy Bypass -File C:\DEI\e3e-medir.ps1 -Gguf $Gguf -Dir $Dir; Start-Sleep 2 }
finally { Stop-Process -Id $m.Id -Force }
