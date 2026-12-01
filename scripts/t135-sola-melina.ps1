# T1.35 (corre en MELINA, lo llama medir-t135.ps1 por ssh). Una configuracion de MELINA sola, Qwen3 Q6_K, 256 tokens,
# mismo prompt real de T1.34. Cfg: dei (dei generar --sin-repack) o srv (llama-server --no-repack). Nada en paralelo.
# Cada configuracion hace 1 pedido de calentamiento (descartado) y 1 medido, en procesos/servidor propios.
param([ValidateSet('dei','srv')][string]$Cfg, [string]$Dir)
$ErrorActionPreference = 'Continue'
$b = 'C:\Users\dei\dei-nodo'; $m = "$b\Qwen3-30B-A3B-Q6_K.gguf"; $tok = 256
$prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
New-Item -ItemType Directory -Force $Dir | Out-Null
if ($Cfg -eq 'dei') {
    foreach ($nom in 'calentamiento', 'medida') {
        Start-Process "$b\dei-t135.exe" -ArgumentList "generar $m --prompt `"$prompt`" --tokens $tok --hilos 6 --sin-repack" -RedirectStandardOutput "$Dir\$nom.txt" -RedirectStandardError "$Dir\$nom.err" -NoNewWindow -Wait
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
        $cuerpo = "$Dir\cuerpo.json"
        [IO.File]::WriteAllText($cuerpo, (@{ prompt = $prompt; n_predict = $tok; temperature = 0; top_k = 1; cache_prompt = $false } | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding($false)))
        foreach ($nom in 'calentamiento', 'medida') { & curl.exe -s -m 1800 -H 'Content-Type: application/json' --data-binary "@$cuerpo" -o "$Dir\$nom.json" http://127.0.0.1:8090/completion }
    } else { 'sin-health' | Set-Content "$Dir\ERROR.txt" }
    if (-not $sp.HasExited) { Stop-Process -Id $sp.Id -Force }
}
Get-Process llama-server, dei-t135 -EA 0 | Stop-Process -Force
'FIN' | Set-Content "$Dir\FIN.txt"
