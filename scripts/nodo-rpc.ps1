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
    # Junta los resultados en $Destino\resultados-melina.zip e imprime su SHA-256 (sin bin, sin el modelo).
    [switch]$Empaquetar,
    [string]$Modelo = 'C:\dei-nodo\OLMoE-1B-7B-0924-Q4_K_M.gguf',
    [int]$Repeticiones = 5,
    # Solo si estado.json se perdio con los valores ya cambiados: los originales, dichos a mano (nunca se inventan).
    [int]$SuspensionOriginalS = -1,
    [int]$WifiOriginal = -1
)
$ErrorActionPreference = 'Stop'
# Para saber con certeza que version corrio en cada PC.
"nodo-rpc.ps1 SHA-256 $((Get-FileHash $PSCommandPath -Algorithm SHA256).Hash.Substring(0, 16))"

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
    # Los originales nunca se sobrescriben: si ya existe estado.json, se corta aca.
    if (Test-Path $estado) { throw "$estado ya existe; no se sobrescribe." }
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
# Cada modo hace una sola cosa: ninguno cae al arranque completo.
if (@($Limpiar, $BenchLocal, $Empaquetar | Where-Object { $_ }).Count -gt 1) { throw 'Usa un solo modo: -Limpiar, -BenchLocal o -Empaquetar.' }

