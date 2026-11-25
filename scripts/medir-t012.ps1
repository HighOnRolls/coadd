# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# T0.12: tiempos de compilacion y de tests por variante de perfil (V0..V3). Se lanza con Start-Process
# como proceso independiente. Cada muestra se escribe al CSV en el momento (variante,cifra,repeticion,segundos,codigo)
# y su salida completa de Measure-Command va a un .txt aparte. Antes de cada medicion espera la linea `fin`
# de la descarga de modelos. Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/medir-t012.ps1
# Reanuda: salta las muestras que ya estan en el CSV.

$ErrorActionPreference = 'Stop'
$env:LIBCLANG_PATH = 'D:\dev\LLVM\bin'
$raiz = Split-Path -Parent $PSScriptRoot
Set-Location $raiz
$cr = Join-Path $raiz 'docs\reportes\T0.12-crudos'
New-Item -ItemType Directory -Force $cr | Out-Null
$csv = Join-Path $cr 'tiempos.csv'
if (-not (Test-Path $csv)) { 'variante,cifra,repeticion,segundos,codigo' | Out-File $csv -Encoding utf8 }
$descarga = 'D:\dev\modelos\descarga.log'
$cargo = Join-Path $raiz 'Cargo.toml'
$arch = Join-Path $raiz 'crates\dei-cli\src\simulador\grande_cmd.rs'
$origen = [IO.File]::ReadAllBytes($arch)
$cargoOrigen = [IO.File]::ReadAllBytes($cargo)

$perfiles = @{
    V0 = ''
    V1 = "[profile.dev]`nopt-level = 1`n"
    V2 = "[profile.dev]`nopt-level = 2`n"
    V3 = "[profile.dev.package.dei-cli]`nopt-level = 2`n"
}

function Esperar-Maquina-Sola {
    while (-not ((Test-Path $descarga) -and (Select-String -Path $descarga -Pattern '^fin' -Quiet))) { Start-Sleep 60 }
}
function Hecha($v, $c, $r) {
    @(Import-Csv $csv | Where-Object { $_.variante -eq $v -and $_.cifra -eq $c -and $_.repeticion -eq "$r" }).Count -gt 0
}
function Medir($v, $c, $r, [scriptblock]$accion) {
    if (Hecha $v $c $r) { return }
    Esperar-Maquina-Sola
    $codigo = 0
    $m = Measure-Command { $script:cod = & $accion }
    $codigo = $script:cod
    $txt = ($m | Out-String)
    [IO.File]::WriteAllText((Join-Path $cr "medida-$v-$c-$r.txt"), $txt)
    $seg = $m.TotalSeconds.ToString([Globalization.CultureInfo]::InvariantCulture)
    "$v,$c,$r,$seg,$codigo" | Out-File $csv -Append -Encoding utf8
}
function Cargo-Cmd($args_, $log) {
    cmd /c "cargo $args_ > `"$log`" 2>&1"
    return $LASTEXITCODE
}
function Tocar { [IO.File]::WriteAllBytes($arch, $origen + [Text.Encoding]::UTF8.GetBytes("`n// t012`n")) }
function Destocar { [IO.File]::WriteAllBytes($arch, $origen) }

try {
    foreach ($v in 'V0', 'V1', 'V2', 'V3') {
        $txt = [Text.Encoding]::UTF8.GetString($cargoOrigen).TrimEnd() + "`n"
        if ($perfiles[$v]) { $txt += "`n# T0.12 (medicion)`n" + $perfiles[$v] }
        [IO.File]::WriteAllText($cargo, $txt)
        $log = Join-Path $cr "salida-$v.log"
        # Calentar (recompila dependencias si el perfil cambio); su tiempo va aparte.
        Medir $v 't_deps' 1 { Cargo-Cmd 'test --workspace --no-run' $log }
        Medir $v 't_limpio' 1 { cmd /c "cargo clean -p dei-cli > nul 2>&1"; Cargo-Cmd 'test --workspace --no-run' $log }
        foreach ($r in 1, 2, 3) {
            Medir $v 't_test' $r { Cargo-Cmd 'test --workspace' $log }
        }
        foreach ($r in 1, 2, 3) {
            Medir $v 't_incr' $r { Tocar; Cargo-Cmd 'test --workspace --no-run' $log }
            Destocar
        }
        Destocar
        Cargo-Cmd 'test --workspace --no-run' $log | Out-Null  # deja compilado el estado sin tocar para la proxima variante
    }
    'fin' | Out-File (Join-Path $cr 'medicion-terminada.txt') -Encoding utf8
}
finally {
    [IO.File]::WriteAllBytes($arch, $origen)
    [IO.File]::WriteAllBytes($cargo, $cargoOrigen)
}
