# Nodo remoto de la prueba RPC (T0.7). Se corre en la segunda PC (MELINA), como administrador:
#   powershell -ExecutionPolicy Bypass -File C:\dei-nodo\nodo-rpc.ps1 -Ip 192.168.1.166 -Puerto 50052 -Hilos 6
# Limpieza al final:
#   powershell -ExecutionPolicy Bypass -File C:\dei-nodo\nodo-rpc.ps1 -Limpiar [-BorrarCarpeta]
# Solo ASCII a proposito: PowerShell 5.1 lee mal un .ps1 con acentos si no tiene BOM.
param(
    [string]$Ip = '192.168.1.166',
    [int]$Puerto = 50052,
    [int]$Hilos = 6,
    [string]$IpPrincipal = '192.168.1.85',
    [string]$Origen = '\\192.168.1.85\dei-bin',
    [string]$Destino = 'C:\dei-nodo',
    # Modo de ahorro de energia del Wi-Fi (solo corriente alterna): maximo | original | nada
    [ValidateSet('nada', 'maximo', 'original')][string]$Wifi = 'nada',
    [switch]$Limpiar,
    [switch]$BorrarCarpeta,
    # Config D: llama-bench local en esta PC, con el modelo copiado en $Destino y rpc-server apagado.
    [switch]$BenchLocal,
    [string]$Modelo = 'C:\dei-nodo\OLMoE-1B-7B-0924-Q4_K_M.gguf',
    [int]$Repeticiones = 5
)
$ErrorActionPreference = 'Stop'

$estado = Join-Path $Destino 'estado.json'
$subWifi = '19cbb8fa-5279-450e-9fac-8a3d5fedd0c1'    # Configuracion del adaptador inalambrico
$ajusteWifi = '12bbebe6-58d6-4636-95bb-3217ef867c1a' # Modo de ahorro de energia

function Leer-Ac($subgrupo, $ajuste) {
    # La salida de powercfg sale localizada: se toma el penultimo valor 0x..., que es el de corriente alterna.
    $v = [regex]::Matches((powercfg /query SCHEME_CURRENT $subgrupo $ajuste | Out-String), '0x[0-9a-fA-F]+')
    [Convert]::ToInt32($v[$v.Count - 2].Value, 16)
}

function Leer-Estado {
    if (Test-Path $estado) { Get-Content $estado -Raw | ConvertFrom-Json } else { [pscustomobject]@{} }
}

function Guardar-Estado($obj) {
    New-Item -ItemType Directory -Force $Destino | Out-Null
    # Sin BOM, igual que el resto de los archivos.
    [IO.File]::WriteAllText($estado, ($obj | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))
}

function Poner-Wifi($valor) {
    powercfg /setacvalueindex SCHEME_CURRENT $subWifi $ajusteWifi $valor | Out-Null
    powercfg /setactive SCHEME_CURRENT | Out-Null
}

$esAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $esAdmin) { throw 'Hace falta PowerShell como administrador.' }