if ($Empaquetar) {
    $zip = Join-Path $Destino 'resultados-melina.zip'
    $prep = Join-Path $env:TEMP 'dei-resultados-melina'
    Remove-Item $prep, $zip -Recurse -Force -ErrorAction SilentlyContinue
    $raiz = (Resolve-Path $Destino).Path.TrimEnd('\')
    $binDir = Join-Path $raiz 'bin'
    $lista = Get-ChildItem $raiz -Recurse -File | Where-Object {
        -not $_.FullName.StartsWith($binDir + '\') -and $_.Extension -ne '.gguf' -and $_.Extension -ne '.ps1' -and $_.Name -ne 'resultados-melina.zip'
    }
    foreach ($a in $lista) {
        $rel = $a.FullName.Substring($raiz.Length + 1)
        New-Item -ItemType Directory -Force (Split-Path (Join-Path $prep $rel) -Parent) | Out-Null
        Copy-Item $a.FullName (Join-Path $prep $rel)
    }
    Compress-Archive -Path (Join-Path $prep '*') -DestinationPath $zip
    Remove-Item $prep -Recurse -Force
    "Archivos en el zip: $(@($lista).Count)"
    $lista | ForEach-Object { '  {0,12:N0} B  {1}' -f $_.Length, $_.FullName.Substring($raiz.Length + 1) }
    "Zip: $zip ($([Math]::Round((Get-Item $zip).Length / 1KB, 1)) KB)"
    "SHA-256: $((Get-FileHash $zip -Algorithm SHA256).Hash)"
    return
}

if ($Limpiar) {
    # Sin zip de resultados no se borra la carpeta: -Limpiar -BorrarCarpeta puede llevarse los unicos datos de MELINA.
    if ($BorrarCarpeta -and -not (Test-Path (Join-Path $Destino 'resultados-melina.zip'))) {
        throw "Falta $Destino\resultados-melina.zip: corre primero -Empaquetar y pasa el zip a la principal."
    }
    Get-Process ggml-rpc-server -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 1
    # Un rpc-server que sobrevive (p. ej. tras cerrar la ventana del nodo) tiene que quedar a la vista, no pasar de largo.
    $vivos = @(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue)
    if ($vivos.Count -gt 0) {
        $vivos | Stop-Process -Force
        Start-Sleep -Seconds 2
        $vivos = @(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue)
        if ($vivos.Count -gt 0) { throw "ggml-rpc-server sigue vivo (PID $($vivos.Id -join ', ')): cerralo a mano antes de seguir." }
    }
    foreach ($regla in 'DEI-rpc-in', 'DEI-ping-in') {
        Get-NetFirewallRule -Name $regla -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    }
    $e = Leer-Estado
    $minutos = 60   # valor original informado: 0xe10 = 3600 s
    if ($null -ne $e.suspension_ac_s) { $minutos = [int]($e.suspension_ac_s / 60) }
    powercfg /change standby-timeout-ac $minutos
    if ($null -ne $e.wifi_ahorro_ac) { Poner-Wifi $e.wifi_ahorro_ac }
    else { 'AVISO: estado.json no tiene el valor original del Wi-Fi; no se restaura. Ponelo a mano: Opciones de energia > Configuracion del adaptador inalambrico > Modo de ahorro de energia (con corriente).' }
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
    if ($BorrarCarpeta) {
        Set-Location C:\
        # Los errores no se tragan: un archivo en uso (p. ej. el zip abierto por el mail o el navegador) tiene que verse.
        try { Remove-Item $Destino -Recurse -Force -ErrorAction Stop }
        catch { "AVISO: no se pudo borrar todo $Destino : $($_.Exception.Message)" }
        if (Test-Path $Destino) {
            'AVISO: quedaron estos archivos (cerra lo que los tenga abiertos y borralos a mano):'
            Get-ChildItem $Destino -Recurse -Force | ForEach-Object { '  {0,12:N0} B  {1}' -f $_.Length, $_.FullName }
        }
    }
    'Limpieza hecha:'
    "  carpeta $Destino : $(if (Test-Path $Destino) { 'EXISTE' } else { 'no existe' })"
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
            # Columnas 3 y 4: paginas/s y paginas escritas al pagefile/s (la clase no depende del idioma del sistema).
            # Solo la segunda indica presion de memoria: el mmap del modelo suma paginas/s aunque sobre RAM.
            $mem = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory
            "$((Get-Date).ToString('o')),$([Math]::Round(($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1024, 1)),$($mem.PagesPersec),$($mem.PagesOutputPersec)" | Add-Content -Path $a
            Start-Sleep -Seconds 1
        }
    }
    Start-Sleep -Seconds 2
    $libreAntes = [Math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024, 1)
    "RAM libre antes de D: $libreAntes MB"
    $bench = Join-Path $Destino 'bin\llama-bench.exe'
    "Config D: $bench -v -m $Modelo -t $Hilos -p 512 -n 128 -r $Repeticiones -o json -ngl 0"
    # -v solo agrega logs a stderr (D.log); de ahi sale el tiempo de carga para separar fases.
    $t0 = [datetimeoffset]::Now
    cmd /c "`"$bench`" -v -m `"$Modelo`" -t $Hilos -p 512 -n 128 -r $Repeticiones -o json -ngl 0 > `"$json`" 2> `"$Destino\D.log`""
    $t1 = [datetimeoffset]::Now
    $libreDespues = [Math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024, 1)
    Stop-Job $muestreo; Remove-Job $muestreo -Force
    $m = Import-Csv $ramD -Header t,usado_mb,paginas_s,salida_s
    "RAM libre despues de D: $libreDespues MB"
    "RAM usada: min $(($m.usado_mb | % {[double]$_} | Measure-Object -Minimum).Minimum) MB, max $(($m.usado_mb | % {[double]$_} | Measure-Object -Maximum).Maximum) MB"
    # Fases: carga = desde el inicio hasta inicio + "load time" (el mmap tambien suma paginas/s); medicion = el resto.
    $carga = Select-String -Path "$Destino\D.log" -Pattern 'load time\s*=\s*([\d.]+)\s*ms' | Select-Object -First 1
    if ($carga) {
        $finCarga = $t0.AddMilliseconds([double]::Parse($carga.Matches[0].Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture))
        "Tiempo de carga segun D.log: $($carga.Matches[0].Groups[1].Value) ms"
        # El mmap sigue trayendo paginas durante el primer test: la mitad final de la medicion es el regimen estable.
        $mitad = $finCarga.AddSeconds(($t1 - $finCarga).TotalSeconds / 2)
        foreach ($fase in @(@('carga', { param($t) $t -le $finCarga }), @('medicion', { param($t) $t -gt $finCarga }), @('medicion (mitad final)', { param($t) $t -gt $mitad }))) {
            $fil = @($m | Where-Object { & $fase[1] ([datetimeoffset]$_.t) })
            $s = @($fil | ForEach-Object { [double]$_.paginas_s })
            $o = @($fil | ForEach-Object { [double]$_.salida_s })
            if ($s.Count -gt 0) { "Paginas/s fase $($fase[0]): muestras=$($s.Count) max=$(($s | Measure-Object -Maximum).Maximum) media=$([Math]::Round(($s | Measure-Object -Average).Average, 1)) | escritas al pagefile/s: max=$(($o | Measure-Object -Maximum).Maximum) media=$([Math]::Round(($o | Measure-Object -Average).Average, 1))" }
            else { "Paginas/s fase $($fase[0]): sin muestras" }
        }
    } else {
        "No se encontro 'load time' en D.log: paginas/s sin separar por fase."
        "Paginas/s durante D: max $(($m.paginas_s | % {[double]$_} | Measure-Object -Maximum).Maximum), media $([Math]::Round(($m.paginas_s | % {[double]$_} | Measure-Object -Average).Average, 1))"
    }
    foreach ($f in Get-Content $json -Raw | ConvertFrom-Json) { "n_prompt=$($f.n_prompt) n_gen=$($f.n_gen) avg_ts=$($f.avg_ts) stddev=$($f.stddev_ts)" }
    "Resultado en $json y RAM en $ramD"
    return
}

# Un rpc-server vivo traba la copia de las DLL y puede ser de otra corrida: se corta antes de tocar nada.
$vivos = @(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue)
if ($vivos.Count -gt 0) { throw "Ya hay un ggml-rpc-server en ejecucion (PID $($vivos.Id -join ', ')): cerralo antes de arrancar el nodo." }

New-Item -ItemType Directory -Force (Join-Path $Destino 'bin') | Out-Null

# Estado original, solo la primera vez: si se corre dos veces no se pisa con los valores ya cambiados.
$e = Leer-Estado
if ($null -eq $e.suspension_ac_s) {
    # Sin estado.json no se sabe si los valores actuales son los originales. Una suspension ya en 0 es la marca
    # de una corrida anterior de este script: en ese caso no se guarda nada y se pide el valor a mano.
    $susp = if ($SuspensionOriginalS -ge 0) { $SuspensionOriginalS } else { Leer-Ac SUB_SLEEP STANDBYIDLE }
    if ($susp -eq 0 -and $SuspensionOriginalS -lt 0) {
        throw 'No existe estado.json y la suspension en corriente ya esta en 0 (la pone este script). Pasa -SuspensionOriginalS <segundos> y -WifiOriginal <0-3> con los valores reales.'
    }
    $wf = if ($WifiOriginal -ge 0) { $WifiOriginal } else { Leer-Ac $subWifi $ajusteWifi }
    $e = [pscustomobject]@{ suspension_ac_s = $susp; wifi_ahorro_ac = $wf }
    Guardar-Estado $e
}
"Originales guardados: suspension_ac_s=$($e.suspension_ac_s) wifi_ahorro_ac=$($e.wifi_ahorro_ac)"
if ($e.suspension_ac_s -eq 0) { 'AVISO: la suspension original en estado.json es 0; si no es el valor real de esta PC, corregi estado.json.' }

if ($Wifi -eq 'maximo') { Poner-Wifi 0 }
if ($Wifi -eq 'original') {
    if ($null -eq $e.wifi_ahorro_ac) { 'AVISO: estado.json no tiene el Wi-Fi original; -Wifi original no hace nada.' } else { Poner-Wifi $e.wifi_ahorro_ac }
}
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
# Si la ventana se cierra, cmd muere pero ggml-rpc-server puede seguir vivo: se cierra tambien al salir de PowerShell.
# shortcut: el evento Exiting no esta garantizado al cerrar la ventana con la X; -Limpiar lo verifica y avisa.
$null = Register-EngineEvent -SourceIdentifier PowerShell.Exiting -Action { Get-Process ggml-rpc-server -ErrorAction SilentlyContinue | Stop-Process -Force }
try {
    cmd /c "`"$exe`" -H $Ip -p $Puerto -t $Hilos -c 2>&1" | Tee-Object -FilePath $log
} finally {
    Stop-Job $muestreo -ErrorAction SilentlyContinue; Remove-Job $muestreo -Force -ErrorAction SilentlyContinue
    Get-Process ggml-rpc-server -ErrorAction SilentlyContinue | Stop-Process -Force
}
