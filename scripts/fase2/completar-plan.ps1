# T2.8 - Reemplaza los marcadores de plan-fase2.toml y escribe el plan listo.
# Uso: powershell -ExecutionPolicy Bypass -File scripts\fase2\completar-plan.ps1 -Relay /ip4/IP/tcp/4001/p2p/<id> -PeerMelina <id> -PeerServidor <id> `
#        -HomeServidor /root -ShaMelina <sha256.txt de MELINA> -ShaServidor <bloques.sha256 del servidor> -Salida plan.toml
# -ShaMelina / -ShaServidor son los archivos que dejan instalar-en-melina.ps1 y servidor-preparar.sh (lineas "sha  archivo").
# Falla si queda algun marcador <...> sin reemplazar. Sin dependencias: solo PowerShell.
param(
    [Parameter(Mandatory = $true)][string]$Relay,
    [Parameter(Mandatory = $true)][string]$PeerMelina,
    [Parameter(Mandatory = $true)][string]$PeerServidor,
    [Parameter(Mandatory = $true)][string]$HomeServidor,
    [Parameter(Mandatory = $true)][string]$ShaMelina,
    [Parameter(Mandatory = $true)][string]$ShaServidor,
    [string]$Plantilla = '',
    [Parameter(Mandatory = $true)][string]$Salida
)
$ErrorActionPreference = 'Stop'
if (-not $Plantilla) { $Plantilla = Join-Path $PSScriptRoot 'plan-fase2.toml' }
function ShaDe([string]$archivo, [string]$nombre) {
    $l = Get-Content $archivo | Where-Object { $_ -match "^([0-9a-f]{64})\s+\*?$([regex]::Escape($nombre))\s*$" } | Select-Object -First 1
    if (-not $l) { throw "no hay sha256 de $nombre en $archivo" }
    return $Matches[1]
}
$m = @{
    '<RELAY>'              = $Relay.TrimEnd('/')
    '<PEER_MELINA>'        = $PeerMelina
    '<PEER_SERVIDOR>'      = $PeerServidor
    '<HOME_SERVIDOR>'      = $HomeServidor.TrimEnd('/')
    '<SHA_MELINA_18_35>'   = (ShaDe $ShaMelina 'q6-18-35.gguf')
    '<SHA_SERVIDOR_36_47>' = (ShaDe $ShaServidor 'q6-36-47.gguf')
    '<SHA_SERVIDOR_18_47>' = (ShaDe $ShaServidor 'q6-18-47.gguf')
}
$t = Get-Content $Plantilla -Raw
foreach ($k in $m.Keys) { $t = $t.Replace($k, $m[$k]) }
$resto = [regex]::Matches($t, '<[A-Z_0-9]+>') | ForEach-Object { $_.Value } | Sort-Object -Unique
if ($resto) { throw "marcadores sin reemplazar: $($resto -join ', ')" }
[IO.File]::WriteAllText($Salida, $t, (New-Object Text.UTF8Encoding($false)))
Write-Output "plan escrito en $Salida"
if ($m['<SHA_SERVIDOR_18_47>'] -ne '6156304eb5a2c01d8c930646c68494f6694053b9115bdfbd2cfe27d8358ef014') {
    Write-Warning 'el sha256 de q6-18-47 del servidor NO es el de MELINA (6156304e...): revisar que usen el mismo dei'
}
