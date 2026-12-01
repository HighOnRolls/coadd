# T1.36 (corre en MELINA; lo llama medir-t136.ps1 por ssh). gpt-oss-120b MXFP4 solo en MELINA, prompt real de T1.34,
# 6 hilos, sin repack. Cfg: dei (dei generar --sin-repack) o srv (llama-server --no-repack, /completion).
# Cada corrida: calentamiento de 32 tokens (descartado) y medida de 128. Nada en paralelo.
param([ValidateSet('dei','srv')][string]$Cfg, [string]$Dir)
$ErrorActionPreference = 'Continue'
$b = 'C:\Users\dei\dei-nodo'; $m = "$b\gpt-oss-120b-MXFP4.gguf"
$prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
New-Item -ItemType Directory -Force $Dir | Out-Null
if ($Cfg -eq 'dei') {
    foreach ($par in @(@('calentamiento', 32, ''), @('medida', 128, ' --verbose'))) {
        Start-Process "$b\dei-t135.exe" -ArgumentList "generar $m --prompt `"$prompt`" --tokens $($par[1]) --hilos 6 --sin-repack$($par[2])" -RedirectStandardOutput "$Dir\$($par[0]).txt" -RedirectStandardError "$Dir\$($par[0]).err" -NoNewWindow -Wait
    }
} else {
    $sp = Start-Process "$b\srv\llama-server.exe" -ArgumentList "-m $m -t 6 -c 2048 -np 1 --port 8090 --no-repack" -RedirectStandardOutput "$Dir\server.out" -RedirectStandardError "$Dir\server.err" -NoNewWindow -PassThru
    $ok = $false
    for ($s = 0; $s -lt 1500; $s += 5) {
        Start-Sleep 5
        if ($sp.HasExited) { break }
        if ((& curl.exe -s -m 4 -o NUL -w '%{http_code}' http://127.0.0.1:8090/health) -eq '200') { $ok = $true; break }
    }
    if ($ok) {
        foreach ($par in @(@('calentamiento', 32), @('medida', 128))) {
            $cuerpo = "$Dir\cuerpo-$($par[0]).json"
            [IO.File]::WriteAllText($cuerpo, (@{ prompt = $prompt; n_predict = $par[1]; temperature = 0; top_k = 1; cache_prompt = $false } | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding($false)))
            & curl.exe -s -m 1800 -H 'Content-Type: application/json' --data-binary "@$cuerpo" -o "$Dir\$($par[0]).json" http://127.0.0.1:8090/completion
        }
    } else { 'sin-health' | Set-Content "$Dir\ERROR.txt" }
    if (-not $sp.HasExited) { Stop-Process -Id $sp.Id -Force }
}
Get-Process llama-server, dei-t135 -EA 0 | Stop-Process -Force
'FIN' | Set-Content "$Dir\FIN.txt"
