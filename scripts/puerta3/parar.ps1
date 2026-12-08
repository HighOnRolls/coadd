# T3.14: para lo que lanzaron arrancar-anfitrion.ps1, segunda-app.ps1 y sumar-nodo.ps1. Mata los PIDs de pids.txt
# (cada linea es "<pid> <nombre>"; si el PID ya es de otro programa, no lo toca) y tambien sus procesos hijos.
# 6/12 (Opus): ademas para los dei/dei-app que corran desde la carpeta app-anfitrion del kit (el nodo hijo de una
# dei-app parada a la fuerza quedaba huerfano y trababa el siguiente arranque) y la ventana espera Enter.
# K2: al final verifica que 4175-4177 queden libres.
# K1: -Kit apunta a otra carpeta de trabajo (la misma que se paso a arrancar-anfitrion.ps1).
param([string]$Kit = '')
$ErrorActionPreference = 'Stop'
$kit = if ($Kit) { $Kit } else { $PSScriptRoot }

function Parar-Arbol([int]$id) {
    Get-CimInstance Win32_Process -Filter "ParentProcessId=$id" -ErrorAction SilentlyContinue | ForEach-Object {
        if ($_.Name -match '^(dei|dei-app)\.exe$') { Parar-Arbol $_.ProcessId }
    }
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($p) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue; Write-Host "parado $($p.ProcessName) ($id)" }
}

try {
    $archivo = Join-Path $kit 'pids.txt'
    if (Test-Path $archivo) {
        foreach ($linea in Get-Content $archivo) {
            $partes = $linea.Trim() -split '\s+'
            if ($partes.Count -lt 2) { continue }
            $p = Get-Process -Id ([int]$partes[0]) -ErrorAction SilentlyContinue
            if ($p -and $p.ProcessName -like "$($partes[1])*") { Parar-Arbol $p.Id } else { Write-Host "ya no estaba: $linea" }
        }
        Remove-Item $archivo
    } else {
        Write-Host 'No hay pids.txt.'
    }
    $app = Join-Path $kit 'app-anfitrion'
    Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -like "$app\*" } | ForEach-Object {
        Parar-Arbol $_.ProcessId
    }
    # K2: confirmar que los puertos del kit quedaron libres (si no, algo sigue vivo: aviso en rojo).
    Start-Sleep 2
    $ocupados = @(4175, 4176, 4177 | Where-Object { Get-NetTCPConnection -State Listen -LocalPort $_ -ErrorAction SilentlyContinue })
    if ($ocupados.Count -gt 0) {
        foreach ($pt in $ocupados) {
            $dueno = (Get-NetTCPConnection -State Listen -LocalPort $pt | Select-Object -First 1).OwningProcess
            Write-Host "ATENCION: el puerto $pt sigue ocupado (PID $dueno)." -ForegroundColor Red
        }
    } else {
        Write-Host 'Puertos 4175-4177 libres.' -ForegroundColor Green
        Write-Host 'Listo: no queda nada del kit corriendo.' -ForegroundColor Green
    }
}
catch {
    Write-Host "ERROR: $($_.Exception.Message)" -ForegroundColor Red
}
finally {
    Read-Host 'Enter para cerrar esta ventana' | Out-Null
}
