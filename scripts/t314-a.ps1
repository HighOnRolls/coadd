# T3.14 A: asignacion_automatica sin y con DEI_MANIFIESTO_V2, en secuencia (comparten puertos 4130-4132).
$env:TEMP = "D:\dev\tmp"; $env:TMP = "D:\dev\tmp"
$env:CARGO_TARGET_DIR = "D:\dev\cargo-target-par"
$env:DEI_MODELO_PLANTILLA = "D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf"
$crudos = "D:\dev\dei-par\docs\reportes\T3.14-crudos"
Set-Location D:\dev\dei-par
foreach ($variante in @("v1", "v2")) {
    if ($variante -eq "v2") { $env:DEI_MANIFIESTO_V2 = "1" } else { Remove-Item Env:\DEI_MANIFIESTO_V2 -ErrorAction SilentlyContinue }
    $salida = "$crudos\asignacion-$variante.log"
    cmd /c "cargo test -p dei-cli --test asignacion_automatica -- --ignored --nocapture > `"$salida`" 2>&1"
    "$variante exit=$LASTEXITCODE" | Add-Content "$crudos\asignacion-codigos.txt"
}
