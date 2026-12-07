# T4.0: arma la carpeta del paquete MSIX de prueba (y opcionalmente el .msix sin firmar).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File armar-msix.ps1 [-Destino D:\dev\tmp\msix-t40] [-Empaquetar]
# Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
param(
    [string]$Bin = 'D:\dev\cargo-target-par\debug',
    [string]$Destino = 'D:\dev\tmp\msix-t40',
    [switch]$Empaquetar
)
$ErrorActionPreference = 'Stop'
foreach ($e in 'dei.exe', 'dei-app.exe') {
    if (-not (Test-Path (Join-Path $Bin $e))) { throw "No encuentro $e en $Bin" }
}
if (Test-Path $Destino) { Remove-Item $Destino -Recurse -Force }
$paquete = Join-Path $Destino 'paquete'
New-Item -ItemType Directory -Force (Join-Path $paquete 'Assets') | Out-Null
foreach ($e in 'dei.exe', 'dei-app.exe') { Copy-Item (Join-Path $Bin $e) $paquete }
Copy-Item (Join-Path $PSScriptRoot 'AppxManifest.xml') $paquete

# Logos: PNG de color liso (alcanza para que el manifiesto valide).
Add-Type -AssemblyName System.Drawing
foreach ($par in @(@('logo44', 44), @('logo50', 50), @('logo150', 150))) {
    $bmp = New-Object System.Drawing.Bitmap $par[1], $par[1]
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::FromArgb(31, 41, 55))
    $g.Dispose()
    $bmp.Save((Join-Path $paquete "Assets\$($par[0]).png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
Write-Host "Carpeta del paquete: $paquete"

if ($Empaquetar) {
    $makeappx = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\makeappx.exe'
    $msix = Join-Path $Destino 'dei-t40.msix'
    & $makeappx pack /d $paquete /p $msix /o
    if ($LASTEXITCODE -ne 0) { throw 'makeappx pack fallo' }
    Write-Host "MSIX sin firmar: $msix"
}
