# T3.14: abre una SEGUNDA copia de dei-app (puerto 8141, su propia carpeta de datos) para ver "En reserva":
# como el modelo ya esta repartido entre el anfitrion y la primera app, esta segunda queda de reserva.
# Anota su PID en pids.txt (lo para parar.ps1). Uso: powershell -NoProfile -ExecutionPolicy Bypass -File segunda-app.ps1
param([int]$Puerto = 8141)
$ErrorActionPreference = 'Stop'
$kit = $PSScriptRoot
$app = Get-ChildItem (Join-Path $kit 'app-anfitrion') -Recurse -Filter dei-app.exe | Select-Object -First 1
if (-not $app) { throw 'Falta app-anfitrion\dei-app.exe: corre arrancar-anfitrion.ps1 primero' }
$carpeta = Join-Path $kit 'datos-segunda-app'
New-Item -ItemType Directory -Force $carpeta | Out-Null
$p = Start-Process $app.FullName -ArgumentList @('--carpeta', $carpeta, '--puerto', $Puerto, '--sin-navegador') -PassThru
Add-Content (Join-Path $kit 'pids.txt') "$($p.Id) dei-app" -Encoding ascii
Start-Sleep 2
Start-Process "http://127.0.0.1:$Puerto/"
Write-Host "Segunda app en http://127.0.0.1:$Puerto/ (PID $($p.Id)). Pega la invitacion de invitacion.txt."
