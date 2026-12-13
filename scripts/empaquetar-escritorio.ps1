# Arma Coadd-escritorio-<version>-windows.zip (T4.1): dei-escritorio.exe, dei.exe, vcomp140.dll, LICENSE y THIRD_PARTY.
# Compila dei-escritorio en release (Tauri). dei.exe y vcomp140.dll salen del build release que ya dejo
# empaquetar-app.ps1 (crt-static): este script NO recompila el motor; si falta, corre antes empaquetar-app.ps1.
# Sin instalador (el MSIX es T4.2). El .zip y los .exe no van al repo.
# Uso: .\scripts\empaquetar-escritorio.ps1 [-Salida <carpeta>] [-SinCompilar]
param(
    [string]$Salida = 'D:\dev\dei-resultados\zip',
    [switch]$SinCompilar
)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
$version = [regex]::Match((Get-Content (Join-Path $raiz 'Cargo.toml') -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
if (-not $version) { throw 'No encuentro la version en Cargo.toml' }
$destino = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $raiz 'target' }

if (-not $SinCompilar) {
    Push-Location $raiz
    try {
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
        # cmd /c: los avisos de cargo van a stderr y PowerShell 5.1 los tomaria como error con Stop.
        cmd /c 'cargo build --release -p dei-escritorio 2>&1'
        if ($LASTEXITCODE -ne 0) { throw 'cargo build --release fallo' }
    } finally { Pop-Location }
}
foreach ($e in 'dei.exe', 'dei-escritorio.exe') {
    if (-not (Test-Path (Join-Path $destino "release\$e"))) { throw "No encuentro release\$e en $destino" }
}

New-Item -ItemType Directory -Force $Salida | Out-Null
$zip = Join-Path $Salida "Coadd-escritorio-$version-windows.zip"
$stage = Join-Path $env:TEMP ('dei-escritorio-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $stage | Out-Null
try {
    foreach ($e in 'dei.exe', 'dei-escritorio.exe') { Copy-Item (Join-Path $destino "release\$e") (Join-Path $stage $e) }
    # ggml usa OpenMP: vcomp140.dll va al lado de los .exe; no hace falta instalar nada.
    $vcomp = Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.OpenMP\vcomp140.dll' | Select-Object -Last 1
    if (-not $vcomp) { throw 'No encuentro vcomp140.dll en el redistribuible de Visual Studio' }
    Copy-Item $vcomp.FullName $stage
    Copy-Item (Join-Path $raiz 'THIRD_PARTY.md') $stage
    Copy-Item (Join-Path $raiz 'LICENSE') (Join-Path $stage 'LICENSE.txt')
    if (Test-Path $zip) { Remove-Item $zip }
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
} finally {
    Remove-Item -Recurse -Force $stage
}
Write-Output "Listo: $zip"
