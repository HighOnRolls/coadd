# Arma el .zip para una PC prestada: dei.exe + unirme.bat, config.txt, actualizar.bat y LEEME.txt.
# Las plantillas estan en scripts\prestada\. El .zip y el .exe no van al repo.
# Uso: .\scripts\empaquetar-prestada.ps1 [-Exe <ruta a dei.exe>] [-Salida <carpeta>]
param(
    [string]$Exe = '',
    [string]$Salida = 'D:\dev\dei-resultados\prestada'
)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
$plantillas = Join-Path $PSScriptRoot 'prestada'

if (-not $Exe) {
    Push-Location $raiz
    try {
        # cmd /c: los avisos de cargo van a stderr y PowerShell 5.1 los tomaria como error con Stop.
        cmd /c 'cargo build --release -p dei-cli 2>&1'
        if ($LASTEXITCODE -ne 0) { throw 'cargo build --release fallo' }
    } finally { Pop-Location }
    $destino = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $raiz 'target' }
    $Exe = Join-Path $destino 'release\dei.exe'
}
if (-not (Test-Path $Exe)) { throw "No encuentro $Exe" }

New-Item -ItemType Directory -Force $Salida | Out-Null
$zip = Join-Path $Salida 'dei-prestada.zip'
$stage = Join-Path $env:TEMP ('dei-prestada-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $stage | Out-Null
try {
    Copy-Item $Exe (Join-Path $stage 'dei.exe')
    $sinBom = New-Object Text.UTF8Encoding($false)
    foreach ($f in 'unirme.bat', 'config.txt', 'actualizar.bat', 'LEEME.txt') {
        # CRLF para que cmd y el Bloc de notas lo lean bien.
        $t = [IO.File]::ReadAllText((Join-Path $plantillas $f))
        $t = ($t -replace "`r`n", "`n") -replace "`n", "`r`n"
        [IO.File]::WriteAllText((Join-Path $stage $f), $t, $sinBom)
    }
    if (Test-Path $zip) { Remove-Item $zip }
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
} finally {
    Remove-Item -Recurse -Force $stage
}
Write-Output "Listo: $zip"
