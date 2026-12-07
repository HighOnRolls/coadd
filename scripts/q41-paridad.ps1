# Q4.1: paridad main vs rama con OLMoE. Corre en serie, nada en paralelo.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\q41-paridad.ps1 -BinMain <exe> -BinRama <exe> -Modelo <gguf> -Salida <carpeta>
param(
    [Parameter(Mandatory = $true)][string]$BinMain,
    [Parameter(Mandatory = $true)][string]$BinRama,
    [Parameter(Mandatory = $true)][string]$Modelo,
    [Parameter(Mandatory = $true)][string]$Salida
)
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Salida | Out-Null
$lados = @(@('main', $BinMain), @('rama', $BinRama))
foreach ($par in $lados) {
    $nombre = $par[0]
    $exe = $par[1]
    # crudo completo de medir: una linea JSON por repeticion, 3 repeticiones
    & $exe bloque medir --entero $Modelo --tokens 64 --repeticiones 3 --hilos 0 *> (Join-Path $Salida "medir-$nombre.txt")
    for ($i = 1; $i -le 3; $i++) {
        & $exe referencia $Modelo --tokens 64 --hilos 0 > (Join-Path $Salida "referencia-$nombre-$i.json") 2> (Join-Path $Salida "referencia-$nombre-$i.err")
    }
}
