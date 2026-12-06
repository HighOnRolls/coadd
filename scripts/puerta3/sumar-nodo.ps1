# T3.14: suma un nodo extra en esta PC (dei unirme con la invitacion del kit), para ver "En reserva"
# en otro equipo cuando el modelo ya esta repartido. Anota su PID en pids.txt (lo para parar.ps1).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File sumar-nodo.ps1 [-Numero 1] [-TopeGb 0.2]
param(
    [int]$Numero = 1,
    [double]$TopeGb = 0.2
)
$ErrorActionPreference = 'Stop'
$kit = $PSScriptRoot
$invitacion = Join-Path $kit 'invitacion.txt'
if (-not (Test-Path $invitacion)) { throw 'No hay invitacion.txt: corre arrancar-anfitrion.ps1 primero' }
$dei = Get-ChildItem (Join-Path $kit 'app-anfitrion') -Recurse -Filter dei.exe | Select-Object -First 1
if (-not $dei) { throw 'Falta app-anfitrion\dei.exe: corre arrancar-anfitrion.ps1 primero' }
$logs = Join-Path $kit 'logs'
New-Item -ItemType Directory -Force $logs | Out-Null
$carpeta = Join-Path $kit "datos-nodo-$Numero"
$codigo = (Get-Content $invitacion -Raw).Trim()
$p = Start-Process $dei.FullName -ArgumentList @('unirme', $codigo, '--carpeta', $carpeta, '--tope-ram-gb', $TopeGb) -PassThru -WindowStyle Hidden `
    -RedirectStandardOutput (Join-Path $logs "nodo-$Numero.out.log") -RedirectStandardError (Join-Path $logs "nodo-$Numero.err.log")
Add-Content (Join-Path $kit 'pids.txt') "$($p.Id) dei" -Encoding ascii
Write-Host "nodo $Numero lanzado (PID $($p.Id)); log en logs\nodo-$Numero.err.log"
