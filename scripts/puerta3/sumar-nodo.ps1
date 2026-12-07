# T3.14: suma un nodo extra en esta PC (dei unirme con la invitacion del kit), para ver "En reserva"
# en otro equipo cuando el modelo ya esta repartido. Anota su PID en pids.txt (lo para parar.ps1).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File sumar-nodo.ps1 [-Numero 1] [-RamGb 0.25]
param(
    [int]$Numero = 1,
    [double]$RamGb = 0.25,
    # K1: otra carpeta de trabajo (la de arrancar-anfitrion.ps1) y, si hace falta, otra invitacion (por ejemplo la de la LAN).
    [string]$Kit = '',
    [string]$Invitacion = ''
)
$ErrorActionPreference = 'Stop'
$kit = if ($Kit) { $Kit } else { $PSScriptRoot }
$invitacion = if ($Invitacion) { $Invitacion } else { Join-Path $kit 'invitacion.txt' }
if (-not (Test-Path $invitacion)) { throw 'No hay invitacion.txt: corre arrancar-anfitrion.ps1 primero' }
$dei = Get-ChildItem (Join-Path $kit 'app-anfitrion') -Recurse -Filter dei.exe | Select-Object -First 1
if (-not $dei) { throw 'Falta app-anfitrion\dei.exe: corre arrancar-anfitrion.ps1 primero' }
$logs = Join-Path $kit 'logs'
New-Item -ItemType Directory -Force $logs | Out-Null
$carpeta = Join-Path $kit "datos-nodo-$Numero"
# Poca RAM libre declarada (ver arrancar-anfitrion.ps1): este nodo queda de reserva si el modelo ya esta repartido.
New-Item -ItemType Directory -Force $carpeta | Out-Null
$equipo = (& $dei.FullName equipo medir) -join "`n" | ConvertFrom-Json
$equipo.ram_total_bytes = $null
$equipo.ram_libre_bytes = [int64]($RamGb * 1e9)
$equipo | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $carpeta 'equipo.json') -Encoding ascii
$codigo = (Get-Content $invitacion -Raw).Trim()
$p = Start-Process $dei.FullName -ArgumentList @('unirme', $codigo, '--carpeta', $carpeta) -PassThru -WindowStyle Hidden `
    -RedirectStandardOutput (Join-Path $logs "nodo-$Numero.out.log") -RedirectStandardError (Join-Path $logs "nodo-$Numero.err.log")
Add-Content (Join-Path $kit 'pids.txt') "$($p.Id) dei" -Encoding ascii
Write-Host "nodo $Numero lanzado (PID $($p.Id)); log en logs\nodo-$Numero.err.log"
