# T4.0 / T4.0b: arma la carpeta del paquete MSIX de prueba (y opcionalmente el .msix sin firmar).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File armar-msix.ps1 [-Paquete A|B] [-Bin <carpeta con los .exe>] [-Destino D:\dev\tmp\msix-t40b] [-Empaquetar]
#   A = dei-app.exe + dei.exe (pagina local). B = dei-escritorio.exe + dei.exe (ventana Tauri y bandeja).
# Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
param(
    [ValidateSet('A', 'B')][string]$Paquete = 'A',
    [string]$Bin = 'D:\dev\cargo-target-f3\debug',
    [string]$Destino = 'D:\dev\tmp\msix-t40b',
    [switch]$Empaquetar
)
$ErrorActionPreference = 'Stop'
$principal = if ($Paquete -eq 'A') { 'dei-app.exe' } else { 'dei-escritorio.exe' }
$exes = @($principal, 'dei.exe')
foreach ($e in $exes) {
    if (-not (Test-Path (Join-Path $Bin $e))) { throw "No encuentro $e en $Bin" }
}
if (Test-Path $Destino) { Remove-Item $Destino -Recurse -Force }
$carpetaPaquete = Join-Path $Destino 'paquete'
New-Item -ItemType Directory -Force (Join-Path $carpetaPaquete 'Assets') | Out-Null
foreach ($e in $exes) { Copy-Item (Join-Path $Bin $e) $carpetaPaquete }

# El manifiesto base es el del paquete A; para B cambia el ejecutable, el Id y el nombre (convive con A).
$manifiesto = Get-Content (Join-Path $PSScriptRoot 'AppxManifest.xml') -Raw
if ($Paquete -eq 'B') {
    $manifiesto = $manifiesto.Replace('Executable="dei-app.exe"', 'Executable="dei-escritorio.exe"').Replace('Id="DeiApp"', 'Id="DeiEscritorio"').Replace('DEI.PruebaT40', 'DEI.PruebaT40B').Replace('DEI prueba T4.0', 'DEI prueba T4.0b')
}
[System.IO.File]::WriteAllText((Join-Path $carpetaPaquete 'AppxManifest.xml'), $manifiesto, (New-Object System.Text.UTF8Encoding $false))

# Logos: PNG de color liso (alcanza para que el manifiesto valide).
Add-Type -AssemblyName System.Drawing
foreach ($par in @(@('logo44', 44), @('logo50', 50), @('logo150', 150))) {
    $bmp = New-Object System.Drawing.Bitmap $par[1], $par[1]
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::FromArgb(31, 41, 55))
    $g.Dispose()
    $bmp.Save((Join-Path $carpetaPaquete "Assets\$($par[0]).png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
Write-Host "Carpeta del paquete ($Paquete): $carpetaPaquete"

if ($Empaquetar) {
    $makeappx = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\makeappx.exe'
    $msix = Join-Path $Destino "dei-t40$($Paquete.ToLower()).msix"
    & $makeappx pack /d $carpetaPaquete /p $msix /o
    if ($LASTEXITCODE -ne 0) { throw 'makeappx pack fallo' }
    Write-Host "MSIX sin firmar: $msix"
}