if ($Limpiar) {
    Get-Process ggml-rpc-server -ErrorAction SilentlyContinue | Stop-Process -Force
    foreach ($regla in 'DEI-rpc-in', 'DEI-ping-in') {
        Get-NetFirewallRule -Name $regla -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    }
    $e = Leer-Estado
    $minutos = 60   # valor original informado: 0xe10 = 3600 s
    if ($null -ne $e.suspension_ac_s) { $minutos = [int]($e.suspension_ac_s / 60) }
    powercfg /change standby-timeout-ac $minutos
    if ($null -ne $e.wifi_ahorro_ac) { Poner-Wifi $e.wifi_ahorro_ac }
    net use "$Origen" /delete 2>$null | Out-Null
    # La cache de tensores de rpc-server (-c) queda fuera de $Destino, en el perfil del usuario que lo corrio.
    $cache = Join-Path $env:LOCALAPPDATA 'llama.cpp\rpc'
    if (Test-Path $cache) {
        $bytes = (Get-ChildItem $cache -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
        "Cache de rpc-server: $cache = $([Math]::Round($bytes / 1MB, 1)) MB; se borra"
        Remove-Item $cache -Recurse -Force
        $padre = Split-Path $cache -Parent
        if (-not (Get-ChildItem $padre -Force -ErrorAction SilentlyContinue)) { Remove-Item $padre -Force; "Carpeta vacia borrada: $padre" }
    } else {
        "Cache de rpc-server: no existe $cache (si corriste el nodo con otro usuario, revisa su perfil)"
    }
    if ($BorrarCarpeta) { Set-Location C:\; Remove-Item $Destino -Recurse -Force -ErrorAction SilentlyContinue }
    'Limpieza hecha:'
    "  rpc-server en ejecucion: $(@(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue).Count)"
    "  reglas DEI-*: $(@(Get-NetFirewallRule -Name 'DEI-*' -ErrorAction SilentlyContinue).Count)"
    "  suspension en corriente: $(Leer-Ac SUB_SLEEP STANDBYIDLE) s (se esperaba $($minutos * 60))"
    "  ahorro Wi-Fi en corriente: $(Leer-Ac $subWifi $ajusteWifi)"
    return
}

if ($BenchLocal) {
    if (@(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue).Count -gt 0) { throw 'Apaga rpc-server (Ctrl+C en su ventana) antes de medir D.' }
    if (-not (Test-Path $Modelo)) { throw "Falta el modelo copiado en $Modelo (no se lee de la carpeta compartida)." }
    $json = Join-Path $Destino 'D.json'
    $ramD = Join-Path $Destino 'ram-D.csv'
    Remove-Item $ramD -ErrorAction SilentlyContinue
    $muestreo = Start-Job -ArgumentList $ramD -ScriptBlock {
        param($a)
        while ($true) {
            $os = Get-CimInstance Win32_OperatingSystem
            # Tercera columna: paginas/s (Win32_PerfFormattedData no depende del idioma del sistema).
            $pag = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory).PagesPersec
            "$((Get-Date).ToString('o')),$([Math]::Round(($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1024, 1)),$pag" | Add-Content -Path $a
            Start-Sleep -Seconds 1
        }
    }
    Start-Sleep -Seconds 2
    $libreAntes = [Math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024, 1)
    "RAM libre antes de D: $libreAntes MB"
    $bench = Join-Path $Destino 'bin\llama-bench.exe'
    "Config D: $bench -m $Modelo -t $Hilos -p 512 -n 128 -r $Repeticiones -o json -ngl 0"
    cmd /c "`"$bench`" -m `"$Modelo`" -t $Hilos -p 512 -n 128 -r $Repeticiones -o json -ngl 0 > `"$json`" 2> `"$Destino\D.log`""
    $libreDespues = [Math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024, 1)
    Stop-Job $muestreo; Remove-Job $muestreo -Force
    $m = Import-Csv $ramD -Header t,usado_mb,paginas_s
    "RAM libre despues de D: $libreDespues MB"
    "RAM usada: min $(($m.usado_mb | % {[double]$_} | Measure-Object -Minimum).Minimum) MB, max $(($m.usado_mb | % {[double]$_} | Measure-Object -Maximum).Maximum) MB"
    "Paginas/s durante D: max $(($m.paginas_s | % {[double]$_} | Measure-Object -Maximum).Maximum), media $([Math]::Round(($m.paginas_s | % {[double]$_} | Measure-Object -Average).Average, 1))"
    foreach ($f in Get-Content $json -Raw | ConvertFrom-Json) { "n_prompt=$($f.n_prompt) n_gen=$($f.n_gen) avg_ts=$($f.avg_ts) stddev=$($f.stddev_ts)" }
    "Resultado en $json y RAM en $ramD"
    return
}

New-Item -ItemType Directory -Force (Join-Path $Destino 'bin') | Out-Null

# Estado original, solo la primera vez: si se corre dos veces no se pisa con los valores ya cambiados.
$e = Leer-Estado
if ($null -eq $e.suspension_ac_s) {
    $e = [pscustomobject]@{ suspension_ac_s = (Leer-Ac SUB_SLEEP STANDBYIDLE); wifi_ahorro_ac = (Leer-Ac $subWifi $ajusteWifi) }
    Guardar-Estado $e
}
"Originales guardados: suspension_ac_s=$($e.suspension_ac_s) wifi_ahorro_ac=$($e.wifi_ahorro_ac)"

if ($Wifi -eq 'maximo') { Poner-Wifi 0 }
if ($Wifi -eq 'original') { Poner-Wifi $e.wifi_ahorro_ac }
"Ahorro Wi-Fi en corriente ahora: $(Leer-Ac $subWifi $ajusteWifi)  (0 = rendimiento maximo)"

# 1. Binarios desde la principal
Copy-Item "$Origen\*" (Join-Path $Destino 'bin') -Recurse -Force
# 2. Sin suspension en corriente alterna
powercfg /change standby-timeout-ac 0
# 3. Firewall: solo TCP del puerto, solo perfil Privado, solo desde la principal
Get-NetFirewallRule -Name 'DEI-rpc-in' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
New-NetFirewallRule -Name 'DEI-rpc-in' -DisplayName 'DEI rpc-server' -Direction Inbound -Action Allow -Protocol TCP `
    -LocalPort $Puerto -Profile Private -RemoteAddress $IpPrincipal | Out-Null

# Muestreo de RAM cada segundo en ram.csv: fecha, RAM usada del sistema (MB), memoria del rpc-server (MB).
$ram = Join-Path $Destino 'ram.csv'
Remove-Item $ram -ErrorAction SilentlyContinue
$muestreo = Start-Job -ArgumentList $ram -ScriptBlock {
    param($a)
    while ($true) {
        $os = Get-CimInstance Win32_OperatingSystem
        $usado = [Math]::Round(($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1024, 1)
        $p = Get-Process ggml-rpc-server -ErrorAction SilentlyContinue
        $ws = if ($p) { [Math]::Round(($p | Measure-Object WorkingSet64 -Sum).Sum / 1MB, 1) } else { 0 }
        "$((Get-Date).ToString('o')),$usado,$ws" | Add-Content -Path $a
        Start-Sleep -Seconds 1
    }
}

# 4. rpc-server en primer plano; Ctrl+C lo detiene. Con -c los tensores quedan en cache local.
$exe = Join-Path $Destino 'bin\ggml-rpc-server.exe'
"Arrancando: $exe -H $Ip -p $Puerto -t $Hilos -c"
$log = Join-Path $Destino 'ggml-rpc-server.log'
try {
    cmd /c "`"$exe`" -H $Ip -p $Puerto -t $Hilos -c 2>&1" | Tee-Object -FilePath $log
} finally {
    Stop-Job $muestreo -ErrorAction SilentlyContinue; Remove-Job $muestreo -Force -ErrorAction SilentlyContinue
}
