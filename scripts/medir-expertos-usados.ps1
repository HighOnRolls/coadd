# T0.8b paso 1: tg128 y pp512 de OLMoE con expert_used_count = 2, 4, 8, 16 (override de kv).
# llama-bench no tiene --override-kv; llama-completion si. Por cada k y repeticion, dos corridas:
#   A) prompt de ~510 tokens, 128 generados: da pp (~512) y tg con el contexto lleno (~510-640).
#   B) prompt de 1 palabra, 128 generados: da tg128 con el contexto casi vacio, que es lo que mide
#      llama-bench en tg128 (el de sim/calibracion.json).
# Una pasada de calentamiento por k (no se cuenta). El crudo (lineas del log que confirman el
# override y las lineas de rendimiento) queda en el JSON de salida.
# Uso: powershell -ExecutionPolicy Bypass -File scripts\medir-expertos-usados.ps1
# Solo ASCII a proposito (PowerShell 5.1 sin BOM).
param(
    [string]$Bin = 'D:\dev\llama-rpc\bin',
    [string]$Modelo = $env:DEI_MODELO_PRUEBA,
    [int[]]$Ks = @(2, 4, 8, 16),
    [int]$Repeticiones = 5,
    [int]$Hilos = 4,
    [string]$Salida = 'docs\benchmarks\expertos-usados-DESKTOP-3HOB43F.json'
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $Bin 'llama-completion.exe'
$prompt = Join-Path $env:TEMP 'dei-prompt-expertos.txt'
[IO.File]::WriteAllText($prompt, (('The quick brown fox jumps over the lazy dog. ' * 51).Trim()))
$log = Join-Path $env:TEMP 'dei-expertos-log.txt'
$inv = [Globalization.CultureInfo]::InvariantCulture

# $entrada: '-f "<archivo>"' (prompt largo) o '-p Hola' (prompt corto).
function Correr([int]$k, [string]$entrada) {
    $cmd = "`"$exe`" -m `"$Modelo`" -t $Hilos -n 128 -c 1024 $entrada --temp 0 --top-k 1 --ignore-eos -no-cnv -v --override-kv olmoe.expert_used_count=int:$k > `"$log`" 2>&1"
    cmd /c $cmd
    $l = Get-Content $log
    $lpp = $l | Where-Object { $_ -match 'common_perf_print:\s+prompt eval time =' } | Select-Object -First 1
    $ltg = $l | Where-Object { $_ -match 'common_perf_print:\s+eval time =' } | Select-Object -First 1
    $m1 = [regex]::Match($lpp, 'prompt eval time =\s+([\d.]+) ms /\s+(\d+) tokens')
    $m2 = [regex]::Match($ltg, 'eval time =\s+([\d.]+) ms /\s+(\d+) runs')
    [pscustomobject]@{
        pp_tokens = [int]$m1.Groups[2].Value
        pp_ms = [double]::Parse($m1.Groups[1].Value, $inv)
        tg_tokens = [int]$m2.Groups[2].Value
        tg_ms = [double]::Parse($m2.Groups[1].Value, $inv)
        confirmacion = @($l | Where-Object { $_ -match 'validate_override|print_info: n_expert_used' } | Select-Object -First 3 | ForEach-Object { [string]$_ })
    }
}

$largo = "-f `"$prompt`""
$corto = '-p Hola'
$resultado = @()
foreach ($k in $Ks) {
    Correr $k $largo | Out-Null   # calentamiento (tambien deja el modelo en cache)
    $reps = @()
    for ($i = 0; $i -lt $Repeticiones; $i++) {
        $a = Correr $k $largo
        $b = Correr $k $corto
        $reps += [pscustomobject]@{
            pp_tokens = $a.pp_tokens; pp_ms = $a.pp_ms; pp_ts = 1000.0 * $a.pp_tokens / $a.pp_ms
            tg_ctx_tokens = $a.tg_tokens; tg_ctx_ms = $a.tg_ms; tg_ctx_ts = 1000.0 * $a.tg_tokens / $a.tg_ms
            tg128_tokens = $b.tg_tokens; tg128_ms = $b.tg_ms; tg128_ts = 1000.0 * $b.tg_tokens / $b.tg_ms
        }
        $confA = $a.confirmacion; $confB = $b.confirmacion
    }
    $resultado += [pscustomobject]@{
        expert_used_count = $k
        confirmacion_log_prompt_largo = $confA
        confirmacion_log_prompt_corto = $confB
        repeticiones = $reps
        pp_ts_media = ($reps | Measure-Object pp_ts -Average).Average
        tg_ctx_ts_media = ($reps | Measure-Object tg_ctx_ts -Average).Average
        tg128_ts_media = ($reps | Measure-Object tg128_ts -Average).Average
    }
    Write-Host ("k={0}: pp {1:N1} t/s, tg128 {2:N1} t/s, tg con ctx {3:N1} t/s" -f $k, $resultado[-1].pp_ts_media, $resultado[-1].tg128_ts_media, $resultado[-1].tg_ctx_ts_media)
}

$o = [pscustomobject]@{
    equipo = $env:COMPUTERNAME
    fecha = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    herramienta = 'llama-completion.exe (llama.cpp b12609) con --override-kv olmoe.expert_used_count=int:K'
    modelo = (Split-Path $Modelo -Leaf)
    hilos = $Hilos
    nota = 'pp = tokens/s de "prompt eval" (~510 tokens); tg128 = tokens/s de "eval" con prompt de 1 palabra (contexto casi vacio, como llama-bench); tg_ctx = igual con el prompt de ~510 tokens; 1 pasada de calentamiento descartada por k'
    resultados = $resultado
}
$json = $o | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText((Join-Path (Get-Location) $Salida), $json, (New-Object Text.UTF8Encoding($false)))
