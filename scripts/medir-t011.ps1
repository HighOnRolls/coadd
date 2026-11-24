# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# T0.11: velocidad del build actual contra el portable (alternados) y prueba de quitar DLL.
# Guarda el crudo de cada corrida (JSON de `dei bench`, un archivo por corrida). Las cifras
# derivadas las calcula scripts/resumir-t011.py. Nada corre en paralelo.
param(
    [string]$Actual = 'D:\dev\portable-stage\actual\dei.exe',
    [string]$Completo = 'D:\dev\portable-stage\completo',
    [string]$Salida = 'D:\dev\dei\docs\reportes\T0.11-crudos',
    [int]$Repeticiones = 7
)
$ErrorActionPreference = 'Continue'  # el portable escribe 'load_backend' por stderr
$modelo = $env:DEI_MODELO_PRUEBA
if (-not $modelo) { throw 'falta DEI_MODELO_PRUEBA' }

# Velocidad: una repeticion por proceso (el calentamiento corre igual), alternando A/B.
for ($i = 1; $i -le $Repeticiones; $i++) {
    & $Actual bench $modelo --repeticiones 1 --json 2>$null | Set-Content -Encoding utf8 "$Salida\vel-actual-$i.json"
    & "$Completo\dei.exe" bench $modelo --repeticiones 1 --json 2>$null | Set-Content -Encoding utf8 "$Salida\vel-portable-$i.json"
}

# Quitar DLL: copia temporal, se quita la variante que cargo y se repite hasta la base.
$tmp = 'D:\dev\portable-stage\quitar'
if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
Copy-Item -Recurse $Completo $tmp
$paso = 0
while ($true) {
    $paso++
    $log = & "$tmp\dei.exe" --verbose info 2>&1 | Out-String
    $log | Set-Content -Encoding utf8 "$Salida\quitar-$paso-info.txt"
    if ($log -notmatch 'loaded CPU backend from .*ggml-cpu-([a-z0-9]+)\.dll') { throw "paso ${paso}: no cargo ninguna variante" }
    $variante = $Matches[1]
    "paso $paso variante $variante" | Add-Content "$Salida\quitar-pasos.txt"
    & "$tmp\dei.exe" generar $modelo --tokens 16 2>$null | Set-Content -Encoding utf8 "$Salida\quitar-$paso-generar.txt"
    for ($i = 1; $i -le 3; $i++) {
        & "$tmp\dei.exe" bench $modelo --repeticiones 1 --json 2>$null | Set-Content -Encoding utf8 "$Salida\quitar-$paso-bench-$i.json"
    }
    if ($variante -eq 'x64') { break }
    Remove-Item "$tmp\ggml-cpu-$variante.dll"
}
