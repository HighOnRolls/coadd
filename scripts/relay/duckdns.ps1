# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

<#
T3.19: actualiza la IP de un subdominio de DuckDNS (Windows).
Uso:  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\relay\duckdns.ps1 -Subdominio dei-relay1
      (opcional: -Ip 203.0.113.5; sin -Ip, DuckDNS toma la IP desde la que se llama)
El token se lee de %APPDATA%\DEI\duckdns.txt (una linea, solo el token). Nunca va por la linea
de comandos ni dentro del repo, y el script no lo imprime.
#>
param(
    [Parameter(Mandatory = $true)][string]$Subdominio,
    [string]$Ip = ''
)
$ErrorActionPreference = 'Stop'

# Solo el nombre, sin ".duckdns.org": evita armar una URL rara con lo que llegue por parametro.
if ($Subdominio -notmatch '^[a-z0-9][a-z0-9-]{0,62}$') {
    Write-Error "Subdominio invalido: usar solo minusculas, numeros y guiones (por ejemplo dei-relay1)."
    exit 2
}
if ($Ip -ne '' -and $Ip -notmatch '^[0-9a-fA-F:.]{2,45}$') {
    Write-Error "-Ip invalida."
    exit 2
}

$archivoToken = Join-Path $env:APPDATA 'DEI\duckdns.txt'
if (-not (Test-Path -LiteralPath $archivoToken)) {
    Write-Error "Falta ${archivoToken}: crealo con una sola linea que tenga tu token de DuckDNS."
    exit 2
}
$token = (Get-Content -LiteralPath $archivoToken -TotalCount 1).Trim()
if ($token -notmatch '^[0-9a-fA-F-]{8,64}$') {
    Write-Error "El contenido de $archivoToken no parece un token de DuckDNS (una linea, solo el token)."
    exit 2
}

# La URL lleva el token: no se imprime ni se deja en un mensaje de error.
$url = "https://www.duckdns.org/update?domains=$Subdominio&token=$token&ip=$Ip"
try {
    $respuesta = (Invoke-RestMethod -Uri $url -Method Get -TimeoutSec 20).ToString().Trim()
}
catch {
    Write-Error "No se pudo llamar a DuckDNS (sin internet o servicio caido)."
    exit 1
}
if ($respuesta -like 'OK*') {
    Write-Output "DuckDNS: $Subdominio.duckdns.org actualizado."
    exit 0
}
Write-Error "DuckDNS rechazo la actualizacion (respuesta: $respuesta). Revisar el token y el nombre del subdominio."
exit 1
