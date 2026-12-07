# T3.20: corre `cargo test -p <crate> --lib` N veces con la CPU cargada y anota cada vuelta en un CSV.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\t320-repetir.ps1 -Salida <csv> [-Vueltas 20] [-Hilos 4] [-Crates dei-cli,dei-red]
param(
    [Parameter(Mandatory = $true)][string]$Salida,
    [int]$Vueltas = 20,
    [int]$Hilos = 4,
    [string[]]$Crates = @('dei-cli', 'dei-red')
)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$env:CARGO_TARGET_DIR = 'D:\dev\cargo-target-par'
if (-not (Test-Path $Salida)) { 'vuelta,crate,exit,fallos,mensaje' | Out-File -Encoding utf8 $Salida }

# Compila una vez sin carga para que la carga no mida la compilacion.
foreach ($c in $Crates) { cargo test -p $c --lib --no-run 2>$null | Out-Null }

# Carga: procesos powershell propios, se matan por PID al terminar.
$cargadores = @()
for ($k = 0; $k -lt $Hilos; $k++) {
    $cargadores += Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-Command', 'while($true){ $x = 1.0; for($j=0;$j -lt 100000;$j++){ $x = $x * 1.0000001 } }'
}
try {
    for ($v = 1; $v -le $Vueltas; $v++) {
        foreach ($c in $Crates) {
            $log = Join-Path $env:TEMP "t320-$c-$v.log"
            cmd /c "cargo test -p $c --lib > `"$log`" 2>&1"
            $code = $LASTEXITCODE
            $fallos = ''
            $msg = ''
            if ($code -ne 0) {
                $fallos = ((Select-String -Path $log -Pattern '^test .* \.\.\. FAILED' | ForEach-Object { ($_.Line -replace '^test ', '' -replace ' \.\.\. FAILED', '') }) -join ';')
                $msg = ((Select-String -Path $log -Pattern 'panicked at' -Context 0,1 | ForEach-Object { ($_.Line + ' ' + $_.Context.PostContext) -replace '[\r\n,"]', ' ' }) -join ' | ')
                Copy-Item $log (Join-Path (Split-Path $Salida) "t320-$c-$v.log")
            }
            Remove-Item $log -ErrorAction SilentlyContinue
            "$v,$c,$code,`"$fallos`",`"$msg`"" | Out-File -Encoding utf8 -Append $Salida
        }
    }
}
finally {
    foreach ($p in $cargadores) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
