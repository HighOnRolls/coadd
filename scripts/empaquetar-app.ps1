# Arma Coadd-<version>-windows.zip (T3.8): dei.exe, dei-app.exe, LEEME.txt, THIRD_PARTY.md y LICENSE.
# Compila en release con el runtime de C estatico (crt-static) para no pedir el Visual C++ Redistributable.
# Sin modelos ni claves. El .zip y los .exe no van al repo.
# Uso: .\scripts\empaquetar-app.ps1 [-Salida <carpeta>] [-SinCompilar]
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
        # llama.cpp (cmake) tambien con /MT: LLAMA_STATIC_CRT solo agrega -MT y el cmake de llama.cpp lo pisa con /MD.
        $env:LLAMA_STATIC_CRT = '1'
        $env:CMAKE_TOOLCHAIN_FILE = Join-Path $PSScriptRoot 'app\crt-estatico.cmake'
        # cmd /c: los avisos de cargo van a stderr y PowerShell 5.1 los tomaria como error con Stop.
        cmd /c 'cargo build --release -p dei-cli --bins 2>&1'
        if ($LASTEXITCODE -ne 0) { throw 'cargo build --release fallo' }
    } finally { Pop-Location }
}
foreach ($e in 'dei.exe', 'dei-app.exe') {
    if (-not (Test-Path (Join-Path $destino "release\$e"))) { throw "No encuentro release\$e en $destino" }
}

New-Item -ItemType Directory -Force $Salida | Out-Null
$zip = Join-Path $Salida "Coadd-$version-windows.zip"
$stage = Join-Path $env:TEMP ('dei-app-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $stage | Out-Null
try {
    foreach ($e in 'dei.exe', 'dei-app.exe') { Copy-Item (Join-Path $destino "release\$e") (Join-Path $stage $e) }
    # ggml usa OpenMP: vcomp140.dll (redistribuible de Visual Studio) va al lado de los .exe; no hace falta instalar nada.
    $vcomp = Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.OpenMP\vcomp140.dll' | Select-Object -Last 1
    if (-not $vcomp) { throw 'No encuentro vcomp140.dll en el redistribuible de Visual Studio' }
    Copy-Item $vcomp.FullName $stage
    Copy-Item (Join-Path $raiz 'THIRD_PARTY.md') $stage
    Copy-Item (Join-Path $raiz 'LICENSE') (Join-Path $stage 'LICENSE.txt')
    Copy-Item (Join-Path $PSScriptRoot 'app\LEEME.txt') $stage
    if (Test-Path $zip) { Remove-Item $zip }
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
} finally {
    Remove-Item -Recurse -Force $stage
}
Write-Output "Listo: $zip"
