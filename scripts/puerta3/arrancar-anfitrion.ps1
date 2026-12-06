# T3.14: arranca el anfitrion de la prueba de la puerta 3 (relay + coordinador + servidor del modelo).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File arrancar-anfitrion.ps1
# Escribe invitacion.txt (codigo dei1...) y pids.txt en la carpeta del kit. Para parar: parar.ps1.
# Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
param(
    [string]$Modelo = 'D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf',
    [int]$PuertoRelay = 4175,
    [int]$PuertoModelo = 4176,
    [int]$PuertoApi = 4177,
    [double]$TopeGb = 0.2
)
$ErrorActionPreference = 'Stop'
$kit = $PSScriptRoot
$zip = Get-ChildItem (Join-Path $kit 'DEI-*-windows.zip') | Select-Object -First 1
if (-not $zip) { throw 'No encuentro DEI-<version>-windows.zip en la carpeta del kit' }
if (-not (Test-Path $Modelo)) { throw "No encuentro el modelo: $Modelo" }
if (Test-Path (Join-Path $kit 'pids.txt')) { throw 'Ya hay un pids.txt: corre parar.ps1 antes de arrancar de nuevo' }

# IP de la LAN: la de la interfaz con la ruta por defecto (no fija).
$ruta = Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object RouteMetric | Select-Object -First 1
$ip = (Get-NetIPAddress -InterfaceIndex $ruta.InterfaceIndex -AddressFamily IPv4 | Select-Object -First 1).IPAddress
if (-not $ip) { throw 'No pude detectar la IP de la LAN' }
Write-Host "IP de la LAN: $ip"

# El dei.exe sale del mismo zip que se le da al probador.
$app = Join-Path $kit 'app-anfitrion'
if (Test-Path $app) { Remove-Item $app -Recurse -Force }
Expand-Archive $zip.FullName $app
$dei = Get-ChildItem $app -Recurse -Filter dei.exe | Select-Object -First 1
if (-not $dei) { throw 'El zip no trae dei.exe' }

$logs = Join-Path $kit 'logs'
New-Item -ItemType Directory -Force $logs | Out-Null
$datos = Join-Path $kit 'datos-anfitrion'
New-Item -ItemType Directory -Force $datos | Out-Null
$invitacion = Join-Path $kit 'invitacion.txt'
Remove-Item $invitacion -ErrorAction SilentlyContinue

$python = (Get-Command python).Source
$srv = Start-Process $python -ArgumentList @('-I', (Join-Path $kit 'servidor-rango-lan.py'), $Modelo, $ip, $PuertoModelo) -PassThru -WindowStyle Hidden -RedirectStandardError (Join-Path $logs 'modelo.err.log') -RedirectStandardOutput (Join-Path $logs 'modelo.out.log')
$pidsTexto = @("$($srv.Id) python")
$pidsTexto | Set-Content (Join-Path $kit 'pids.txt') -Encoding ascii

$crear = Start-Process $dei.FullName -ArgumentList @(
    'red', 'crear', '--modelo', $Modelo, '--url-modelo', "http://${ip}:$PuertoModelo/modelo.gguf",
    '--relay-publico', "${ip}:$PuertoRelay", '--puerto-relay', $PuertoRelay, '--carpeta', $datos,
    '--tope-ram-gb', $TopeGb, '--puerto-api', $PuertoApi) -PassThru -WindowStyle Hidden `
    -RedirectStandardOutput (Join-Path $logs 'anfitrion.out.log') -RedirectStandardError (Join-Path $logs 'anfitrion.err.log')
$pidsTexto += "$($crear.Id) dei"
$pidsTexto | Set-Content (Join-Path $kit 'pids.txt') -Encoding ascii

# Espera la invitacion (el manifiesto se genera leyendo el GGUF una vez).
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
Write-Host "Invitacion en $invitacion"
Write-Host $codigo
Write-Host "API del anfitrion: http://127.0.0.1:$PuertoApi  (estado: $datos\redes\dei\estado-red.log)"
if (-not (Get-NetFirewallRule -DisplayName 'DEI prueba puerta 3' -ErrorAction SilentlyContinue)) {
    Write-Host 'AVISO: no hay regla de firewall de entrada "DEI prueba puerta 3": otros equipos (y el Sandbox) no van a poder entrar. Ver LEEME.md.'
}
