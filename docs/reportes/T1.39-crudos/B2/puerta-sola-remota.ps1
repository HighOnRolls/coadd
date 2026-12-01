param([string]$Cfg, [string]$Dir, [string]$Modelo, [int]$Tok, [string]$Dei, [string]$Srv)
$ErrorActionPreference = 'Continue'
$prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
New-Item -ItemType Directory -Force $Dir | Out-Null
if ($Cfg -eq 'dei') {
    foreach ($par in @(@('calentamiento', 32), @('medida', $Tok))) {
        Start-Process $Dei -ArgumentList "generar $Modelo --prompt `"$prompt`" --tokens $($par[1]) --hilos 6 --sin-repack" -RedirectStandardOutput "$Dir\$($par[0]).txt" -RedirectStandardError "$Dir\$($par[0]).err" -NoNewWindow -Wait
    }
} else {
    $sp = Start-Process $Srv -ArgumentList "-m $Modelo -t 6 -c 2048 -np 1 --port 8090 --no-repack" -RedirectStandardOutput "$Dir\server.out" -RedirectStandardError "$Dir\server.err" -NoNewWindow -PassThru
    $ok = $false
    for ($s = 0; $s -lt 1500; $s += 5) {
        Start-Sleep 5
        if ($sp.HasExited) { break }
        if ((& curl.exe -s -m 4 -o NUL -w '%{http_code}' http://127.0.0.1:8090/health) -eq '200') { $ok = $true; break }
    }
    if ($ok) {
        foreach ($par in @(@('calentamiento', 32), @('medida', $Tok))) {
            $cuerpo = "$Dir\cuerpo-$($par[0]).json"
            [IO.File]::WriteAllText($cuerpo, (@{ prompt = $prompt; n_predict = $par[1]; temperature = 0; top_k = 1; cache_prompt = $false } | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding($false)))
            & curl.exe -s -m 1800 -H 'Content-Type: application/json' --data-binary "@$cuerpo" -o "$Dir\$($par[0]).json" http://127.0.0.1:8090/completion
        }
    } else { 'sin-health' | Set-Content "$Dir\ERROR.txt" }
    if (-not $sp.HasExited) { Stop-Process -Id $sp.Id -Force }
}
Get-Process llama-server, dei* -EA 0 | Stop-Process -Force
'FIN' | Set-Content "$Dir\FIN.txt"