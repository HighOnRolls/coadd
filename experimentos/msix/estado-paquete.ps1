# T4.0b: foto del estado en disco de un paquete MSIX de prueba (para R3/R4/R5): espacio libre en C:, carpetas del paquete
# y reglas de firewall. Uso: powershell -NoProfile -ExecutionPolicy Bypass -File estado-paquete.ps1 -Etiqueta antes
# Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
param(
    [string]$Familia = 'DEI.PruebaT40_rvcztyn1rzf9c',
    [string]$NombreCompleto = 'DEI.PruebaT40_0.0.40.0_x64__rvcztyn1rzf9c',
    [string]$Etiqueta = ''
)
"--- $Etiqueta"
"C libre (bytes): $((Get-PSDrive C).Free)"
$rutas = @("$env:LOCALAPPDATA\Packages\$Familia", "C:\ProgramData\Microsoft\Windows\AppRepository\Packages\$NombreCompleto")
foreach ($r in $rutas) {
    if (Test-Path $r) {
        $m = Get-ChildItem $r -Recurse -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum
        "$r : existe, archivos=$($m.Count) bytes=$($m.Sum)"
    } else { "$r : no existe" }
}
$k = 'HKLM:\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules'
$reglas = (Get-ItemProperty $k).PSObject.Properties | Where-Object { $_.Value -is [string] -and $_.Value -match 'DEI prueba' }
"reglas de firewall 'DEI prueba': $(@($reglas).Count)"
@($reglas) | ForEach-Object { $_.Value } | Select-Object -First 12
"paquetes DEI registrados: " + ((Get-AppxPackage 'DEI.*' | ForEach-Object { $_.PackageFullName }) -join ',')
