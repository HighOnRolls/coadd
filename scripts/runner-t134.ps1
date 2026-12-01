# Corredor T1.34 (corre en MELINA, lanzado como proceso independiente). Nada en paralelo, sin muestreadores.
# Una corrida por entrada de $Lista: "id|herramienta|modelo(q|g)|tokens|reps|argumentos". Herramientas: lb, srv, dei.
param([string]$Lista, [string]$Salida)
$ErrorActionPreference = 'Continue'
$b = 'C:\Users\dei\dei-nodo'
$modelos = @{ q = "$b\Qwen3-30B-A3B-Q6_K.gguf"; g = "$b\gpt-oss-120b-MXFP4.gguf" }
$prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
New-Item -ItemType Directory -Force $Salida | Out-Null
$n = 0
foreach ($l in (Get-Content $Lista | Where-Object { $_ -and -not $_.StartsWith('#') })) {
    $p = $l.Split('|'); $n++; $id = '{0:00}-{1}' -f $n, $p[0]; $d = Join-Path $Salida $id
    New-Item -ItemType Directory -Force $d | Out-Null
    $m = $modelos[$p[2]]; $tok = [int]$p[3]; $reps = [int]$p[4]; $extra = $p[5]
    $t0 = Get-Date; $estado = 'ok'
    if ($p[1] -eq 'lb') {
        Start-Process "$b\bin\llama-bench.exe" -ArgumentList "-m $m -p 0 -n $tok -r $reps -t 6 $extra -o json" -RedirectStandardOutput "$d\salida.json" -RedirectStandardError "$d\err.txt" -NoNewWindow -Wait
    } elseif ($p[1] -eq 'dei') {
        for ($i = 0; $i -le $reps; $i++) {
            $nom = if ($i -eq 0) { 'calentamiento' } else { "rep-$i" }
            Start-Process "$b\dei-t131.exe" -ArgumentList "generar $m --prompt `"$prompt`" --tokens $tok --hilos 6 $extra" -RedirectStandardOutput "$d\$nom.txt" -RedirectStandardError "$d\$nom.err" -NoNewWindow -Wait
        }
    } else {
        $sp = Start-Process "$b\srv\llama-server.exe" -ArgumentList "-m $m -t 6 -c 2048 -np 1 --port 8090 $extra" -RedirectStandardOutput "$d\server.out" -RedirectStandardError "$d\server.err" -NoNewWindow -PassThru
        $ok = $false
        for ($s = 0; $s -lt 1500; $s += 5) {
            Start-Sleep 5
            if ($sp.HasExited) { break }
            $h = & curl.exe -s -m 4 -o NUL -w '%{http_code}' http://127.0.0.1:8090/health
            if ($h -eq '200') { $ok = $true; break }
        }
        if (-not $ok) { $estado = 'sin-health' } else {
            $cuerpo = "$d\cuerpo.json"
            [IO.File]::WriteAllText($cuerpo, (@{ prompt = $prompt; n_predict = $tok; temperature = 0; top_k = 1; cache_prompt = $false } | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding($false)))
            for ($i = 0; $i -le $reps; $i++) {
                $nom = if ($i -eq 0) { 'calentamiento' } else { "rep-$i" }
                & curl.exe -s -m 1800 -H 'Content-Type: application/json' --data-binary "@$cuerpo" -o "$d\$nom.json" http://127.0.0.1:8090/completion
            }
        }
        if (-not $sp.HasExited) { Stop-Process -Id $sp.Id -Force }
    }
    Get-Process llama-bench, llama-server, dei-t131 -EA 0 | Stop-Process -Force
    $seg = ((Get-Date) - $t0).TotalSeconds
    "$id,$($p[1]),$($p[2]),$tok,$reps,$estado,$($t0.ToString('o')),$([math]::Round($seg,1))" | Add-Content "$Salida\corridas.csv"
}
'fin' | Set-Content "$Salida\FIN.txt"
