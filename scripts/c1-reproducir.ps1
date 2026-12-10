# C1: reproduce la caida del anfitrion y el rearranque con claves reutilizadas (anfitrion + un nodo local por la LAN).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\c1-reproducir.ps1 -Dei <dei.exe> -Salida D:\dev\tmp\c1\antes -N 5
# Por corrida: arranca el anfitrion (RAM declarada 0.3 GB), suma un nodo, vigila -EsperaS segundos, guarda codigo de salida,
# logs y eventos de Windows; despues mata (solo por PID) lo lanzado y rearranca el anfitrion reusando la carpeta (claves).
# Solo ASCII. Puertos 4185-4189 (spec C1).
param(
    [Parameter(Mandatory)][string]$Dei,
    [Parameter(Mandatory)][string]$Salida,
    [int]$N = 5,
    [int]$EsperaS = 90,
    [string]$Modelo = 'D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf',
    [string]$UrlModelo = 'https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf',
    [int]$PuertoRelay = 4185,
    [int]$PuertoDirecto = 4186,
    [int]$PuertoApi = 4187,
    [double]$RamAnfitrionGb = 0.3
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Salida | Out-Null
$resumen = Join-Path $Salida 'resumen.csv'
if (-not (Test-Path $resumen)) { 'corrida,fase,salida,detalle' | Set-Content $resumen -Encoding ascii }

function Escribir-Equipo([string]$carpetaRed, [double]$gb) {
    New-Item -ItemType Directory -Force $carpetaRed | Out-Null
    $eq = (& $Dei equipo medir) -join "`n" | ConvertFrom-Json
    $eq.ram_total_bytes = $null
    $eq.ram_libre_bytes = [int64]($gb * 1e9)
    $eq | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $carpetaRed 'equipo.json') -Encoding ascii
}
function Lanzar([string[]]$argumentos, [string]$base) {
    $p = Start-Process $Dei -ArgumentList $argumentos -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput "$base.out.log" -RedirectStandardError "$base.err.log"
    $null = $p.Handle  # sin esto Windows PowerShell 5.1 pierde el ExitCode
    return $p
}
function Puertos([string]$etiqueta, [string]$archivo) {
    $t = Get-NetTCPConnection -LocalPort $PuertoRelay, $PuertoDirecto, $PuertoApi -ErrorAction SilentlyContinue |
        Select-Object LocalPort, State, OwningProcess
    "== $etiqueta $(Get-Date -Format o)" | Add-Content $archivo
    if ($t) { $t | Format-Table -AutoSize | Out-String | Add-Content $archivo }
}
function Parar([System.Diagnostics.Process]$p) {
    if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force; $p.WaitForExit(10000) | Out-Null }
}

for ($i = 1; $i -le $N; $i++) {
    $dir = Join-Path $Salida "corrida$i"
    if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
    New-Item -ItemType Directory -Force $dir | Out-Null
    $datos = Join-Path $dir 'datos-anfitrion'
    $carpetaRed = Join-Path $datos 'redes\dei'
    Escribir-Equipo $carpetaRed $RamAnfitrionGb
    $ports = Join-Path $dir 'puertos.txt'
    Puertos 'antes' $ports
    $inicio = Get-Date
    $argsHost = @('red', 'crear', '--modelo', $Modelo, '--url-modelo', $UrlModelo,
        '--puerto-relay', $PuertoRelay, '--carpeta', $datos, '--puerto-api', $PuertoApi, '--puerto-directo', $PuertoDirecto,
        '--relay-publico', "127.0.0.1:$PuertoRelay")
    $anf = Lanzar $argsHost (Join-Path $dir 'anfitrion')
    $pidsLanzados = @($anf)
    $nodo = $null
    $codigo = $null
    for ($s = 0; $s -lt 120 -and -not $codigo -and -not $anf.HasExited; $s++) {
        Start-Sleep 1
        $f = Join-Path $carpetaRed 'invitacion.txt'
        if (Test-Path $f) { $t = (Get-Content $f -Raw).Trim(); if ($t.StartsWith('dei1.')) { $codigo = $t } }
    }
    if ($codigo) {
        $carpetaNodo = Join-Path $dir 'datos-nodo'
        Escribir-Equipo $carpetaNodo 0.25
        $nodo = Lanzar @('unirme', $codigo, '--carpeta', $carpetaNodo) (Join-Path $dir 'nodo')
    }
    $t0 = Get-Date
    while (((Get-Date) - $t0).TotalSeconds -lt $EsperaS -and -not $anf.HasExited) { Start-Sleep 1 }
    $murio = $anf.HasExited
    $codSalida = if ($murio) { $anf.ExitCode } else { 'vivo' }
    $vivioS = [int]((Get-Date) - $inicio).TotalSeconds
    "$i,caida,$codSalida,vivio ${vivioS}s; invitacion=$([bool]$codigo)" | Add-Content $resumen -Encoding ascii
    Puertos 'tras-espera' $ports
    if ($murio) {
        # Visor de eventos: Application Error / WER de los ultimos minutos
        Get-WinEvent -FilterHashtable @{ LogName = 'Application'; StartTime = $inicio } -ErrorAction SilentlyContinue |
            Where-Object { $_.ProviderName -match 'Application Error|Windows Error Reporting|\.NET' } |
            Select-Object TimeCreated, ProviderName, Id, Message | Format-List | Out-String |
            Set-Content (Join-Path $dir 'visor-eventos.txt') -Encoding utf8
    }
    # Como en T4.0d: el nodo sigue vivo (reintentando) mientras el anfitrion rearranca; se lo para despues.
    Parar $anf
    Start-Sleep 2
    Puertos 'tras-parar' $ports

    # Rearranque reusando las claves (misma carpeta, mismos puertos).
    $re = Lanzar $argsHost (Join-Path $dir 'reinicio')
    $t0 = Get-Date
    while (((Get-Date) - $t0).TotalSeconds -lt 25 -and -not $re.HasExited) { Start-Sleep 1 }
    $reSalida = if ($re.HasExited) { $re.ExitCode } else { 'vivo' }
    "$i,reinicio,$reSalida," | Add-Content $resumen -Encoding ascii
    Puertos 'tras-reinicio' $ports
    Parar $re
    Parar $nodo
    Copy-Item (Join-Path $carpetaRed 'estado-red.log') (Join-Path $dir 'estado-red.log') -ErrorAction SilentlyContinue
    Remove-Item $datos -Recurse -Force -ErrorAction SilentlyContinue  # el modelo-bloque pesa; los logs quedan en $dir
}
