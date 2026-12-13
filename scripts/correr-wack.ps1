# N1: corre Windows App Certification Kit (appcert.exe) sobre un .msix y deja el informe XML.
# appcert.exe exige PowerShell como Administrador. Tarda varios minutos.
# Uso (consola de administrador): powershell -NoProfile -ExecutionPolicy Bypass -File scripts\correr-wack.ps1 -Msix <Coadd_x.y.z.0_x64.msix> [-Informe <wack.xml>]
# Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
param(
    [Parameter(Mandatory)][string]$Msix,
    [string]$Informe = 'D:\dev\dei-resultados\msix\wack.xml'
)
$ErrorActionPreference = 'Stop'
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrator')
if (-not $admin) { throw 'appcert.exe necesita una consola de administrador' }
$appcert = 'C:\Program Files (x86)\Windows Kits\10\App Certification Kit\appcert.exe'
New-Item -ItemType Directory -Force (Split-Path -Parent $Informe) | Out-Null
& $appcert reset
& $appcert test -appxpackagepath $Msix -reportoutputpath $Informe
Write-Output "appcert termino con codigo $LASTEXITCODE; informe: $Informe"
