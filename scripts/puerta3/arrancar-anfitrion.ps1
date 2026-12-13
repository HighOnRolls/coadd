# T3.14: arranca el anfitrion de la prueba de la puerta 3 (relay + coordinador).
# Uso: clic derecho -> Ejecutar con PowerShell (o powershell -NoProfile -ExecutionPolicy Bypass -File arrancar-anfitrion.ps1)
# Escribe invitacion.txt (codigo dei1...) y pids.txt en la carpeta del kit. Para parar: parar.ps1.
# Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
# 6/12 (Opus): la ventana ya no se cierra sola (Enter al final, tambien si hay error); antes de borrar app-anfitrion
# avisa si quedo algun dei/dei-app corriendo desde esa carpeta; el aviso de firewall lee el registro (sin admin).
param(
    [string]$Modelo = 'D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf',
    [int]$PuertoRelay = 4175,
    # T3.19: puerto de la conexion directa por LAN (`dei red crear --puerto-directo`, por defecto 4176).
    [int]$PuertoDirecto = 4176,
    # La invitacion exige https:// (http solo hacia 127.0.0.1, invitacion.rs): el modelo se baja de Hugging Face.
    [string]$UrlModelo = 'https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf',
    [int]$PuertoApi = 4177,
    [double]$RamAnfitrionGb = 0.3,
    # K1: prueba por internet. Con -IpPublica la invitacion lleva /ip4/<IpPublica>/tcp/<PuertoRelay> en vez de la IP de la LAN.
    # El puerto directo (4176) no va en la invitacion (el formato solo lleva relays): se anuncia por el relay; el router
    # tiene que reenviar TCP 4175 y 4176 a la PC.
    [string]$IpPublica = '',
    # K1: identidad del relay (relay.key); se copia a la red para que el PeerId, y con el la invitacion, no cambie.
    [string]$ClaveRelay = '',
    # 8/12: PeerId del relay (el de -ClaveRelay) para sumar la direccion de la LAN como segundo relay de la invitacion.
    [string]$PeerIdRelay = '',
    [string]$IpLanEsperada = '192.168.1.85',
    # K1: carpeta de trabajo (pids, logs, datos, app). Por defecto la del script; con el kit dentro del repo conviene otra.
    [string]$Kit = '',
    # K1: zip del que sale dei.exe. Por defecto el primer DEI-*-windows.zip de la carpeta del kit.
    [string]$ZipDei = ''
)
$ErrorActionPreference = 'Stop'
try {
    $kit = if ($Kit) { $Kit } else { $PSScriptRoot }
    New-Item -ItemType Directory -Force $kit | Out-Null
    $zip = if ($ZipDei) { Get-Item $ZipDei } else { Get-ChildItem (Join-Path $kit 'DEI-*-windows.zip') | Select-Object -First 1 }
    if (-not $zip) { throw 'No encuentro Coadd-<version>-windows.zip en la carpeta del kit' }
    if (-not (Test-Path $Modelo)) { throw "No encuentro el modelo: $Modelo" }
    if (Test-Path (Join-Path $kit 'pids.txt')) { throw 'Ya hay un pids.txt: corre parar.ps1 antes de arrancar de nuevo' }

    $app = Join-Path $kit 'app-anfitrion'
    $vivos = Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -like "$app\*" }
    if ($vivos) {
        $lista = ($vivos | ForEach-Object { "$($_.Name) (PID $($_.ProcessId))" }) -join ', '
        throw "Quedo corriendo desde app-anfitrion: $lista. Corre parar.ps1 y volve a probar."
    }

    # IP de la LAN: la de la interfaz con la ruta por defecto (no fija).
    $ruta = Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object RouteMetric | Select-Object -First 1
    $ip = (Get-NetIPAddress -InterfaceIndex $ruta.InterfaceIndex -AddressFamily IPv4 | Select-Object -First 1).IPAddress
    if (-not $ip) { throw 'No pude detectar la IP de la LAN' }
    Write-Host "IP de la LAN: $ip"
    if ($IpPublica) {
        if ($IpPublica -notmatch '^\d{1,3}(\.\d{1,3}){3}$') { throw "-IpPublica tiene que ser una IPv4 (me pasaron '$IpPublica')" }
        if ($ClaveRelay -and -not (Test-Path $ClaveRelay)) { throw "No encuentro -ClaveRelay: $ClaveRelay" }
        if ($ip -ne $IpLanEsperada) {
            Write-Host ''
            Write-Host "ATENCION: la IP de esta PC en la LAN ahora es $ip y las reglas del router reenvian a $IpLanEsperada." -ForegroundColor Red
            Write-Host "Franco NO va a poder entrar hasta que edites las reglas del router (reenvio TCP 4175 y 4176 -> $ip) o reserves la IP." -ForegroundColor Red
            Write-Host ''
        }
    }
    $direccionRelay = if ($IpPublica) { $IpPublica } else { $ip }

    # El dei.exe sale del mismo zip que se le da al probador.
    if (Test-Path $app) { Remove-Item $app -Recurse -Force }
    Expand-Archive $zip.FullName $app
    $dei = Get-ChildItem $app -Recurse -Filter dei.exe | Select-Object -First 1
    if (-not $dei) { throw 'El zip no trae dei.exe' }

    $logs = Join-Path $kit 'logs'
    New-Item -ItemType Directory -Force $logs | Out-Null
    $datos = Join-Path $kit 'datos-anfitrion'
    New-Item -ItemType Directory -Force $datos | Out-Null
    $invitacion = Join-Path $kit 'invitacion.txt'
    # Una invitacion vieja de la carpeta de datos se tomaria como la nueva (K1): se borra antes de arrancar.
    Remove-Item (Join-Path $datos 'redes\dei\invitacion.txt') -ErrorAction SilentlyContinue
    Remove-Item $invitacion -ErrorAction SilentlyContinue

    # Qwen3-0.6B pesa 0.47 GB: con la RAM real del anfitrion entra solo y la red no necesita a nadie. Para que haga falta
    # un nodo, el anfitrion declara poca RAM libre en su equipo.json (sin RAM total, el planificador usa la libre).
    # No se usa --tope-ram-gb: el runtime pide ~0.64 GiB privados y con un tope menor ni el bloque carga (T3.14).
    $carpetaRed = Join-Path $datos 'redes\dei'
    New-Item -ItemType Directory -Force $carpetaRed | Out-Null
    if ($ClaveRelay) { Copy-Item $ClaveRelay (Join-Path $carpetaRed 'relay.key') -Force }
    $equipo = (& $dei.FullName equipo medir) -join "`n" | ConvertFrom-Json
    $equipo.ram_total_bytes = $null
    $equipo.ram_libre_bytes = [int64]($RamAnfitrionGb * 1e9)
    $equipo | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $carpetaRed 'equipo.json') -Encoding ascii

    # 8/12 (Opus): con -IpPublica la invitacion lleva primero el relay publico y despues el de la LAN,
    # para que un nodo de la casa (sin NAT loopback) entre por la LAN y siga por internet si cambia de red.
    $argsCrear = @('red', 'crear', '--modelo', $Modelo, '--url-modelo', $UrlModelo,
        '--relay-publico', "${direccionRelay}:$PuertoRelay")
    if ($IpPublica -and $PeerIdRelay -and $ip -and ($ip -ne $IpPublica)) { $argsCrear += @('--relay-publico', "/ip4/$ip/tcp/$PuertoRelay/p2p/$PeerIdRelay") }
    $argsCrear += @('--puerto-relay', $PuertoRelay, '--carpeta', $datos, '--puerto-api', $PuertoApi, '--puerto-directo', $PuertoDirecto)
    $crear = Start-Process $dei.FullName -ArgumentList $argsCrear -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $logs 'anfitrion.out.log') -RedirectStandardError (Join-Path $logs 'anfitrion.err.log')
    "$($crear.Id) dei" | Set-Content (Join-Path $kit 'pids.txt') -Encoding ascii

    # Espera la invitacion (el manifiesto se genera leyendo el GGUF una vez).
    Write-Host 'Arrancando el anfitrion (hasta 3 minutos)...'
    $codigo = $null
    for ($i = 0; $i -lt 180 -and -not $codigo; $i++) {
        Start-Sleep 1
        if ($crear.HasExited) { throw "dei red crear termino con codigo $($crear.ExitCode); mira logs\anfitrion.err.log" }
        $f = Join-Path $datos 'redes\dei\invitacion.txt'
        if (Test-Path $f) {
            $t = (Get-Content $f -Raw).Trim()
            if ($t.StartsWith('dei1.')) { $codigo = $t }
        }
    }
    if (-not $codigo) { throw 'No aparecio la invitacion en 180 s' }
    $codigo | Set-Content $invitacion -Encoding ascii

    # Regla de firewall: se lee del registro porque Get-NetFirewallRule pide administrador.
    $reglas = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules' -ErrorAction SilentlyContinue
    $hayRegla = $reglas -and ($reglas.PSObject.Properties | Where-Object { $_.Value -is [string] -and $_.Value -match "LPort=$PuertoRelay\|" -and $_.Value -match 'Active=TRUE' -and $_.Value -match 'Dir=In' })
    $hayReglaDirecto = $reglas -and ($reglas.PSObject.Properties | Where-Object { $_.Value -is [string] -and $_.Value -match "LPort=$PuertoDirecto\|" -and $_.Value -match 'Active=TRUE' -and $_.Value -match 'Dir=In' })

    Write-Host ''
    Write-Host '==================== ANFITRION LISTO ====================' -ForegroundColor Green
    Write-Host 'El anfitrion sigue corriendo de fondo aunque cierres esta ventana.'
    if ($IpPublica) { Write-Host "Invitacion PUBLICA: relay en ${IpPublica}:$PuertoRelay (comprobar que 4175 este abierto: https://portchecker.io)" }
    Write-Host "Codigo de invitacion (tambien en $invitacion):"
    Write-Host ''
    Write-Host $codigo -ForegroundColor Yellow
    Write-Host ''
    Write-Host "API del anfitrion: http://127.0.0.1:$PuertoApi  (estado: $datos\redes\dei\estado-red.log)"
    if (-not $hayRegla) {
        Write-Host "AVISO: no hay regla de firewall de entrada para el puerto ${PuertoRelay}: otros equipos (y el Sandbox) no van a poder entrar. Ver LEEME.md." -ForegroundColor Red
    }
    if (-not $hayReglaDirecto) {
        Write-Host "AVISO: no hay regla de firewall de entrada para el puerto directo ${PuertoDirecto}: los nodos de la LAN van a entrar por el relay (mas lento). Ver LEEME.md." -ForegroundColor Yellow
    }
    Write-Host 'Para terminar todo: parar.ps1 (clic derecho -> Ejecutar con PowerShell).'
}
catch {
    Write-Host ''
    Write-Host "ERROR: $($_.Exception.Message)" -ForegroundColor Red
}
finally {
    Write-Host ''
    Read-Host 'Enter para cerrar esta ventana' | Out-Null
}
