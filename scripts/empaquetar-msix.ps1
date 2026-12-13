# N1: arma Coadd_<version>_x64.msix para la Microsoft Store (sin firmar: la firma la pone Microsoft).
# Con -ProbarFirmado genera ademas Coadd_<version>_x64_prueba.msix firmado con un certificado de prueba
# autogenerado (sujeto = Publisher de la Store). El certificado queda en Cert:\CurrentUser\My: borralo con -QuitarPrueba.
# No compila nada: usa dei-escritorio.exe, dei.exe (y vcomp140.dll) ya construidos en -Bin.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\empaquetar-msix.ps1 [-Bin <carpeta con los .exe>] [-Salida <carpeta>] [-Version x.y.z] [-ProbarFirmado] [-QuitarPrueba]
# Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
param(
    [string]$Bin = $(if ($env:CARGO_TARGET_DIR) { Join-Path $env:CARGO_TARGET_DIR 'release' } else { 'target\release' }),
    [string]$Salida = 'D:\dev\dei-resultados\msix',
    [string]$Version,   # x.y.z; por defecto la de Cargo.toml (la Store no acepta 0.0.0)
    [switch]$ProbarFirmado,
    [switch]$QuitarPrueba
)
$ErrorActionPreference = 'Stop'
# Identidad reservada en la Microsoft Store (publica).
$nombrePaquete = 'Fastersing.Coadd'
$publisher = 'CN=8205D48C-F319-4D67-BBD1-E28FAEBE2F43'
$publisherVisible = 'Fastersing'
$kit = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64'

if ($QuitarPrueba) {
    Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $publisher -and $_.FriendlyName -eq 'Coadd prueba N1' } | Remove-Item
    Get-ChildItem Cert:\CurrentUser\TrustedPeople | Where-Object { $_.Subject -eq $publisher } | Remove-Item
    Write-Output 'Certificado de prueba quitado.'
    return
}

$raiz = Split-Path -Parent $PSScriptRoot
$version3 = if ($Version) { $Version } else { [regex]::Match((Get-Content (Join-Path $raiz 'Cargo.toml') -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value }
if ($version3 -notmatch '^\d+\.\d+\.\d+$' -or $version3 -eq '0.0.0') { throw "Version no usable ('$version3'): pasar -Version x.y.z distinta de 0.0.0" }
$version4 = "$version3.0"   # la Store exige revision 0
foreach ($e in 'dei-escritorio.exe', 'dei.exe') {
    if (-not (Test-Path (Join-Path $Bin $e))) { throw "No encuentro $e en $Bin" }
}
$vcomp = Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.OpenMP\vcomp140.dll' | Select-Object -Last 1
if (-not $vcomp) { throw 'No encuentro vcomp140.dll en el redistribuible de Visual Studio' }

$tmp = if ($env:TEMP) { $env:TEMP } else { [IO.Path]::GetTempPath() }
$stage = Join-Path $tmp ('coadd-msix-' + [guid]::NewGuid().ToString('N'))
$paquete = Join-Path $stage 'paquete'
New-Item -ItemType Directory -Force (Join-Path $paquete 'Assets') | Out-Null
New-Item -ItemType Directory -Force $Salida | Out-Null
try {
    foreach ($e in 'dei-escritorio.exe', 'dei.exe') { Copy-Item (Join-Path $Bin $e) $paquete }
    Copy-Item $vcomp.FullName $paquete
    Copy-Item (Join-Path $raiz 'THIRD_PARTY.md') $paquete
    Copy-Item (Join-Path $raiz 'LICENSE') (Join-Path $paquete 'LICENSE.txt')

    # Iconos: todos salen de crates\dei-escritorio\icons\icon.png (cuadrado, con transparencia).
    Add-Type -AssemblyName System.Drawing
    $origen = [System.Drawing.Image]::FromFile((Join-Path $raiz 'crates\dei-escritorio\icons\icon.png'))
    function Guardar-Icono([string]$nombre, [int]$ancho, [int]$alto) {
        $bmp = New-Object System.Drawing.Bitmap $ancho, $alto
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.Clear([System.Drawing.Color]::Transparent)
        $lado = [Math]::Min($ancho, $alto)
        $g.DrawImage($origen, [int](($ancho - $lado) / 2), [int](($alto - $lado) / 2), $lado, $lado)
        $g.Dispose()
        $bmp.Save((Join-Path $paquete "Assets\$nombre.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
    }
    # Tamanos que pide la Store: 44, 50 (logo del paquete), 71, 150, 310 y ancho 310x150; mas los
    # targetsize de la lista de aplicaciones y la barra de tareas.
    foreach ($t in @(@('Square44x44Logo', 44, 44), @('StoreLogo', 50, 50), @('Square71x71Logo', 71, 71),
            @('Square150x150Logo', 150, 150), @('Square310x310Logo', 310, 310), @('Wide310x150Logo', 310, 150))) {
        Guardar-Icono $t[0] $t[1] $t[2]
    }
    foreach ($n in 16, 24, 32, 48, 256) {
        Guardar-Icono "Square44x44Logo.targetsize-$n" $n $n
        Guardar-Icono "Square44x44Logo.targetsize-${n}_altform-unplated" $n $n
    }
    $origen.Dispose()

    $manifiesto = @"
<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap rescap">
  <Identity Name="$nombrePaquete" Publisher="$publisher" Version="$version4" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>Coadd</DisplayName>
    <PublisherDisplayName>$publisherVisible</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.19045.0" />
  </Dependencies>
  <Resources>
    <Resource Language="es-ar" />
  </Resources>
  <Applications>
    <Application Id="Coadd" Executable="dei-escritorio.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="Coadd" Description="Coadd junta computadoras comunes para correr un modelo de IA entre todas."
        BackgroundColor="transparent" Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\Wide310x150Logo.png" Square71x71Logo="Assets\Square71x71Logo.png" Square310x310Logo="Assets\Square310x310Logo.png" />
      </uap:VisualElements>
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@
    [System.IO.File]::WriteAllText((Join-Path $paquete 'AppxManifest.xml'), $manifiesto, (New-Object System.Text.UTF8Encoding $false))

    $msix = Join-Path $Salida "Coadd_${version4}_x64.msix"
    & (Join-Path $kit 'makeappx.exe') pack /d $paquete /p $msix /o
    if ($LASTEXITCODE -ne 0) { throw 'makeappx pack fallo' }
    Write-Output "MSIX para la Store (sin firmar): $msix"

    if ($ProbarFirmado) {
        $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $publisher -and $_.FriendlyName -eq 'Coadd prueba N1' } | Select-Object -First 1
        if (-not $cert) {
            $cert = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature -FriendlyName 'Coadd prueba N1' `
                -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(30) `
                -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
        }
        $firmado = Join-Path $Salida "Coadd_${version4}_x64_prueba.msix"
        Copy-Item $msix $firmado -Force
        & (Join-Path $kit 'signtool.exe') sign /fd SHA256 /sha1 $cert.Thumbprint $firmado
        if ($LASTEXITCODE -ne 0) { throw 'signtool sign fallo' }
        Export-Certificate -Cert $cert -FilePath (Join-Path $Salida 'coadd-prueba.cer') | Out-Null
        Write-Output "MSIX de PRUEBA firmado (no subir a la Store): $firmado"
    }
} finally {
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
}
