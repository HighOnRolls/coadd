# T3.14: para lo que lanzaron arrancar-anfitrion.ps1 y sumar-nodo.ps1. Mata SOLO los PIDs de pids.txt
# (cada linea es "<pid> <nombre>"; si el PID ya es de otro programa, no lo toca).
$ErrorActionPreference = 'Stop'
$archivo = Join-Path $PSScriptRoot 'pids.txt'
if (-not (Test-Path $archivo)) { Write-Host 'No hay pids.txt: nada que parar.'; return }
foreach ($linea in Get-Content $archivo) {
    $partes = $linea.Trim() -split '\s+'
    if ($partes.Count -lt 2) { continue }
    $p = Get-Process -Id ([int]$partes[0]) -ErrorAction SilentlyContinue
    if ($p -and $p.ProcessName -like "$($partes[1])*") {
        Stop-Process -Id $p.Id -Force
        Write-Host "parado $($p.ProcessName) ($($p.Id))"
    } else {
        Write-Host "ya no estaba: $linea"
    }
}
Remove-Item $archivo
